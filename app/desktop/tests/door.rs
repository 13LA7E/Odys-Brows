//! The browser's own socket, with a stand-in for the browser and callers of every kind.
#![cfg(target_os = "linux")]

use desktop::{Allowed, Browser, Door, Downloaded, OpenTab, Visited};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const OURS: &str = "io.github.13LA7E.Firmament.Browser1";

#[derive(Default)]
struct StandIn {
    allowed: Mutex<Allowed>,
    /// What it was told to do.
    done: Mutex<Vec<String>>,
    asked: Mutex<Vec<&'static str>>,
    stuck: AtomicBool,
}

impl StandIn {
    fn all_on(&self) {
        *self.allowed.lock().unwrap() = Allowed {
            tabs: true,
            history: true,
            downloads: true,
        };
    }

    fn done(&self) -> Vec<String> {
        std::mem::take(&mut self.done.lock().unwrap())
    }

    fn answer<T>(&self, what: &'static str, answer: T) -> Option<T> {
        self.asked.lock().unwrap().push(what);
        (!self.stuck.load(Ordering::SeqCst)).then_some(answer)
    }
}

impl Browser for StandIn {
    fn version(&self) -> String {
        "1.2.3".into()
    }

    fn allowed(&self) -> Allowed {
        *self.allowed.lock().unwrap()
    }

    fn open(&self, url: String) -> Option<()> {
        self.done.lock().unwrap().push(format!("open {url}"));
        self.answer("open", ())
    }

    fn tabs(&self) -> Option<Vec<OpenTab>> {
        let tab = |id, title: &str, url: &str| OpenTab {
            id,
            title: title.into(),
            url: url.into(),
        };
        let tabs = vec![
            tab(
                5,
                "Garden plans",
                "https://example.org/garden?token=hidden#x",
            ),
            tab(6, "Settings garden", "constellations://settings"),
            tab(7, "Closed garden", "https://example.org/closed"),
        ];
        self.answer("tabs", tabs)
    }

    fn show(&self, tab: u64) -> Option<bool> {
        self.done.lock().unwrap().push(format!("show {tab}"));
        self.answer("show", tab != 7)
    }

    /// 1000 visits of 100 pages, one a second, 64 at a time.
    fn history(&self, after: Option<(i64, i64)>) -> Option<Vec<Visited>> {
        let from = after.map_or(1000, |(_, id)| id);
        let visits = (1..from).rev().take(64).map(|id| Visited {
            title: format!("Page {}", id % 100),
            url: format!("https://example.org/{}?secret={id}x", id % 100),
            when: id,
            place: (id, id),
        });
        let visits = visits.map(|mut visit| {
            visit.url.truncate(visit.url.find('?').unwrap() + 8);
            visit
        });
        self.answer("history", visits.collect())
    }

    fn downloads(&self) -> Option<Vec<Downloaded>> {
        let entry = |n: u64| Downloaded {
            name: format!("{n}.pdf"),
            path: format!("/home/a/Downloads/{n}.pdf"),
            url: "https://user:pass@files.example.org/x?token=hidden".into(),
            size: if n == 0 { -1 } else { 5 },
            when: 7,
            state: "done",
        };
        self.answer("downloads", (0..60).map(entry).collect())
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("door-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("socket")
}

fn wait(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(5), "{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn door(name: &str) -> (Door, Arc<StandIn>, PathBuf) {
    let path = folder(name);
    let browser = Arc::new(StandIn::default());
    let door = Door::open(path.clone(), browser.clone()).unwrap();
    wait("the socket", || path.exists());
    (door, browser, path)
}

struct Client(UnixStream);

impl Client {
    fn new(path: &Path) -> Self {
        let socket = UnixStream::connect(path).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        Self(socket)
    }

    fn send(&mut self, message: &str) {
        let _ = self.0.write_all(message.as_bytes());
        let _ = self.0.write_all(&[0]);
    }

    /// `None` if the connection has been closed.
    fn answer(&mut self) -> Option<Value> {
        let mut message = Vec::new();
        let mut byte = [0];
        loop {
            match self.0.read(&mut byte) {
                Ok(1) if byte[0] == 0 => return serde_json::from_slice(&message).ok(),
                Ok(1) => message.push(byte[0]),
                Ok(_) => return None,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => return None,
                Err(e) => panic!("{e}"),
            }
        }
    }

    /// Calls one of our methods, slowly enough to be within the limit.
    fn ask(&mut self, method: &str, parameters: Value) -> Value {
        thread::sleep(Duration::from_millis(110));
        let method = match method.contains('.') {
            true => method.to_owned(),
            false => format!("{OURS}.{method}"),
        };
        self.send(&json!({ "method": method, "parameters": parameters }).to_string());
        self.answer().expect("closed")
    }

    fn error(&mut self, method: &str, parameters: Value) -> String {
        let answer = self.ask(method, parameters);
        let error = answer["error"]
            .as_str()
            .unwrap_or_else(|| panic!("{answer}"));
        error.rsplit('.').next().unwrap().to_owned()
    }
}

#[test]
fn info_and_addresses() {
    let (_door, browser, path) = door("info");
    let meta = std::fs::metadata(&path).unwrap();
    assert!(meta.file_type().is_socket() && meta.permissions().mode() & 0o777 == 0o600);
    let mut client = Client::new(&path);
    let info = json!({ "name": "Constellations", "version": "1.2.3", "searchTabs": false,
        "searchHistory": false, "listDownloads": false });
    assert_eq!(client.ask("GetInfo", json!({}))["parameters"], info);
    let answer = client.ask("OpenUrl", json!({ "url": "https://example.org/a?b" }));
    assert_eq!(answer, json!({ "parameters": {} }));
    for url in [
        "file:///etc/passwd",
        "constellations://settings",
        "",
        "https://a@b.example",
    ] {
        assert_eq!(
            client.error("OpenUrl", json!({ "url": url })),
            "InvalidParameter"
        );
    }
    assert_eq!(browser.done(), ["open https://example.org/a?b"]);
    // What every Varlink service has to answer.
    let service = "org.varlink.service";
    let about = client.ask(&format!("{service}.GetInfo"), json!({}));
    assert_eq!(about["parameters"]["interfaces"], json!([service, OURS]));
    let describe = format!("{service}.GetInterfaceDescription");
    for interface in [service, OURS] {
        let answer = client.ask(&describe, json!({ "interface": interface }));
        let text = answer["parameters"]["description"].as_str().unwrap();
        assert!(text.contains(&format!("interface {interface}\n")));
    }
    assert_eq!(
        client.error(&describe, json!({ "interface": "a.b" })),
        "InterfaceNotFound"
    );
    assert_eq!(client.error("a.b.C", json!({})), "InterfaceNotFound");
    assert_eq!(client.error("Nothing", json!({})), "MethodNotFound");
    assert_eq!(
        client.error("GetInfo", json!({ "more": 1 })),
        "InvalidParameter"
    );
}

#[test]
fn switched_off_says_nothing() {
    let (_door, browser, path) = door("off");
    let mut client = Client::new(&path);
    // Whatever is asked, right or wrong.
    for parameters in [
        json!({ "text": "garden" }),
        json!({ "text": "" }),
        json!({ "x": 1 }),
    ] {
        for method in ["SearchTabs", "SearchHistory", "ListDownloads"] {
            assert_eq!(client.error(method, parameters.clone()), "SwitchedOff");
        }
    }
    assert!(browser.asked.lock().unwrap().is_empty());
    // It takes effect at the next call, also for what was found before.
    browser.all_on();
    let found = client.ask("SearchTabs", json!({ "text": "garden" }));
    let id = &found["parameters"]["tabs"][0]["id"];
    *browser.allowed.lock().unwrap() = Allowed::default();
    assert_eq!(
        client.error("SearchTabs", json!({ "text": "garden" })),
        "SwitchedOff"
    );
    assert_eq!(client.error("Show", json!({ "id": id })), "SwitchedOff");
    assert!(browser.done().is_empty());
}

#[test]
fn tabs_history_and_downloads() {
    let (_door, browser, path) = door("search");
    browser.all_on();
    let mut client = Client::new(&path);
    let found = client.ask("SearchTabs", json!({ "text": " GARDEN " }));
    // Not our own pages, and nothing behind the "?".
    let tab = json!({ "title": "Garden plans", "address": "https://example.org/garden", "shortened": true, "id": 1 });
    assert_eq!(found["parameters"]["tabs"][0], tab);
    assert_eq!(found["parameters"]["tabs"].as_array().unwrap().len(), 2);
    for text in ["hidden", "token", "settings"] {
        let none = client.ask("SearchTabs", json!({ "text": text }));
        assert_eq!(none["parameters"]["tabs"], json!([]), "{text}");
    }
    let closed = client.ask("SearchTabs", json!({ "text": "closed" }));
    assert_eq!(
        client.ask("Show", json!({ "id": 1 })),
        json!({ "parameters": {} })
    );
    let closed = &closed["parameters"]["tabs"][0]["id"];
    assert_eq!(client.error("Show", json!({ "id": closed })), "NotThere");
    assert_eq!(browser.done(), ["show 5", "show 7"]);

    // The last visit first, each address once, through more visits than come at a time.
    let found = client.ask("SearchHistory", json!({ "text": "page 1", "limit": 50 }));
    let visits = found["parameters"]["visits"].as_array().unwrap();
    let titles: Vec<_> = visits
        .iter()
        .map(|v| v["page"]["title"].as_str().unwrap())
        .collect();
    let expected: Vec<_> = (10..20)
        .rev()
        .chain([1])
        .map(|n| format!("Page {n}"))
        .collect();
    assert_eq!(titles, expected);
    assert_eq!(visits[0]["visited"], 919_000_000);
    assert_eq!(visits[0]["page"]["address"], "https://example.org/19");
    let one = client.ask("SearchHistory", json!({ "text": "page", "limit": 1 }));
    assert_eq!(one["parameters"]["visits"].as_array().unwrap().len(), 1);
    let none = client.ask("SearchHistory", json!({ "text": "secret" }));
    assert_eq!(none["parameters"]["visits"], json!([]));
    // Shown with its whole address, which is not told.
    client.ask("Show", json!({ "id": visits[0]["page"]["id"] }));
    assert_eq!(browser.done(), ["open https://example.org/19?secret="]);

    let list = client.ask("ListDownloads", json!({ "limit": 2 }));
    let one = json!({ "name": "0.pdf", "path": "/home/a/Downloads/0.pdf", "site": "files.example.org",
        "size": -1, "started": 7_000_000, "state": "done" });
    assert_eq!(list["parameters"]["downloads"][0], one);
    assert_eq!(list["parameters"]["downloads"].as_array().unwrap().len(), 2);
    let list = client.ask("ListDownloads", json!({}));
    assert_eq!(
        list["parameters"]["downloads"].as_array().unwrap().len(),
        20
    );

    // Numbers belong to a connection, and only the last 200 are known.
    let mut other = Client::new(&path);
    assert_eq!(other.error("Show", json!({ "id": 1 })), "NotThere");
    for _ in 0..4 {
        client.ask("SearchHistory", json!({ "text": "page", "limit": 50 }));
    }
    assert_eq!(client.error("Show", json!({ "id": 1 })), "NotThere");
    for (method, parameters) in [
        ("SearchTabs", json!({})),
        ("SearchTabs", json!({ "text": "  " })),
        ("SearchTabs", json!({ "text": 5 })),
        ("SearchTabs", json!({ "text": "a".repeat(1025) })),
        ("SearchHistory", json!({ "text": "a", "limit": 0 })),
        ("SearchHistory", json!({ "text": "a", "limit": 51 })),
        ("ListDownloads", json!({ "limit": -1 })),
        ("ListDownloads", json!({ "limt": 1 })),
        ("Show", json!({ "id": "1" })),
    ] {
        assert_eq!(
            client.error(method, parameters),
            "InvalidParameter",
            "{method}"
        );
    }
}

#[test]
fn broken_callers_only_harm_themselves() {
    let (_door, browser, path) = door("broken");
    let info = format!("{{\"method\":\"{OURS}.GetInfo\"}}");
    let mut good = Client::new(&path);
    for bad in [
        "",
        "nonsense",
        "[]",
        "{}",
        "{\"method\":5}",
        "{\"method\":\"a\",\"parameters\":[]}",
        &format!("{{\"method\":\"{OURS}.GetInfo\",\"upgrade\":true}}"),
        &"[".repeat(15_000),
        &"x".repeat(17_000),
    ] {
        let mut client = Client::new(&path);
        client.send(bad);
        assert_eq!(client.answer(), None, "{:.30}", bad);
        assert_eq!(
            good.ask("GetInfo", json!({}))["parameters"]["version"],
            "1.2.3"
        );
    }
    // No answer is wanted, but it is done.
    good.send(&json!({ "method": format!("{OURS}.OpenUrl"), "oneway": true, "parameters": { "url": "https://one.example" } }).to_string());
    good.send(&info);
    assert_eq!(
        good.answer().unwrap()["parameters"]["name"],
        "Constellations"
    );
    assert_eq!(browser.done(), ["open https://one.example/"]);
    // A message in pieces, and one that never ends.
    let mut slow = Client::new(&path);
    for piece in info.as_bytes().chunks(9) {
        slow.0.write_all(piece).unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    slow.send("");
    assert!(slow.answer().is_some());
    slow.0.write_all(b"{").unwrap();
    let start = Instant::now();
    assert_eq!(slow.answer(), None);
    assert!((4500..6500).contains(&start.elapsed().as_millis()));
    // The browser hangs or is closing.
    browser.stuck.store(true, Ordering::SeqCst);
    good.send(&json!({ "method": format!("{OURS}.OpenUrl"), "parameters": { "url": "https://two.example" } }).to_string());
    assert_eq!(good.answer(), None);
}

#[test]
fn too_much() {
    let (_door, _browser, path) = door("much");
    let info = format!("{{\"method\":\"{OURS}.GetInfo\"}}");
    let mut client = Client::new(&path);
    let mut refused = 0;
    for _ in 0..30 {
        client.send(&info);
    }
    for _ in 0..30 {
        let answer = client.answer().unwrap();
        refused += usize::from(answer["error"] == format!("{OURS}.TooManyCalls"));
    }
    assert!((18..=20).contains(&refused), "{refused}");
    // Connecting anew does not help, waiting does.
    let mut other = Client::new(&path);
    other.send(&info);
    assert_eq!(
        other.answer().unwrap()["error"],
        format!("{OURS}.TooManyCalls")
    );
    thread::sleep(Duration::from_millis(1100));
    assert!(other.ask("GetInfo", json!({})).get("error").is_none());
    // One program gets four connections; the fifth is closed. Then there is room again.
    let more: Vec<_> = (0..2).map(|_| Client::new(&path)).collect();
    thread::sleep(Duration::from_millis(200));
    let mut fifth = Client::new(&path);
    fifth.send(&info);
    assert_eq!(fifth.answer(), None);
    drop(more);
    thread::sleep(Duration::from_millis(200));
    let mut again = Client::new(&path);
    assert!(again.ask("GetInfo", json!({})).get("error").is_none());
    // Someone who never reads the answers is dropped, and the others go on.
    let mut deaf = Client::new(&path);
    deaf.0.set_nonblocking(true).unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        let _ = deaf.0.write(format!("{info}\0").as_bytes());
    }
    drop(deaf);
    thread::sleep(Duration::from_millis(1200));
    assert!(again.ask("GetInfo", json!({})).get("error").is_none());
}

/// The first copy is a program of its own that is killed, as in a real crash. A socket of this
/// program would not do: programs that other tests start at that moment inherit it for an instant,
/// and it goes on answering after it was closed here.
#[test]
fn a_crash_and_a_second_copy() {
    if let Some(path) = std::env::var_os("DOOR_TO_CRASH") {
        let _door = Door::open(path.into(), Arc::new(StandIn::default())).unwrap();
        loop {
            thread::park();
        }
    }
    let path = folder("second");
    let mut crashing = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_crash_and_a_second_copy"])
        .env("DOOR_TO_CRASH", &path)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait("the first socket", || UnixStream::connect(&path).is_ok());
    crashing.kill().unwrap();
    crashing.wait().unwrap();
    assert!(path.exists() && UnixStream::connect(&path).is_err());
    let (one, two) = (Arc::new(StandIn::default()), Arc::new(StandIn::default()));
    let first = Door::open(path.clone(), one.clone()).unwrap();
    wait("the socket", || UnixStream::connect(&path).is_ok());
    let second = Door::open(path.clone(), two.clone()).unwrap();
    thread::sleep(Duration::from_millis(200));
    let url = json!({ "url": "https://example.org" });
    Client::new(&path).ask("OpenUrl", url.clone());
    assert_eq!((one.done().len(), two.done().len()), (1, 0));
    // The first one ends: its socket goes, and the second one takes over.
    drop(first);
    wait("the second socket", || UnixStream::connect(&path).is_ok());
    Client::new(&path).ask("OpenUrl", url);
    assert_eq!((one.done().len(), two.done().len()), (0, 1));
    drop(second);
    assert!(!path.exists());
}

/// The browser that closes may only take its own socket away, whoever has the place by then.
#[test]
fn closing_leaves_the_socket_of_another_copy() {
    let (first, one, path) = door("others");
    let number = || std::fs::symlink_metadata(&path).map_or(0, |meta| meta.ino());
    let before = number();
    // Without the file of the lock, a second copy does not know about the first and moves in.
    std::fs::remove_file(path.with_file_name("socket.lock")).unwrap();
    let two = Arc::new(StandIn::default());
    let second = Door::open(path.clone(), two.clone()).unwrap();
    wait("the second socket", || number() != before);
    let after = number();
    drop(first);
    assert_eq!(
        number(),
        after,
        "the first copy took the second one's socket"
    );
    let url = json!({ "url": "https://example.org" });
    Client::new(&path).ask("OpenUrl", url);
    assert_eq!((one.done().len(), two.done().len()), (0, 1));
    drop(second);
    assert!(!path.exists());
}

/// A waiting copy moves in as soon as the lock is free, so the old socket has to be gone by then:
/// taken away any later, it could be the new one.
#[test]
fn the_socket_goes_before_the_lock() {
    for round in 0..200 {
        let (open, _, path) = door("order");
        let lock = std::fs::File::open(path.with_file_name("socket.lock")).unwrap();
        assert!(lock.try_lock().is_err(), "the lock is not held");
        let waiting = thread::spawn(move || {
            while lock.try_lock().is_err() {
                std::hint::spin_loop();
            }
            path.exists()
        });
        drop(open);
        assert!(!waiting.join().unwrap(), "round {round}");
    }
}

/// Another user, who would even be allowed to open the socket. Needs several users, so it runs in a
/// space of its own, where this program is root and the caller is not.
#[test]
fn another_user() {
    let me = std::env::current_exe().unwrap();
    if let Some(path) = std::env::var_os("DOOR_AS_ANOTHER_USER") {
        let mut client = Client::new(Path::new(&path));
        client.send(&format!("{{\"method\":\"{OURS}.GetInfo\"}}"));
        assert_eq!(client.answer(), None);
        return;
    }
    if std::env::var_os("DOOR_INSIDE").is_some() {
        let dir = PathBuf::from("/mnt");
        let path = dir.join("socket");
        let browser = Arc::new(StandIn::default());
        let _door = Door::open(path.clone(), browser).unwrap();
        wait("the socket", || path.exists());
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o666)).unwrap();
        std::fs::copy(&me, "/mnt/caller").unwrap();
        let caller = |user: &str| {
            let mut command = Command::new("setpriv");
            command.args([
                "--reuid",
                user,
                "--regid",
                user,
                "--clear-groups",
                "/mnt/caller",
            ]);
            command
                .args(["--exact", "another_user"])
                .env("DOOR_AS_ANOTHER_USER", &path);
            command.status().unwrap().success()
        };
        assert!(caller("1"));
        // The same caller as the user of the browser does get an answer, so the check above works.
        assert!(!caller("0"));
        return;
    }
    let script = "mount -t tmpfs -o mode=755 none /mnt && exec \"$0\" --exact another_user";
    let space = ["--user", "--map-root-user", "--map-auto", "--mount"];
    let run = |args: &[&str]| {
        let mut command = Command::new("unshare");
        command.args(space).args(args).env("DOOR_INSIDE", "1");
        command
    };
    // Without a range of users for us, `unshare` fails, but leaves a process behind that keeps its
    // output open. So that is looked at first, and nobody waits for the output of the attempt.
    let name = Command::new("id").arg("-un").output().unwrap().stdout;
    let name = String::from_utf8(name).unwrap();
    let ranges = std::fs::read_to_string("/etc/subuid").unwrap_or_default();
    let has_range = ranges
        .lines()
        .any(|line| line.split(':').next() == Some(name.trim()));
    let quiet = || std::process::Stdio::null();
    let works = || run(&["true"]).stdout(quiet()).stderr(quiet()).status();
    if !(has_range && works().is_ok_and(|done| done.success())) {
        eprintln!("NOT TESTED: this system allows no users of our own");
        return;
    }
    let done = run(&["sh", "-c", script, me.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stdout)
    );
}
