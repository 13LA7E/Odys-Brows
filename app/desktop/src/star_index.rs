//! Asks `star-index`, a service of its own: `interfaces/io.github.13LA7E.Firmament.Index1.varlink`.

use crate::files::{Failure, File, FileSearch, Found, Kind};
use crate::varlink::Messages;
use base64::Engine;
use rustix::io::Errno;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, socket_with};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const INTERFACE: &str = "io.github.13LA7E.Firmament.Index1";
const SOCKET: &str = "/run/star-index/socket";
/// A search takes a few milliseconds. Whoever waits longer than this wants to know why.
const PATIENCE: Duration = Duration::from_secs(3);
const LONGEST_ANSWER: usize = 4 << 20;
/// The service allows no more.
const MOST: usize = 200;
const LONGEST_TEXT: usize = 1024;

pub struct StarIndex {
    socket: PathBuf,
    /// Kept between two searches: connecting anew would take longer than the search.
    connection: Mutex<Option<Connection>>,
}

struct Connection {
    messages: Messages,
    /// The service has once said that it has seen all disks.
    complete: bool,
}

impl Default for StarIndex {
    fn default() -> Self {
        // For the live checks. Whoever sets our environment could start any program anyway.
        let other = std::env::var_os("CONSTELLATIONS_STAR_INDEX").map(PathBuf::from);
        Self::at(other.unwrap_or_else(|| SOCKET.into()))
    }
}

impl StarIndex {
    pub fn at(socket: PathBuf) -> Self {
        Self {
            socket,
            connection: Mutex::new(None),
        }
    }

    fn connect(&self) -> Result<Connection, Failure> {
        let socket = connect(&self.socket).map_err(|e| match e {
            Errno::NOENT | Errno::CONNREFUSED => Failure::Missing,
            // It is there, but has not accepted anybody for long.
            Errno::AGAIN => Failure::Slow,
            _ => Failure::Broken,
        })?;
        Ok(Connection {
            messages: Messages::new(socket, LONGEST_ANSWER),
            complete: false,
        })
    }
}

/// Without waiting: `UnixStream::connect` would wait for ever for a service that is frozen.
fn connect(path: &Path) -> Result<UnixStream, Errno> {
    let how = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
    let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, how, None)?;
    rustix::net::connect(&socket, &SocketAddrUnix::new(path)?)?;
    let socket = UnixStream::from(socket);
    socket.set_nonblocking(false).map_err(|_| Errno::IO)?;
    Ok(socket)
}

impl FileSearch for StarIndex {
    fn search(
        &self,
        text: &str,
        limit: usize,
        give_up: &dyn Fn() -> bool,
    ) -> Result<Found, Failure> {
        // No file name is that long, and the service refuses it.
        if text.is_empty() || text.len() > LONGEST_TEXT {
            return Ok(Found::default());
        }
        let end = Instant::now() + PATIENCE;
        let mut kept = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Taken out: after any failure it is not used again, because a late answer could come.
        if let Some(mut connection) = kept.take() {
            match connection.search(text, limit, end, give_up) {
                // The service has been started anew since the last search.
                Err(Failure::Broken) => {}
                done => {
                    *kept = done.is_ok().then_some(connection);
                    return done;
                }
            }
        }
        let mut connection = self.connect()?;
        let done = connection.search(text, limit, end, give_up);
        *kept = done.is_ok().then_some(connection);
        done
    }
}

impl Connection {
    fn search(
        &mut self,
        text: &str,
        limit: usize,
        end: Instant,
        give_up: &dyn Fn() -> bool,
    ) -> Result<Found, Failure> {
        // Both at once saves a round.
        let ask_state = !self.complete;
        if ask_state {
            self.send("Status", &json!({}))?;
        }
        let limit = limit.clamp(1, MOST);
        self.send("Search", &json!({ "text": text, "limit": limit }))?;
        if ask_state {
            let status = self.answer(end, give_up)?;
            self.complete = status["state"].as_str().ok_or(Failure::Broken)? != "starting";
        }
        let answer = self.answer(end, give_up)?;
        let files = answer["files"].as_array().ok_or(Failure::Broken)?;
        let files = files.iter().take(limit).map(file);
        Ok(Found {
            files: files.collect::<Option<_>>().ok_or(Failure::Broken)?,
            more: answer["next"].is_i64(),
            incomplete: !self.complete,
        })
    }

    fn send(&mut self, method: &str, parameters: &Value) -> Result<(), Failure> {
        let call = json!({ "method": format!("{INTERFACE}.{method}"), "parameters": parameters });
        self.messages
            .write(&call, PATIENCE)
            .map_err(|_| Failure::Broken)
    }

    fn answer(&mut self, end: Instant, give_up: &dyn Fn() -> bool) -> Result<Value, Failure> {
        let message = self.messages.read(end, &|| !give_up());
        let message = message.map_err(|e| match e.kind() {
            ErrorKind::TimedOut => Failure::Slow,
            ErrorKind::ConnectionAborted => Failure::GivenUp,
            _ => Failure::Broken,
        })?;
        let answer: Value = serde_json::from_slice(&message.ok_or(Failure::Broken)?)
            .map_err(|_| Failure::Broken)?;
        match answer.get("error") {
            None => answer.get("parameters").cloned().ok_or(Failure::Broken),
            Some(error) => Err(match error.as_str() {
                Some(
                    "org.varlink.service.InterfaceNotFound"
                    | "org.varlink.service.MethodNotFound"
                    | "org.varlink.service.MethodNotImplemented"
                    | "org.varlink.service.InvalidParameter",
                ) => Failure::OtherVersion,
                _ => Failure::Broken,
            }),
        }
    }
}

/// `None` if it makes no sense.
fn file(described: &Value) -> Option<File> {
    let path = match described["pathBytes"].as_str() {
        Some(exact) => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(exact)
                .ok()?;
            PathBuf::from(OsString::from_vec(bytes))
        }
        None => PathBuf::from(described["path"].as_str()?),
    };
    // Opened later, so nothing that would mean something else depending on where we are.
    if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
        return None;
    }
    Some(File {
        path,
        kind: match described["kind"].as_str()? {
            "folder" => Kind::Folder,
            "file" => Kind::File,
            "link" => Kind::Link,
            // Later versions may know more kinds.
            _ => Kind::Other,
        },
        size: u64::try_from(described["size"].as_i64()?).ok()?,
        modified: described["modified"].as_i64()?,
    })
}
