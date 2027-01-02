use super::*;
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};

/// The settings are shared by the whole program: one test at a time.
static ONE: Mutex<()> = Mutex::new(());

const TOTAL: u64 = 24 * 1024 * 1024 + 12_345;

fn byte(at: u64) -> u8 {
    (at.wrapping_mul(2_654_435_761) >> 13) as u8
}

/// A small web server with one large file, and ways to misbehave.
#[derive(Default)]
struct Server {
    port: u16,
    etag: Mutex<String>,
    /// Bytes after which a connection is cut, 0: never.
    cut: AtomicU64,
    /// Refuse all but this many at once, 0: none.
    most: AtomicUsize,
    /// No answers at all.
    dead: AtomicBool,
    /// Bytes a second for each connection, 0: all it can.
    pace: AtomicU64,
    whole_only: AtomicBool,
    serving: AtomicUsize,
    peak: AtomicUsize,
    sent: AtomicU64,
    asked: Mutex<Vec<String>>,
}

impl Server {
    fn start() -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let s = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            etag: Mutex::new("\"one\"".into()),
            ..Default::default()
        });
        let me = s.clone();
        std::thread::spawn(move || {
            for c in listener.incoming().flatten() {
                let me = me.clone();
                std::thread::spawn(move || me.serve(c));
            }
        });
        s
    }

    fn serve(&self, c: TcpStream) {
        let mut lines = BufReader::new(c.try_clone().unwrap());
        loop {
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if lines.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            if self.dead.load(Ordering::SeqCst) {
                return;
            }
            self.asked.lock().unwrap().push(head.clone());
            let now = self.serving.fetch_add(1, Ordering::SeqCst) + 1;
            let ok = self.answer(&c, &head, now);
            self.serving.fetch_sub(1, Ordering::SeqCst);
            if ok.is_err() {
                return;
            }
        }
    }

    fn answer(&self, mut c: &TcpStream, head: &str, now: usize) -> std::io::Result<()> {
        let most = self.most.load(Ordering::SeqCst);
        if most > 0 && now > most {
            return c.write_all(b"HTTP/1.1 503 Busy\r\nContent-Length: 0\r\n\r\n");
        }
        self.peak.fetch_max(now, Ordering::SeqCst);
        let field = |name: &str| {
            head.lines()
                .find_map(|l| l.to_lowercase().strip_prefix(name).map(str::to_string))
        };
        let etag = self.etag.lock().unwrap().clone();
        let same = field("if-range: ").is_none_or(|v| v == etag);
        let range = field("range: bytes=")
            .filter(|_| same && !self.whole_only.load(Ordering::SeqCst))
            .and_then(|r| {
                let (a, b) = r.split_once('-')?;
                Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()? + 1))
            });
        let (from, to) = range.unwrap_or((0, TOTAL));
        let mut out = match range {
            Some(_) => {
                format!(
                    "HTTP/1.1 206 Part\r\nContent-Range: bytes {from}-{}/{TOTAL}\r\n",
                    to - 1
                )
            }
            None => "HTTP/1.1 200 OK\r\n".to_string(),
        };
        out += &format!("ETag: {etag}\r\nContent-Length: {}\r\n\r\n", to - from);
        c.write_all(out.as_bytes())?;
        let cut = self.cut.load(Ordering::SeqCst);
        let pace = self.pace.load(Ordering::SeqCst);
        let mut at = from;
        while at < to {
            if self.dead.load(Ordering::SeqCst) || (cut > 0 && at - from >= cut) {
                return Err(std::io::ErrorKind::ConnectionAborted.into());
            }
            let end = (at + 32 * 1024).min(to);
            let block: Vec<u8> = (at..end).map(byte).collect();
            c.write_all(&block)?;
            self.sent.fetch_add(end - at, Ordering::SeqCst);
            at = end;
            if let Some(ms) = (32 * 1024 * 1000u64).checked_div(pace) {
                std::thread::sleep(Duration::from_millis(ms));
            }
        }
        Ok(())
    }
}

struct Try {
    dir: PathBuf,
    req: Request,
    reports: Arc<Mutex<Vec<Report>>>,
    emit: Emit,
}

impl Try {
    fn new(name: &str, server: &Server) -> Self {
        set_connections(0);
        set_speed_limit(0);
        set_at_once(0);
        let dir = std::env::temp_dir().join(format!("segdl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        set_keep_folder(Some(dir.join("state")));
        let reports = Arc::new(Mutex::new(Vec::new()));
        let to = reports.clone();
        let req = Request {
            url: format!("http://127.0.0.1:{}/file.bin", server.port),
            path: dir.join("file.bin"),
            cookie: Some("name=value".into()),
            referer: Some("http://127.0.0.1/page".into()),
            user_agent: "test".into(),
            expect: Some(TOTAL),
            replaces: false,
            private: false,
        };
        let emit: Emit = Arc::new(move |r| to.lock().unwrap().push(r));
        Self {
            dir,
            req,
            reports,
            emit,
        }
    }

    async fn run(&self) -> bool {
        let mut ours = false;
        run(self.emit.clone(), self.req.clone(), |yes| ours = yes).await;
        ours
    }

    fn last(&self) -> Report {
        self.reports.lock().unwrap().last().cloned().unwrap()
    }

    fn whole(&self) -> bool {
        let mut got = Vec::new();
        std::fs::File::open(&self.req.path)
            .unwrap()
            .read_to_end(&mut got)
            .unwrap();
        got.len() as u64 == TOTAL && got.iter().enumerate().all(|(i, b)| *b == byte(i as u64))
    }

    /// The files in the download folder.
    fn files(&self) -> Vec<String> {
        let mut all: Vec<_> = std::fs::read_dir(&self.dir)
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        all.sort();
        all
    }

    fn states(&self) -> usize {
        std::fs::read_dir(self.dir.join("state")).map_or(0, |d| d.count())
    }
}

impl Drop for Try {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn now<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(f)
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn a_file_arrives_whole_although_connections_break() {
    let _one = lock();
    let server = Server::start();
    server.cut.store(700_000, Ordering::SeqCst);
    let t = Try::new("breaks", &server);
    assert!(now(t.run()));
    assert_eq!(t.last(), Report::Done);
    assert!(t.whole());
    assert_eq!((t.files(), t.states()), (vec!["file.bin".to_string()], 0));
    let asked = server.asked.lock().unwrap();
    assert!(
        asked
            .iter()
            .all(|h| h.to_lowercase().contains("cookie: name=value"))
    );
    assert!(server.peak.load(Ordering::SeqCst) > 4);
}

#[test]
fn a_server_that_wants_few_connections_gets_few() {
    let _one = lock();
    let server = Server::start();
    server.most.store(3, Ordering::SeqCst);
    server.pace.store(12_000_000, Ordering::SeqCst);
    let t = Try::new("few", &server);
    assert!(now(t.run()));
    assert_eq!(t.last(), Report::Done);
    assert!(t.whole());
    // The first eight, and no storm of new tries after that.
    assert!(server.asked.lock().unwrap().len() < 40);
}

#[test]
fn what_the_engine_does_better_is_left_to_it() {
    let _one = lock();
    let server = Server::start();
    let mut t = Try::new("engine", &server);
    server.whole_only.store(true, Ordering::SeqCst);
    assert!(!now(t.run()), "no parts");
    server.whole_only.store(false, Ordering::SeqCst);
    t.req.expect = Some(TOTAL + 1);
    assert!(!now(t.run()), "another file than the engine was given");
    t.req.expect = Some(1000);
    assert!(!now(t.run()), "small");
    t.req.expect = None;
    set_connections(1);
    assert!(!now(t.run()), "turned off");
    set_connections(0);
    t.req.path = t.dir.join("missing folder/file.bin");
    assert!(!now(t.run()), "nowhere to write");
    assert!(t.reports.lock().unwrap().is_empty() && t.files().is_empty());
}

#[test]
fn it_goes_on_where_it_stopped() {
    let _one = lock();
    let server = Server::start();
    server.pace.store(2_000_000, Ordering::SeqCst);
    let t = Try::new("resume", &server);
    let state = now(async {
        let dies = async {
            tokio::time::sleep(Duration::from_millis(800)).await;
            server.dead.store(true, Ordering::SeqCst);
        };
        // The program is closed: nothing gets to tidy up.
        tokio::select! {
            _ = t.run() => panic!("ended"),
            _ = async { dies.await; tokio::time::sleep(Duration::from_millis(300)).await; } => {}
        }
        unfinished(&t.req.path)
    });
    // The note of the first moment is there; the next would have come after five seconds.
    assert_eq!(state.unwrap().received(), 0);
    jobs().lock().unwrap().clear();
    turns().leave(&path_key(&t.req.path.to_string_lossy()));

    // Paused, the note says what is there.
    server.dead.store(false, Ordering::SeqCst);
    let path = t.req.path.to_string_lossy().to_string();
    let state = now(async {
        let pause = async {
            tokio::time::sleep(Duration::from_millis(900)).await;
            assert!(control(&path, "pause"));
            // The data is put on the disk before the note is written: a busy machine takes its time.
            let end = Instant::now() + Duration::from_secs(20);
            while unfinished(&t.req.path).is_none_or(|s| s.received() == 0) && Instant::now() < end
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
        };
        tokio::select! { _ = t.run() => panic!("ended"), _ = pause => {} }
        unfinished(&t.req.path).unwrap()
    });
    jobs().lock().unwrap().clear();
    let had = state.received();
    assert!(had > 1_000_000 && had < TOTAL, "{had}");
    assert!(matches!(
        t.last(),
        Report::Progress {
            phase: Phase::Paused,
            speed: 0,
            ..
        }
    ));

    server.pace.store(0, Ordering::SeqCst);
    server.sent.store(0, Ordering::SeqCst);
    now(resume(t.emit.clone(), t.req.clone(), state));
    assert_eq!(t.last(), Report::Done);
    assert!(t.whole());
    let sent = server.sent.load(Ordering::SeqCst);
    assert!(
        sent < TOTAL - had + 4_000_000,
        "{sent} sent again, had {had}"
    );
    assert_eq!((t.files(), t.states()), (vec!["file.bin".to_string()], 0));
}

#[test]
fn a_file_that_changed_is_never_mixed() {
    let _one = lock();
    let server = Server::start();
    server.pace.store(2_000_000, Ordering::SeqCst);
    server.cut.store(400_000, Ordering::SeqCst);
    let t = Try::new("changed", &server);
    now(async {
        let change = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            *server.etag.lock().unwrap() = "\"two\"".into();
            std::future::pending::<()>().await
        };
        tokio::select! { ours = t.run() => assert!(ours), _ = change => {} }
    });
    assert!(
        matches!(t.last(), Report::Failed { kept: false, ref error } if error.contains("changed"))
    );
    assert!(t.files().is_empty() && t.states() == 0, "{:?}", t.files());
}

#[test]
fn a_file_the_engine_finished_first_is_left_alone() {
    let _one = lock();
    let server = Server::start();
    let t = Try::new("engine-first", &server);
    let there = t.req.path.clone();
    std::fs::write(&there, "the eng").unwrap();
    now(take_over(t.emit.clone(), t.req.clone(), |stopped| {
        std::fs::write(&there, "the engine's").unwrap();
        stopped.unwrap().send(false).unwrap();
    }));
    assert_eq!(
        std::fs::read_to_string(&t.req.path).unwrap(),
        "the engine's"
    );
    assert!(t.reports.lock().unwrap().is_empty());
    assert_eq!((t.files(), t.states()), (vec!["file.bin".to_string()], 0));
}

#[test]
fn cancelling_leaves_nothing() {
    let _one = lock();
    let server = Server::start();
    server.pace.store(1_000_000, Ordering::SeqCst);
    let t = Try::new("cancel", &server);
    let path = t.req.path.to_string_lossy().to_string();
    now(async {
        let cancel = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert!(control(&path, "cancel"));
            std::future::pending::<()>().await
        };
        tokio::select! { ours = t.run() => assert!(ours), _ = cancel => {} }
    });
    assert_eq!(t.last(), Report::Cancelled);
    assert!(t.files().is_empty() && t.states() == 0);
    assert!(!control(&path, "pause"), "no longer known");
}

#[test]
fn the_speed_limit_holds_for_all_connections_together() {
    let _one = lock();
    let server = Server::start();
    let t = Try::new("limit", &server);
    set_speed_limit(16_000_000);
    let started = Instant::now();
    assert!(now(t.run()));
    let secs = started.elapsed().as_secs_f64();
    set_speed_limit(0);
    assert_eq!(t.last(), Report::Done);
    let due = TOTAL as f64 / 16e6;
    assert!(
        secs > due * 0.85 && secs < due * 1.6,
        "{secs} instead of {due}"
    );
}

#[test]
fn only_so_many_files_at_once_in_the_order_they_came() {
    let mut t = Turns::default();
    assert!(t.ask("a", 1) && !t.ask("b", 1) && !t.ask("c", 1));
    assert!(t.ask("a", 1), "keeps its turn");
    t.leave("a");
    assert!(!t.ask("c", 1) && t.ask("b", 1));
    // paused: goes to the end of the line
    t.leave("b");
    assert!(t.ask("c", 1) && !t.ask("b", 1));
    assert!(t.ask("b", 0), "no limit");
}

#[test]
fn a_connection_with_nothing_to_do_takes_half_of_the_largest_piece() {
    const MB: u64 = 1 << 20;
    let mut p = Plan::new(&[(0, 10 * MB), (20 * MB, 21 * MB)], 8 * MB);
    assert_eq!(
        p.queue,
        [(0, 8 * MB), (8 * MB, 10 * MB), (20 * MB, 21 * MB)]
    );
    for who in 1..=3 {
        p.take(who).unwrap();
    }
    assert_eq!(p.claim(1, 2 * MB), 2 * MB);
    p.wrote(1, 2 * MB);
    let q = p.take(4).unwrap();
    assert_eq!((q.next, q.end), (5 * MB, 8 * MB));
    assert_eq!(p.claim(1, 8 * MB), 3 * MB, "not beyond its new end");
    p.wrote(1, 3 * MB);
    p.give_back(1);
    assert_eq!(
        p.left(),
        [(5 * MB, 8 * MB), (8 * MB, 10 * MB), (20 * MB, 21 * MB)]
    );
    p.give_back(3);
    assert_eq!(p.take(5).unwrap().next, 20 * MB);
    // what is claimed but not written yet counts as missing
    p.claim(5, 1000);
    assert_eq!(p.left().last(), Some(&(20 * MB, 21 * MB)));
}

/// Chromium, stopped at the last moment, gives its file the final name, has it scanned and only then
/// deletes it.
#[test]
fn a_late_delete_of_the_engine_does_not_take_our_file() {
    let _one = lock();
    let server = Server::start();
    let mut t = Try::new("late-delete", &server);
    let engines = |t: &Try, for_ms: u64| {
        let path = t.req.path.clone();
        std::fs::write(&path, "the engine's").unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(for_ms));
            let _ = std::fs::remove_file(path);
        })
    };
    let late = engines(&t, 1600);
    assert!(now(t.run()));
    late.join().unwrap();
    assert_eq!(t.last(), Report::Done);
    assert!(t.whole(), "ours is still there");
    // One the person chose to replace is not waited for that long.
    std::fs::write(&t.req.path, "old").unwrap();
    t.req.replaces = true;
    let started = Instant::now();
    assert!(now(t.run()));
    assert!(t.whole() && started.elapsed() < Duration::from_millis(3000));
}

/// On Windows the engine's file gets the final name late, and nothing is under it until then (24 Dec
/// 2026: 1 of 20 files was overwritten by the engine's and deleted with it).
#[test]
fn the_engine_is_stopped_only_once_its_file_has_the_name() {
    let _one = lock();
    let server = Server::start();
    let t = Try::new("late-name", &server);
    let path = t.req.path.clone();
    let named = std::thread::spawn({
        let path = path.clone();
        move || {
            std::thread::sleep(Duration::from_millis(900));
            std::fs::write(path, "the engine's").unwrap();
        }
    });
    let mut gone = None;
    now(take_over(t.emit.clone(), t.req.clone(), |stopped| {
        assert!(path.exists(), "stopped before its file had the name");
        stopped.unwrap().send(true).unwrap();
        let path = path.clone();
        gone = Some(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            std::fs::remove_file(path).unwrap();
        }));
    }));
    named.join().unwrap();
    gone.unwrap().join().unwrap();
    assert_eq!(t.last(), Report::Done);
    assert!(t.whole(), "ours is still there");
}

#[test]
fn an_engine_whose_file_never_gets_the_name_keeps_its_download() {
    let _one = lock();
    let server = Server::start();
    let t = Try::new("no-name", &server);
    let mut kept = false;
    now(take_over(t.emit.clone(), t.req.clone(), |stopped| {
        kept = stopped.is_none();
    }));
    assert!(kept && t.files().is_empty() && t.reports.lock().unwrap().is_empty());
}
