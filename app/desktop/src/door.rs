//! The browser's own socket: `interfaces/io.github.13LA7E.Firmament.Browser1.varlink`. Only for
//! programs of the same user. Never opened by a private window, which is a program of its own.

use crate::browser::{Browser, Downloaded, OpenTab, Shown, Visited, may_open, shown, site};
use crate::varlink::Messages;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const INTERFACE: &str = "io.github.13LA7E.Firmament.Browser1";
const DESCRIPTION: &str =
    include_str!("../../../interfaces/io.github.13LA7E.Firmament.Browser1.varlink");
const SERVICE: &str = "org.varlink.service";
const SERVICE_DESCRIPTION: &str = include_str!("../../../interfaces/org.varlink.service.varlink");

const LONGEST_CALL: usize = 16 << 10;
/// To finish a message that has begun, and to take an answer.
const PATIENCE: Duration = Duration::from_secs(5);
const CONNECTIONS: usize = 8;
/// So that one program can not take all.
const CONNECTIONS_EACH: usize = 4;
const CALLS_A_SECOND: f64 = 10.0;
/// Pages that `Show` knows, for each connection.
const REMEMBERED: usize = 200;
const LONGEST_TEXT: usize = 1024;

/// The open socket. It is closed when this is dropped.
pub struct Door {
    shared: Arc<Shared>,
}

struct Shared {
    path: PathBuf,
    browser: Arc<dyn Browser>,
    state: Mutex<State>,
}

/// The socket while it is open.
struct Own {
    /// Held as long as the socket is ours.
    lock: File,
    /// Which file it is: by now, another copy's could have its name.
    file: (u64, u64),
}

#[derive(Default)]
struct State {
    own: Option<Own>,
    closed: bool,
    /// Open connections for each process.
    connections: HashMap<i32, usize>,
    /// Calls that each process may still make, and when that was worked out.
    calls: HashMap<i32, (f64, Instant)>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where the socket is: in the folder that systemd makes for the user, which is empty after every
/// start of the computer and closed to others. `None` if there is no such folder.
pub fn socket_path() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let meta = fs::metadata(&folder).ok()?;
    let ours = meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o077 == 0;
    (folder.is_absolute() && meta.is_dir() && ours).then(|| folder.join(INTERFACE))
}

impl Door {
    /// Opens the socket, on a thread of its own. If another copy of the browser has it, this one
    /// waits until that copy ends.
    pub fn open(path: PathBuf, browser: Arc<dyn Browser>) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            path,
            browser,
            state: Mutex::default(),
        });
        let there = shared.clone();
        thread::Builder::new()
            .name("desktop socket".into())
            .spawn(move || {
                if let Err(e) = there.serve() {
                    eprintln!("Other programs can't reach the browser: {e}");
                }
            })?;
        Ok(Self { shared })
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        state.closed = true;
        if let Some(own) = state.own.take() {
            let path = &self.shared.path;
            if file_number(path).is_ok_and(|there| there == own.file) {
                let _ = fs::remove_file(path);
            }
            // Only now may another copy move in, or its socket would be the one that is removed.
            drop(own.lock);
        }
    }
}

impl Shared {
    fn serve(self: Arc<Self>) -> io::Result<()> {
        // The lock ends with the process, however that ends. The file stays, since deleting it
        // could take it away from another copy that has just opened it.
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(with_ending(&self.path, ".lock"))?;
        lock.lock()?;
        let listener = {
            let mut state = self.state();
            if state.closed {
                return Ok(());
            }
            // Left behind by a crash: nobody listens there, or we would not have the lock.
            let new = with_ending(&self.path, ".new");
            let _ = fs::remove_file(&new);
            let listener = UnixListener::bind(&new)?;
            fs::set_permissions(&new, fs::Permissions::from_mode(0o600))?;
            let file = file_number(&new)?;
            // Only now can it be found, with the right permissions.
            fs::rename(&new, &self.path)?;
            state.own = Some(Own { lock, file });
            listener
        };
        loop {
            match listener.accept() {
                Ok((client, _)) => {
                    let shared = self.clone();
                    let started = thread::Builder::new()
                        .name("desktop caller".into())
                        .spawn(move || shared.talk(client));
                    if let Err(e) = started {
                        eprintln!("A program could not be answered: {e}");
                    }
                }
                // Too many open files, or a caller that has left again.
                Err(_) => thread::sleep(Duration::from_millis(100)),
            }
            if self.state().closed {
                return Ok(());
            }
        }
    }

    fn talk(&self, client: UnixStream) {
        // As the kernel knows it from when the connection was made, not as the caller says.
        let Ok(peer) = rustix::net::sockopt::socket_peercred(&client) else {
            return;
        };
        if peer.uid != rustix::process::geteuid() {
            return;
        }
        let process = peer.pid.as_raw_nonzero().get();
        {
            let mut state = self.state();
            let all: usize = state.connections.values().sum();
            let each = state.connections.entry(process).or_default();
            if all >= CONNECTIONS || *each >= CONNECTIONS_EACH {
                if *each == 0 {
                    state.connections.remove(&process);
                }
                return;
            }
            *each += 1;
        }
        let _ = Caller {
            shared: self,
            process,
            messages: Messages::new(client, LONGEST_CALL),
            shown: VecDeque::new(),
            next: 0,
        }
        .answer_all();
        let mut state = self.state();
        if let Some(open) = state.connections.get_mut(&process) {
            *open -= 1;
            if *open == 0 {
                state.connections.remove(&process);
            }
        }
    }

    /// Whether this process may call now. Counted for each process, so that connecting anew does
    /// not help.
    fn may_call(&self, process: i32) -> bool {
        let now = Instant::now();
        let mut state = self.state();
        state
            .calls
            .retain(|_, (_, at)| now.duration_since(*at) < Duration::from_secs(5));
        let (left, at) = state.calls.entry(process).or_insert((CALLS_A_SECOND, now));
        let since = now.duration_since(*at).as_secs_f64();
        *left = (*left + since * CALLS_A_SECOND).min(CALLS_A_SECOND);
        *at = now;
        let may = *left >= 1.0;
        if may {
            *left -= 1.0;
        }
        may
    }
}

/// A file's number, which it keeps when it is renamed.
fn file_number(path: &Path) -> io::Result<(u64, u64)> {
    fs::symlink_metadata(path).map(|meta| (meta.dev(), meta.ino()))
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// What `Show` opens.
#[derive(Clone)]
enum Target {
    Tab(u64),
    Address(String),
}

struct Caller<'a> {
    shared: &'a Shared,
    process: i32,
    messages: Messages,
    /// The last pages it was given, with their numbers.
    shown: VecDeque<(i64, Target)>,
    next: i64,
}

enum Refusal {
    /// An error of the protocol, with one parameter.
    Service(&'static str, &'static str, String),
    /// One of ours.
    Ours(&'static str),
    /// The browser does not answer: the connection is closed.
    NoAnswer,
}

fn invalid(parameter: &str) -> Refusal {
    Refusal::Service("InvalidParameter", "parameter", parameter.into())
}

type Answer = Result<Value, Refusal>;

impl Caller<'_> {
    fn answer_all(&mut self) -> io::Result<()> {
        while self.messages.wait()? {
            let end = Instant::now() + PATIENCE;
            let Some(message) = self.messages.read(end, &|| true)? else {
                break;
            };
            // What is not a call can not be answered.
            let Ok(Value::Object(mut call)) = serde_json::from_slice(&message) else {
                break;
            };
            let Some(Value::String(method)) = call.remove("method") else {
                break;
            };
            let parameters = match call.remove("parameters") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(parameters)) => parameters,
                Some(_) => break,
            };
            // The connection would speak another protocol from then on.
            if call.get("upgrade") == Some(&Value::Bool(true)) {
                break;
            }
            let answer = if self.shared.may_call(self.process) {
                self.answer(&method, parameters)
            } else {
                Err(Refusal::Ours("TooManyCalls"))
            };
            if call.get("oneway") == Some(&Value::Bool(true)) {
                continue;
            }
            let answer = match answer {
                Ok(parameters) => json!({ "parameters": parameters }),
                Err(Refusal::Service(error, name, value)) => {
                    json!({ "error": format!("{SERVICE}.{error}"), "parameters": { name: value } })
                }
                Err(Refusal::Ours(error)) => {
                    json!({ "error": format!("{INTERFACE}.{error}"), "parameters": {} })
                }
                Err(Refusal::NoAnswer) => break,
            };
            self.messages.write(&answer, PATIENCE)?;
        }
        Ok(())
    }

    fn answer(&mut self, method: &str, parameters: Map<String, Value>) -> Answer {
        let Some((interface, name)) = method.rsplit_once('.') else {
            return Err(Refusal::Service("MethodNotFound", "method", method.into()));
        };
        let mut given = Given(parameters);
        let browser = &self.shared.browser;
        match (interface, name) {
            (SERVICE, "GetInfo") => {
                given.nothing_else()?;
                Ok(json!({
                    "vendor": "13LA7E",
                    "product": "Constellations",
                    "version": browser.version(),
                    "url": "https://github.com/13LA7E/Odys-Brows",
                    "interfaces": [SERVICE, INTERFACE],
                }))
            }
            (SERVICE, "GetInterfaceDescription") => {
                let wanted = given.text("interface")?;
                given.nothing_else()?;
                let description = match wanted.as_str() {
                    SERVICE => SERVICE_DESCRIPTION,
                    INTERFACE => DESCRIPTION,
                    _ => {
                        return Err(Refusal::Service("InterfaceNotFound", "interface", wanted));
                    }
                };
                Ok(json!({ "description": description }))
            }
            (INTERFACE, "GetInfo") => {
                given.nothing_else()?;
                let allowed = browser.allowed();
                Ok(json!({
                    "name": "Constellations",
                    "version": browser.version(),
                    "searchTabs": allowed.tabs,
                    "searchHistory": allowed.history,
                    "listDownloads": allowed.downloads,
                }))
            }
            (INTERFACE, "OpenUrl") => {
                let url = given.text("url")?;
                given.nothing_else()?;
                let url = may_open(&url).ok_or_else(|| invalid("url"))?;
                browser.open(url).ok_or(Refusal::NoAnswer)?;
                Ok(json!({}))
            }
            (INTERFACE, "SearchTabs") => {
                self.switched_on(browser.allowed().tabs)?;
                let (text, limit) = given.search()?;
                let tabs = browser.tabs().ok_or(Refusal::NoAnswer)?;
                let found = tabs.into_iter().filter_map(|OpenTab { id, title, url }| {
                    let page = shown(&title, &url).filter(|page| page.contains(&text))?;
                    Some((page, Target::Tab(id)))
                });
                let found: Vec<_> = found.take(limit).collect();
                let tabs = found.into_iter().map(|(page, to)| self.page(page, to));
                Ok(json!({ "tabs": tabs.collect::<Vec<_>>() }))
            }
            (INTERFACE, "SearchHistory") => {
                self.switched_on(browser.allowed().history)?;
                let (text, limit) = given.search()?;
                let found = self.search_history(&text, limit)?;
                let visits = found.into_iter().map(|(page, to, when)| {
                    json!({ "page": self.page(page, to), "visited": when.saturating_mul(1_000_000) })
                });
                Ok(json!({ "visits": visits.collect::<Vec<_>>() }))
            }
            (INTERFACE, "Show") => {
                let id = given.0.remove("id").and_then(|id| id.as_i64());
                let id = id.ok_or_else(|| invalid("id"))?;
                given.nothing_else()?;
                let target = self.shown.iter().find(|(known, _)| *known == id);
                let target = target.map(|(_, target)| target.clone());
                let allowed = browser.allowed();
                match target.ok_or(Refusal::Ours("NotThere"))? {
                    Target::Tab(tab) => {
                        self.switched_on(allowed.tabs)?;
                        if !browser.show(tab).ok_or(Refusal::NoAnswer)? {
                            return Err(Refusal::Ours("NotThere"));
                        }
                    }
                    Target::Address(url) => {
                        self.switched_on(allowed.history)?;
                        browser.open(url).ok_or(Refusal::NoAnswer)?;
                    }
                }
                Ok(json!({}))
            }
            (INTERFACE, "ListDownloads") => {
                self.switched_on(browser.allowed().downloads)?;
                let limit = given.limit()?;
                given.nothing_else()?;
                let all = browser.downloads().ok_or(Refusal::NoAnswer)?;
                let downloads = all.into_iter().take(limit).map(download);
                Ok(json!({ "downloads": downloads.collect::<Vec<_>>() }))
            }
            (SERVICE | INTERFACE, _) => {
                Err(Refusal::Service("MethodNotFound", "method", method.into()))
            }
            _ => Err(Refusal::Service(
                "InterfaceNotFound",
                "interface",
                interface.into(),
            )),
        }
    }

    fn switched_on(&self, on: bool) -> Result<(), Refusal> {
        on.then_some(()).ok_or(Refusal::Ours("SwitchedOff"))
    }

    /// Each address once, the last visit first.
    fn search_history(
        &self,
        text: &str,
        limit: usize,
    ) -> Result<Vec<(Shown, Target, i64)>, Refusal> {
        let end = Instant::now() + PATIENCE;
        let (mut found, mut seen, mut after) = (Vec::new(), HashSet::new(), None);
        loop {
            let visits = self.shared.browser.history(after);
            let visits = visits.ok_or(Refusal::NoAnswer)?;
            let Some(last) = visits.last() else {
                return Ok(found);
            };
            after = Some(last.place);
            for Visited {
                title, url, when, ..
            } in visits
            {
                let Some(page) = shown(&title, &url).filter(|page| page.contains(text)) else {
                    continue;
                };
                if seen.insert(url.clone()) {
                    found.push((page, Target::Address(url), when));
                    if found.len() == limit {
                        return Ok(found);
                    }
                }
            }
            if Instant::now() > end {
                return Ok(found);
            }
        }
    }

    fn page(&mut self, page: Shown, target: Target) -> Value {
        self.next += 1;
        self.shown.push_back((self.next, target));
        if self.shown.len() > REMEMBERED {
            self.shown.pop_front();
        }
        json!({
            "title": page.title,
            "address": page.address,
            "shortened": page.shortened,
            "id": self.next,
        })
    }
}

fn download(entry: Downloaded) -> Value {
    json!({
        "name": entry.name,
        "path": entry.path,
        "site": site(&entry.url),
        "size": entry.size.max(-1),
        "started": entry.when.saturating_mul(1_000_000).min(i64::MAX as u64),
        "state": entry.state,
    })
}

/// The parameters of a call that have not been looked at yet.
struct Given(Map<String, Value>);

impl Given {
    fn text(&mut self, name: &'static str) -> Result<String, Refusal> {
        match self.0.remove(name) {
            Some(Value::String(text)) => Ok(text),
            _ => Err(invalid(name)),
        }
    }

    fn limit(&mut self) -> Result<usize, Refusal> {
        match self.0.remove("limit") {
            None | Some(Value::Null) => Ok(20),
            Some(limit) => limit
                .as_u64()
                .filter(|limit| (1..=50).contains(limit))
                .map(|limit| limit as usize)
                .ok_or_else(|| invalid("limit")),
        }
    }

    /// What to search for, in lower case, and how much of it.
    fn search(&mut self) -> Result<(String, usize), Refusal> {
        let text = self.text("text")?.trim().to_lowercase();
        if text.is_empty() || text.len() > LONGEST_TEXT {
            return Err(invalid("text"));
        }
        let limit = self.limit()?;
        self.nothing_else()?;
        Ok((text, limit))
    }

    /// A misspelt parameter must not be ignored: the caller would believe that it counts.
    fn nothing_else(&self) -> Result<(), Refusal> {
        self.0
            .keys()
            .next()
            .map_or(Ok(()), |name| Err(invalid(name)))
    }
}
