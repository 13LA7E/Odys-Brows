//! The Varlink protocol, as far as we need it: JSON objects over a socket, each followed by a
//! zero byte (<https://varlink.org>).

use rustix::io::Errno;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, socket_with};
use serde_json::Value;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often a wait looks whether it should go on.
const GLANCE: Duration = Duration::from_millis(20);

/// The folder that systemd makes for the user, which is empty after every start of the computer
/// and closed to others. `None` if there is no such folder.
pub fn own_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let meta = std::fs::metadata(&folder).ok()?;
    let ours = meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o077 == 0;
    (folder.is_absolute() && meta.is_dir() && ours).then_some(folder)
}

/// Without waiting: `UnixStream::connect` would wait for ever for a service that is frozen.
pub fn connect(path: &Path) -> Result<UnixStream, Errno> {
    let how = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
    let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, how, None)?;
    rustix::net::connect(&socket, &SocketAddrUnix::new(path)?)?;
    let socket = UnixStream::from(socket);
    socket.set_nonblocking(false).map_err(|_| Errno::IO)?;
    Ok(socket)
}

pub struct Messages {
    socket: UnixStream,
    /// Read, but not yet handed out.
    rest: Vec<u8>,
    longest: usize,
}

impl Messages {
    pub fn new(socket: UnixStream, longest: usize) -> Self {
        Self {
            socket,
            rest: Vec::new(),
            longest,
        }
    }

    /// Waits for the other side to say something, however long that takes. False if it has closed
    /// the connection.
    pub fn wait(&mut self) -> io::Result<bool> {
        if self.rest.is_empty() {
            self.socket.set_read_timeout(None)?;
            let mut buffer = [0; 1024];
            let read = loop {
                match self.socket.read(&mut buffer) {
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    read => break read?,
                }
            };
            self.rest.extend(&buffer[..read]);
        }
        Ok(!self.rest.is_empty())
    }

    /// The next message, without the zero byte. `None` if the other side has closed the
    /// connection. Until `end`, or as long as `go_on` says so.
    pub fn read(&mut self, end: Instant, go_on: &dyn Fn() -> bool) -> io::Result<Option<Vec<u8>>> {
        let mut searched = 0;
        loop {
            if let Some(end) = self.rest[searched..].iter().position(|byte| *byte == 0) {
                let rest = self.rest.split_off(searched + end + 1);
                let mut message = std::mem::replace(&mut self.rest, rest);
                message.pop();
                return Ok(Some(message));
            }
            searched = self.rest.len();
            if searched > self.longest {
                return Err(io::Error::new(ErrorKind::InvalidData, "message too long"));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            if !go_on() {
                return Err(ErrorKind::ConnectionAborted.into());
            }
            self.socket.set_read_timeout(Some(left.min(GLANCE)))?;
            let mut buffer = [0; 16 << 10];
            match self.socket.read(&mut buffer) {
                Ok(0) if self.rest.is_empty() => return Ok(None),
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.rest.extend(&buffer[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }

    pub fn write(&mut self, message: &Value, patience: Duration) -> io::Result<()> {
        // serde_json writes a zero byte in a text as \u0000.
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        self.socket.set_write_timeout(Some(patience))?;
        self.socket.write_all(&bytes)
    }
}
