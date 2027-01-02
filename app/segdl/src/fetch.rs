//! Fetches one file over several connections (Q-32) and can go on after a restart (Q-33).
//!
//! The file is a list of pieces. Each connection takes the next one; when none is left, it takes
//! over the second half of the largest piece still being fetched, so that the end does not wait
//! for one slow connection. More connections are added while that makes it faster.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::{part_path, path_key};

/// Files smaller than 8 MiB are left to the engine's single connection.
pub const MIN_BYTES: u64 = 8 * 1024 * 1024;
/// Pieces are not cut smaller than this.
const LEAST_PIECE: u64 = 256 * 1024;
/// Windows fills everything before the place it writes to with zeros first: keep the pieces close.
const LARGEST_PIECE: u64 = if cfg!(windows) { 16 << 20 } else { 32 << 20 };
const FIRST_CONNECTIONS: usize = 8;
const MOST_BY_ITSELF: usize = 16;
pub const MOST_CONNECTIONS: usize = 32;
const TICK: Duration = Duration::from_millis(250);

/// Connections for one file: 0 decides by itself, 1 turns this downloader off.
static CONNECTIONS: AtomicUsize = AtomicUsize::new(0);
/// Bytes a second for all files together; 0 is no limit.
static SPEED_LIMIT: AtomicU64 = AtomicU64::new(0);
/// Files fetched at the same time; 0 is no limit.
static AT_ONCE: AtomicUsize = AtomicUsize::new(0);
/// Where the state of unfinished downloads is kept; `None` (a private window) keeps none.
static KEEP: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_connections(n: usize) {
    CONNECTIONS.store(n.min(MOST_CONNECTIONS), Ordering::Relaxed);
}

/// With one connection the engine is as good, but it knows no limits.
pub fn enabled() -> bool {
    CONNECTIONS.load(Ordering::Relaxed) != 1
        || SPEED_LIMIT.load(Ordering::Relaxed) > 0
        || AT_ONCE.load(Ordering::Relaxed) > 0
}

pub fn set_speed_limit(bytes_per_second: u64) {
    SPEED_LIMIT.store(bytes_per_second, Ordering::Relaxed);
}

pub fn set_at_once(files: usize) {
    AT_ONCE.store(files, Ordering::Relaxed);
}

pub fn set_keep_folder(folder: Option<PathBuf>) {
    *KEEP.lock().unwrap() = folder;
}

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub url: String,
    pub path: PathBuf,
    /// For the host of `url` only.
    pub cookie: Option<String>,
    pub referer: Option<String>,
    pub user_agent: String,
    /// The size the engine was told. Another one means another answer (a form, a one-time link):
    /// then the engine keeps its download.
    pub expect: Option<u64>,
    /// There was a file of this name before, which the person chose to replace.
    pub replaces: bool,
    /// For the private folder: nothing of it is written down elsewhere, so it can't go on after a restart.
    pub private: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Running,
    Paused,
    /// Other files come first (`set_at_once`).
    Waiting,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    Progress {
        received: u64,
        total: u64,
        speed: u64,
        connections: usize,
        phase: Phase,
    },
    Done,
    Cancelled,
    /// `kept`: what is there stays, and `resume` can go on with it.
    Failed {
        error: String,
        kept: bool,
    },
}

pub type Emit = Arc<dyn Fn(Report) + Send + Sync>;

/// What is written down about a download that is not finished. No cookies: they are read from the
/// profile again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub url: String,
    pub path: PathBuf,
    pub total: u64,
    pub referer: Option<String>,
    validator: Option<String>,
    left: Vec<(u64, u64)>,
}

impl Unfinished {
    pub fn received(&self) -> u64 {
        let left: u64 = self.left.iter().map(|(a, b)| b.saturating_sub(*a)).sum();
        self.total.saturating_sub(left)
    }

    /// The parts are whole and inside the file, and the file is as it was left.
    fn sound(&self) -> bool {
        self.left.iter().all(|(a, b)| a < b && *b <= self.total)
            && self.path.is_absolute()
            && std::fs::metadata(part_path(&self.path)).is_ok_and(|m| m.len() == self.total)
    }
}

/// The file with the state of the download to `path`.
fn state_file(folder: &Path, path: &Path) -> PathBuf {
    // FNV-1a: the same name in every version of this program.
    let hash = path
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    folder.join(format!("{hash:016x}.json"))
}

fn write_state(folder: &Path, state: &Unfinished) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let file = state_file(folder, &state.path);
    let new = file.with_extension("part");
    std::fs::write(&new, serde_json::to_vec(state)?)?;
    std::fs::rename(new, file)
}

/// The unfinished download to `path`, if it can go on.
pub fn unfinished(path: &Path) -> Option<Unfinished> {
    let folder = KEEP.lock().unwrap().clone()?;
    let text = std::fs::read(state_file(&folder, path)).ok()?;
    let state: Unfinished = serde_json::from_slice(&text).ok()?;
    (state.path == path && state.sound()).then_some(state)
}

/// Deletes the notes of `folder` on unfinished downloads that were to go into `place`.
pub fn forget_in(folder: &Path, place: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let state = std::fs::read(entry.path())
            .ok()
            .and_then(|t| serde_json::from_slice::<Unfinished>(&t).ok());
        if state.is_some_and(|s| s.path.starts_with(place)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Deletes every unfinished download whose state is in `folder`, and the folder.
pub fn discard_all(folder: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)?.flatten() {
        let state = std::fs::read(entry.path())
            .ok()
            .and_then(|t| serde_json::from_slice::<Unfinished>(&t).ok());
        if let Some(s) = state.filter(|s| state_file(folder, &s.path) == entry.path()) {
            let _ = std::fs::remove_file(part_path(&s.path));
        }
    }
    std::fs::remove_dir_all(folder)
}

/// The program ends. What could not go on later (all of it in a private window) leaves nothing.
pub fn close() {
    let lost: Vec<_> = {
        let jobs = jobs().lock().unwrap();
        let lost = jobs.iter().filter(|(_, c)| !c.kept.load(Ordering::SeqCst));
        lost.map(|(key, c)| (key.clone(), c.clone())).collect()
    };
    for (_, ctl) in &lost {
        ctl.state.store(CANCEL, Ordering::SeqCst);
    }
    let there = || {
        let jobs = jobs().lock().unwrap();
        lost.iter().any(|(key, _)| jobs.contains_key(key))
    };
    let end = Instant::now() + Duration::from_secs(2);
    while there() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Deletes what is there of an unfinished download.
pub fn discard(path: &Path) {
    if let Some(folder) = KEEP.lock().unwrap().clone() {
        let state = state_file(&folder, path);
        // Only what this downloader left: another program may use the same ending.
        if state.exists() {
            let _ = std::fs::remove_file(part_path(path));
            let _ = std::fs::remove_file(state);
        }
    }
}

pub(crate) const RUN: u8 = 0;
pub(crate) const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

pub(crate) struct Ctl {
    pub state: AtomicU8,
    /// It is this file's turn.
    pub turn: AtomicBool,
    /// What is missing is written down: it can go on after a restart.
    pub kept: AtomicBool,
}

impl Ctl {
    pub fn cancelled(&self) -> bool {
        self.state.load(Ordering::SeqCst) == CANCEL
    }

    pub fn running(&self) -> bool {
        self.state.load(Ordering::SeqCst) == RUN && self.turn.load(Ordering::SeqCst)
    }
}

pub(crate) fn jobs() -> &'static Mutex<HashMap<String, Arc<Ctl>>> {
    static J: OnceLock<Mutex<HashMap<String, Arc<Ctl>>>> = OnceLock::new();
    J.get_or_init(Default::default)
}

pub(crate) fn control_of() -> Arc<Ctl> {
    Arc::new(Ctl {
        state: AtomicU8::new(RUN),
        turn: AtomicBool::new(false),
        kept: AtomicBool::new(false),
    })
}
pub(crate) fn at_once() -> usize {
    AT_ONCE.load(Ordering::Relaxed)
}

/// Pause, resume or cancel one of our active downloads, by its path.
pub fn control(path: &str, action: &str) -> bool {
    let Some(ctl) = jobs().lock().unwrap().get(&path_key(path)).cloned() else {
        return false;
    };
    let to = match action {
        "pause" => PAUSE,
        "resume" => RUN,
        "cancel" => CANCEL,
        _ => return true,
    };
    // A cancelled download does not come back.
    let now = ctl.state.load(Ordering::SeqCst);
    if now != CANCEL {
        let _ = ctl
            .state
            .compare_exchange(now, to, Ordering::SeqCst, Ordering::SeqCst);
    }
    true
}

/// Who may fetch now, when only some files do at the same time.
#[derive(Default)]
pub(crate) struct Turns {
    fetching: HashSet<String>,
    waiting: VecDeque<String>,
}

impl Turns {
    /// Whether `key` may fetch; if not, it stands in the line.
    pub fn ask(&mut self, key: &str, most: usize) -> bool {
        if self.fetching.contains(key) {
            return true;
        }
        if !self.waiting.iter().any(|k| k == key) {
            self.waiting.push_back(key.to_string());
        }
        let free = most == 0 || self.fetching.len() < most;
        if free && (most == 0 || self.waiting.front().is_some_and(|k| k == key)) {
            self.waiting.retain(|k| k != key);
            self.fetching.insert(key.to_string());
            return true;
        }
        false
    }

    pub fn leave(&mut self, key: &str) {
        self.fetching.remove(key);
        self.waiting.retain(|k| k != key);
    }
}

pub(crate) fn turns() -> std::sync::MutexGuard<'static, Turns> {
    static T: OnceLock<Mutex<Turns>> = OnceLock::new();
    T.get_or_init(Default::default).lock().unwrap()
}

/// Waits until `n` more bytes fit under the speed limit.
pub(crate) async fn allow(n: u64) {
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let limit = SPEED_LIMIT.load(Ordering::Relaxed);
    if limit == 0 {
        return;
    }
    let until = {
        let mut next = NEXT.lock().unwrap();
        let now = Instant::now();
        // Windows wakes up to 16 ms late, much longer than a small step takes: that much is caught up.
        let late = Duration::from_millis(60);
        let at = next.map_or(now, |n| n.max(now.checked_sub(late).unwrap_or(now)));
        let after = at + Duration::from_secs_f64(n as f64 / limit as f64);
        *next = Some(after);
        after
    };
    if until > Instant::now() {
        tokio::time::sleep_until(until.into()).await;
    }
}

pub(crate) fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| builder().build().expect("http client"))
}

pub(crate) fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        // HTTP/2 could put all of them into one connection, and with it lose what they are for.
        .http1_only()
        .connect_timeout(Duration::from_secs(15))
        .pool_max_idle_per_host(MOST_CONNECTIONS)
        .redirect(crate::stream::onward())
}

fn host_of(u: &str) -> String {
    reqwest::Url::parse(u)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
        .unwrap_or_default()
}

fn ask_for(
    url: &str,
    req: &Request,
    from: u64,
    to: u64,
    validator: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut b = client()
        .get(url)
        .header("User-Agent", &req.user_agent)
        .header("Accept", "*/*")
        .header("Accept-Encoding", "identity")
        .header("Range", format!("bytes={from}-{}", to - 1));
    if let Some(r) = &req.referer {
        b = b.header("Referer", r.as_str());
    }
    // Cookies belong to the origin host only (do not pass along to third-party redirects).
    if let Some(c) = &req.cookie
        && host_of(url) == host_of(&req.url)
        && url.starts_with("https://") == req.url.starts_with("https://")
    {
        b = b.header("Cookie", c.as_str());
    }
    if let Some(v) = validator {
        b = b.header("If-Range", v);
    }
    b
}

struct Source {
    /// Where the redirects ended.
    url: String,
    total: u64,
    /// A strong ETag, or when the file was changed: parts of two versions are never mixed.
    validator: Option<String>,
}

/// Asks for the first byte. `None`: this server does not give parts of a file.
async fn probe(req: &Request) -> Option<Source> {
    let resp = ask_for(&req.url, req, 0, 1, None).send().await.ok()?;
    if resp.status().as_u16() != 206 {
        return None;
    }
    let header = |name: &str| Some(resp.headers().get(name)?.to_str().ok()?.to_string());
    let total = header("content-range")?
        .rsplit('/')
        .next()?
        .trim()
        .parse()
        .ok()?;
    let validator = header("etag")
        .filter(|v| !v.starts_with("W/"))
        .or_else(|| header("last-modified"));
    Some(Source {
        url: resp.url().to_string(),
        total,
        validator,
    })
}

/// A piece one connection is fetching.
#[derive(Clone, Copy, Debug)]
struct Piece {
    /// The next byte to take from the network.
    next: u64,
    end: u64,
    /// Everything before this is in the file.
    written: u64,
}

#[derive(Debug, Default)]
struct Plan {
    queue: VecDeque<(u64, u64)>,
    active: HashMap<usize, Piece>,
}

impl Plan {
    fn new(left: &[(u64, u64)], largest: u64) -> Self {
        let mut queue = VecDeque::new();
        for &(mut a, b) in left {
            while a < b {
                let e = (a + largest).min(b);
                queue.push_back((a, e));
                a = e;
            }
        }
        Self {
            queue,
            ..Default::default()
        }
    }

    /// The next piece for connection `who`: from the list, or half of the largest one in work.
    fn take(&mut self, who: usize) -> Option<Piece> {
        let (next, end) = match self.queue.pop_front() {
            Some(p) => p,
            None => {
                let big = self
                    .active
                    .values_mut()
                    .max_by_key(|p| p.end - p.next)
                    .filter(|p| p.end - p.next >= 2 * LEAST_PIECE)?;
                let middle = big.next + (big.end - big.next) / 2;
                (middle, std::mem::replace(&mut big.end, middle))
            }
        };
        let piece = Piece {
            next,
            end,
            written: next,
        };
        self.active.insert(who, piece);
        Some(piece)
    }

    fn has_work(&self) -> bool {
        !self.queue.is_empty()
            || self
                .active
                .values()
                .any(|p| p.end - p.next >= 2 * LEAST_PIECE)
    }

    /// Up to `n` bytes that arrived for `who`: how many of them are still its own.
    fn claim(&mut self, who: usize, n: u64) -> u64 {
        let Some(p) = self.active.get_mut(&who) else {
            return 0;
        };
        let n = n.min(p.end - p.next);
        p.next += n;
        n
    }

    fn wrote(&mut self, who: usize, n: u64) {
        if let Some(p) = self.active.get_mut(&who) {
            p.written += n;
        }
    }

    /// `who` stops: what it did not get goes back to the front of the list.
    fn give_back(&mut self, who: usize) {
        if let Some(p) = self.active.remove(&who)
            && p.written < p.end
        {
            self.queue.push_front((p.written, p.end));
        }
    }

    fn left(&self) -> Vec<(u64, u64)> {
        let mut all: Vec<_> = self
            .queue
            .iter()
            .copied()
            .chain(self.active.values().map(|p| (p.written, p.end)))
            .filter(|(a, b)| a < b)
            .collect();
        all.sort_unstable();
        all
    }
}

/// Why it ended early.
#[derive(Clone, Debug, PartialEq)]
enum Stop {
    Cancelled,
    /// The parts that are there are of no use any more.
    Useless(String),
    Trouble(String),
}

struct Shared<'a> {
    req: &'a Request,
    source: &'a Source,
    part: &'a Path,
    ctl: &'a Ctl,
    plan: Mutex<Plan>,
    received: AtomicU64,
    alive: AtomicUsize,
    /// The server does not want more connections.
    refused: AtomicBool,
    stop: Mutex<Option<Stop>>,
}

impl Shared<'_> {
    fn end(&self, why: Stop) {
        self.stop.lock().unwrap().get_or_insert(why);
    }

    fn over(&self) -> bool {
        self.ctl.cancelled() || self.stop.lock().unwrap().is_some()
    }
}

/// One connection. Ends when there is nothing left to do, or when others can do it better.
async fn connection(all: &Shared<'_>, who: usize) {
    all.alive.fetch_add(1, Ordering::Relaxed);
    fetch_pieces(all, who).await;
    all.plan.lock().unwrap().give_back(who);
    all.alive.fetch_sub(1, Ordering::Relaxed);
}

async fn fetch_pieces(all: &Shared<'_>, who: usize) {
    let mut file = match OpenOptions::new().write(true).open(all.part) {
        Ok(f) => f,
        Err(e) => return all.end(Stop::Trouble(format!("The file could not be written: {e}"))),
    };
    let mut attempts = 0u32;
    loop {
        while !all.over() && !all.ctl.running() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if all.over() {
            return;
        }
        let Some(piece) = all.plan.lock().unwrap().take(who) else {
            return;
        };
        let got = fetch_piece(all, who, piece, &mut file).await;
        all.plan.lock().unwrap().give_back(who);
        match got {
            Ok(()) => attempts = 0,
            Err(Trouble::End(why)) => return all.end(why),
            Err(Trouble::Again { error, some, busy }) => {
                if some {
                    attempts = 0;
                }
                attempts += 1;
                // Others are getting through: leave it to them.
                let others = all.alive.load(Ordering::Relaxed) > 1;
                if others && (busy || attempts > 2) {
                    all.refused.fetch_or(busy, Ordering::Relaxed);
                    return;
                }
                if attempts > 8 {
                    return all.end(Stop::Trouble(error));
                }
                let pause = Duration::from_millis(300 << attempts.min(5));
                let until = Instant::now() + pause;
                while Instant::now() < until && !all.over() {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }
}

enum Trouble {
    End(Stop),
    /// Worth another try. `some`: bytes arrived before it; `busy`: the server asks for less.
    Again {
        error: String,
        some: bool,
        busy: bool,
    },
}

async fn fetch_piece(
    all: &Shared<'_>,
    who: usize,
    piece: Piece,
    file: &mut std::fs::File,
) -> Result<(), Trouble> {
    let again = |error: &str, some| Trouble::Again {
        error: error.to_string(),
        some,
        busy: false,
    };
    let wait = Duration::from_secs(30);
    let validator = all.source.validator.as_deref();
    let ask = ask_for(&all.source.url, all.req, piece.next, piece.end, validator);
    let resp = match tokio::time::timeout(wait, ask.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => return Err(again(&plain(&e), false)),
        Err(_) => return Err(again("The server took too long to answer.", false)),
    };
    let code = resp.status().as_u16();
    match code {
        206 => {
            // Some servers answer with another part than the one asked for.
            let from = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("bytes ")?.split('-').next()?.parse().ok());
            if from != Some(piece.next) {
                let error = "The server sent the wrong part of the file.";
                return Err(Trouble::End(Stop::Useless(error.into())));
            }
        }
        200 | 412 | 416 => {
            let error = "The file on the server changed. Download it again.";
            return Err(Trouble::End(Stop::Useless(error.into())));
        }
        _ => {
            return Err(Trouble::Again {
                error: format!("The server answered {code}."),
                some: false,
                busy: matches!(code, 403 | 429 | 503 | 509),
            });
        }
    }
    let disk = |e: std::io::Error| {
        Trouble::End(Stop::Trouble(format!("The file could not be written: {e}")))
    };
    file.seek(SeekFrom::Start(piece.next)).map_err(disk)?;
    let mut stream = resp.bytes_stream();
    let mut some = false;
    loop {
        if all.over() || !all.ctl.running() {
            return Ok(());
        }
        let bytes = match tokio::time::timeout(wait, stream.next()).await {
            Ok(Some(Ok(b))) => b,
            Ok(Some(Err(e))) => return Err(again(&plain(&e), some)),
            Ok(None) => return Err(again("The connection closed early.", some)),
            Err(_) => return Err(again("The connection stalled.", some)),
        };
        // Under a speed limit in small steps, so that it goes evenly.
        let limited = SPEED_LIMIT.load(Ordering::Relaxed) > 0;
        let step = if limited {
            32 * 1024
        } else {
            bytes.len().max(1)
        };
        for bytes in bytes.chunks(step) {
            allow(bytes.len() as u64).await;
            if all.over() || !all.ctl.running() {
                return Ok(());
            }
            // Another connection may have taken over the end of this piece meanwhile.
            let mine = all.plan.lock().unwrap().claim(who, bytes.len() as u64);
            if mine > 0 {
                file.write_all(&bytes[..mine as usize]).map_err(disk)?;
                some = true;
                all.received.fetch_add(mine, Ordering::Relaxed);
            }
            let mut plan = all.plan.lock().unwrap();
            plan.wrote(who, mine);
            if plan.active.get(&who).is_none_or(|p| p.next >= p.end) {
                return Ok(());
            }
        }
    }
}

/// An error in words, without the address (it may hold a key).
fn plain(e: &reqwest::Error) -> String {
    if e.is_connect() {
        "The server could not be reached.".into()
    } else if e.is_timeout() {
        "The server took too long to answer.".into()
    } else {
        "The connection broke off.".into()
    }
}

/// Fetches what `left` names into the part file.
async fn fetch(
    emit: &Emit,
    req: &Request,
    source: &Source,
    left: Vec<(u64, u64)>,
    ctl: &Ctl,
    key: &str,
) -> Result<(), Stop> {
    let part = part_path(&req.path);
    let chosen = CONNECTIONS.load(Ordering::Relaxed);
    let (first, most) = match chosen {
        // Each one holds some more ready than the limit asks for.
        0 if SPEED_LIMIT.load(Ordering::Relaxed) > 0 => (4, MOST_BY_ITSELF),
        0 => (FIRST_CONNECTIONS, MOST_BY_ITSELF),
        n => (n, n),
    };
    let missing: u64 = left.iter().map(|(a, b)| b - a).sum();
    let largest = (missing / (most as u64 * 2)).clamp(1 << 20, LARGEST_PIECE);
    let all = Shared {
        req,
        source,
        part: &part,
        ctl,
        plan: Mutex::new(Plan::new(&left, largest)),
        received: AtomicU64::new(source.total - missing),
        alive: AtomicUsize::new(0),
        refused: AtomicBool::new(false),
        stop: Mutex::new(None),
    };
    // Without a mark of the file's version nobody could tell later whether it is still the same.
    let keep = KEEP
        .lock()
        .unwrap()
        .clone()
        .filter(|_| source.validator.is_some() && !req.private);
    let state = |left| Unfinished {
        url: req.url.clone(),
        path: req.path.clone(),
        total: source.total,
        referer: req.referer.clone(),
        validator: source.validator.clone(),
        left,
    };
    // Written down at once: a crash in the first seconds leaves no part file nobody knows of.
    if let Some(folder) = &keep {
        let written = write_state(folder, &state(all.plan.lock().unwrap().left()));
        ctl.kept.store(written.is_ok(), Ordering::SeqCst);
    }

    let mut connections = FuturesUnordered::new();
    let mut names = 0usize;
    let mut want = first;
    let mut settled = chosen != 0;
    let mut samples: VecDeque<(Instant, u64)> = VecDeque::new();
    let mut measured = (Instant::now(), all.received.load(Ordering::Relaxed), 0.0f64);
    let mut saved = Instant::now();
    let mut saving: Option<tokio::task::JoinHandle<()>> = None;
    let mut phase = Phase::Running;
    let mut ticks = tokio::time::interval(TICK);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut count = 0u32;
    let mut before = 0u64;
    loop {
        tokio::select! {
            Some(()) = connections.next(), if !connections.is_empty() => {
                let nothing_left = all.plan.lock().unwrap().left().is_empty();
                if nothing_left || all.over() {
                    // The others notice it by themselves, at the latest when a wait ends; nobody
                    // needs what they are still waiting for.
                    break;
                }
                continue;
            }
            _ = ticks.tick() => {}
        }
        if all.over() {
            break;
        }
        count += 1;
        let now = Instant::now();
        let received = all.received.load(Ordering::Relaxed);

        // Whose turn is it?
        let paused = ctl.state.load(Ordering::SeqCst) == PAUSE;
        let turn = if paused {
            turns().leave(key);
            false
        } else {
            turns().ask(key, AT_ONCE.load(Ordering::Relaxed))
        };
        let was = ctl.turn.swap(turn, Ordering::SeqCst);
        let new = match (paused, turn) {
            (true, _) => Phase::Paused,
            (_, false) => Phase::Waiting,
            _ => Phase::Running,
        };
        let changed = new != phase;
        phase = new;
        if turn && !was {
            samples.clear();
            measured = (now, received, 0.0);
        }

        if phase == Phase::Running {
            // More connections, as long as each step makes it at least a tenth faster.
            let secs = (now - measured.0).as_secs_f64();
            if !settled && secs >= 0.7 {
                let speed = (received - measured.1) as f64 / secs;
                let limited = SPEED_LIMIT.load(Ordering::Relaxed) > 0;
                if limited || all.refused.load(Ordering::Relaxed) || want >= most {
                    settled = true;
                } else if received > measured.1 {
                    if speed > measured.2 * 1.1 {
                        want = (want + 4).min(most);
                    } else {
                        settled = true;
                    }
                }
                measured = (now, received, speed);
            }
            // Brings back the ones a break of the line cost, but only once something arrives again:
            // the last one gives up in the end, and must not get company for ever.
            let moves = names < want || received > before;
            let want = match all.refused.load(Ordering::Relaxed) {
                false if moves => want,
                _ => 1,
            };
            while connections.len() < want && all.plan.lock().unwrap().has_work() {
                names += 1;
                connections.push(connection(&all, names));
            }
            before = received;
        }
        samples.push_back((now, received));
        while samples.len() > 2 && now - samples[0].0 > Duration::from_secs(3) {
            samples.pop_front();
        }
        if count.is_multiple_of(2) || changed || count == 1 {
            let (t, b) = samples[0];
            let secs = (now - t).as_secs_f64();
            let speed = if phase == Phase::Running && secs > 0.4 {
                (received.saturating_sub(b)) as f64 / secs
            } else {
                0.0
            };
            emit(Report::Progress {
                received,
                total: source.total,
                speed: speed as u64,
                connections: all.alive.load(Ordering::Relaxed),
                phase,
            });
        }

        let due = saved.elapsed() > Duration::from_secs(5) || (changed && phase != Phase::Running);
        if let Some(folder) = &keep
            && due
            && saving.as_ref().is_none_or(|s| s.is_finished())
        {
            saved = now;
            // First what is written, then what the list says about it: after a power cut the list
            // never claims more than the disk has.
            let state = state(all.plan.lock().unwrap().left());
            let (folder, part) = (folder.clone(), part.clone());
            saving = Some(tokio::task::spawn_blocking(move || {
                let synced = OpenOptions::new()
                    .write(true)
                    .open(part)
                    .and_then(|f| f.sync_data());
                if synced.is_ok() {
                    let _ = write_state(&folder, &state);
                }
            }));
        }
    }
    drop(connections);
    if let Some(s) = saving {
        let _ = s.await;
    }
    let left = all.plan.lock().unwrap().left();
    let stop = all.stop.lock().unwrap().take();
    let result = if ctl.cancelled() {
        Err(Stop::Cancelled)
    } else if left.is_empty() {
        Ok(())
    } else {
        Err(stop.unwrap_or_else(|| Stop::Trouble("The download ended early.".into())))
    };
    if let (Some(folder), Err(Stop::Trouble(_))) = (&keep, &result) {
        let _ = write_state(folder, &state(left));
    }
    result
}

pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("segdl tokio runtime")
    })
}

/// [`take_over`] on threads of its own.
pub fn spawn<F>(emit: Emit, req: Request, decide: F)
where
    F: FnOnce(Option<Stopped>) + Send + 'static,
{
    runtime().spawn(take_over(emit, req, decide));
}

/// Goes on with an unfinished download, on threads of its own.
pub fn spawn_resume(emit: Emit, req: Request, state: Unfinished) {
    runtime().spawn(resume(emit, req, state));
}

/// Says how the engine's own download ended: `true`, it stopped; `false`, it had the whole file (or
/// was cancelled) before it could be stopped.
pub type Stopped = oneshot::Sender<bool>;

/// [`take_over`] without an engine that has begun already.
pub async fn run<F: FnOnce(bool)>(emit: Emit, req: Request, decide: F) {
    let decide = |stopped: Option<Stopped>| {
        decide(stopped.is_some());
        stopped.map(|s| s.send(true));
    };
    begin(emit, req, false, decide).await;
}

/// How long the engine may take to give its file the final name. After that it keeps its download.
const NAMED_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });

/// The engine gives its unfinished file the final name soon after the start. Stopped before that, it
/// does so all the same and deletes it then, and with it whatever has the name by now. On Windows the
/// shell does the renaming, and nothing is to be seen under that name until it is done. So it is
/// stopped only once its file is there: when that is gone, it is gone for good.
async fn engine_has_named(path: &Path) -> bool {
    let since = Instant::now();
    while !path.exists() {
        if since.elapsed() > NAMED_WITHIN {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    true
}

/// Fetches a file the engine has begun with. `decide(None)`: the engine keeps its download.
/// `decide(Some(stopped))`: the engine is to stop and say so. Until then nothing is fetched: it
/// writes to the same name, and stopping it at the very end deletes what is there.
pub async fn take_over<F: FnOnce(Option<Stopped>)>(emit: Emit, req: Request, decide: F) {
    begin(emit, req, true, decide).await;
}

async fn begin<F: FnOnce(Option<Stopped>)>(emit: Emit, req: Request, engine: bool, decide: F) {
    let source = if enabled() && req.expect.is_none_or(|n| n >= MIN_BYTES) {
        tokio::time::timeout(Duration::from_secs(10), probe(&req))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let fits = |s: &Source| s.total >= MIN_BYTES && req.expect.is_none_or(|n| n == s.total);
    let Some(source) = source.filter(fits) else {
        return decide(None);
    };
    // One that is to be replaced is there already; the engine's has another name until it is whole.
    if engine && !engine_has_named(&req.path).await {
        return decide(None);
    }
    let part = part_path(&req.path);
    let made = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&part)
        .and_then(|f| f.set_len(source.total));
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
        return decide(None);
    }
    let (stopped, answer) = oneshot::channel();
    decide(Some(stopped));
    let answer = tokio::time::timeout(Duration::from_secs(5), answer).await;
    if let Ok(Ok(false)) = answer {
        let _ = std::fs::remove_file(&part);
        return;
    }
    let left = vec![(0, source.total)];
    carry_out(&emit, &req, &source, left, Some(Instant::now())).await;
}

/// Goes on with an unfinished download, if the server still has the same file.
pub async fn resume(emit: Emit, req: Request, state: Unfinished) {
    let key = path_key(&req.path.to_string_lossy());
    if jobs().lock().unwrap().contains_key(&key) {
        return;
    }
    let source = tokio::time::timeout(Duration::from_secs(20), probe(&req)).await;
    match source.ok().flatten() {
        None => emit(Report::Failed {
            error: "The server does not answer, or does not give the rest of this file.".into(),
            kept: true,
        }),
        Some(s) if s.total != state.total || s.validator != state.validator => {
            discard(&req.path);
            emit(Report::Failed {
                error: "The file on the server changed. Download it again.".into(),
                kept: false,
            });
        }
        Some(source) => carry_out(&emit, &req, &source, state.left, None).await,
    }
}

/// The engine's file has the final name when it is stopped (`engine_has_named`). It deletes that later,
/// and must not find ours there.
async fn engine_is_gone(stopped: Instant, path: &Path, replaces: bool) {
    tokio::time::sleep_until((stopped + Duration::from_millis(150)).into()).await;
    // A file that is to be replaced stays there, of course.
    let most = Duration::from_secs(if replaces { 1 } else { 30 });
    while path.exists() && stopped.elapsed() < most {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn carry_out(
    emit: &Emit,
    req: &Request,
    source: &Source,
    left: Vec<(u64, u64)>,
    engine_stopped: Option<Instant>,
) {
    let key = path_key(&req.path.to_string_lossy());
    let ctl = control_of();
    jobs().lock().unwrap().insert(key.clone(), ctl.clone());
    let result = fetch(emit, req, source, left, &ctl, &key).await;
    turns().leave(&key);
    let part = part_path(&req.path);
    let forget = || {
        let _ = std::fs::remove_file(&part);
        discard(&req.path);
    };
    // Before it is off the list of jobs: `close` waits for that.
    if result == Err(Stop::Cancelled) {
        forget();
    }
    jobs().lock().unwrap().remove(&key);
    match result {
        Ok(()) => {
            if let Some(stopped) = engine_stopped {
                engine_is_gone(stopped, &req.path, req.replaces).await;
            }
            let moved = std::fs::rename(&part, &req.path).or_else(|_| {
                std::fs::copy(&part, &req.path)
                    .map(|_| ())
                    .and_then(|_| std::fs::remove_file(&part))
            });
            forget();
            emit(match moved {
                Ok(()) => Report::Done,
                Err(e) => Report::Failed {
                    error: format!("The file could not be saved: {e}"),
                    kept: false,
                },
            });
        }
        Err(Stop::Cancelled) => emit(Report::Cancelled),
        Err(Stop::Useless(error)) => {
            forget();
            emit(Report::Failed { error, kept: false });
        }
        Err(Stop::Trouble(error)) => {
            let kept = unfinished(&req.path).is_some_and(|s| s.received() > 0);
            if !kept {
                forget();
            }
            emit(Report::Failed { error, kept });
        }
    }
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
