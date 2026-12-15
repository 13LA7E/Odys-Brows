//! A private DevTools channel to Chromium itself, over two anonymous pipes (no network port).
//!
//! It is used for browser-level commands that no CEF call offers: loading and removing extensions
//! while the browser runs (`Extensions.loadUnpacked`, `Extensions.uninstall`). Chromium reads
//! commands from one pipe and writes answers to the other (`--remote-debugging-pipe` with
//! `--remote-debugging-io-pipes=<read>,<write>`, messages end with a NUL byte). Only this
//! process holds the pipe ends, so no other program and no web page can use it.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

type Callback = Box<dyn FnOnce(Result<Value, String>) + Send>;

static PENDING: Mutex<Option<HashMap<i64, Callback>>> = Mutex::new(None);
static NEXT_ID: AtomicI64 = AtomicI64::new(1);
static WRITE_END: OnceLock<usize> = OnceLock::new();

/// Our two ends of the pipes, and the value for `--remote-debugging-io-pipes`.
struct Pipes {
    answers: usize,
    commands: usize,
    switch: String,
}

#[cfg(windows)]
mod sys {
    use super::Pipes;
    use std::ptr::{null, null_mut};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreatePipe(read: *mut isize, write: *mut isize, attrs: *const u8, size: u32) -> i32;
        fn ReadFile(h: isize, buf: *mut u8, n: u32, got: *mut u32, ov: *mut u8) -> i32;
        fn WriteFile(h: isize, buf: *const u8, n: u32, put: *mut u32, ov: *mut u8) -> i32;
    }

    pub fn pipes() -> Option<Pipes> {
        let (mut cmd_read, mut cmd_write, mut ans_read, mut ans_write) =
            (0isize, 0isize, 0isize, 0isize);
        unsafe {
            if CreatePipe(&mut cmd_read, &mut cmd_write, null(), 1 << 20) == 0
                || CreatePipe(&mut ans_read, &mut ans_write, null(), 1 << 20) == 0
            {
                return None;
            }
        }
        Some(Pipes {
            answers: ans_read as usize,
            commands: cmd_write as usize,
            switch: format!("{cmd_read},{ans_write}"),
        })
    }

    /// Bytes read, 0 when the pipe is finished.
    pub fn read(end: usize, buf: &mut [u8]) -> usize {
        let mut got = 0u32;
        let ok = unsafe {
            ReadFile(
                end as isize,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut got,
                null_mut(),
            )
        };
        if ok == 0 { 0 } else { got as usize }
    }

    pub fn write(end: usize, bytes: &[u8]) -> bool {
        let mut put = 0u32;
        unsafe {
            WriteFile(
                end as isize,
                bytes.as_ptr(),
                bytes.len() as u32,
                &mut put,
                null_mut(),
            ) != 0
        }
    }
}

/// Linux: Chromium reads its commands on file descriptor 3 and answers on 4, so those two numbers
/// of this process are given to it. Everything is close-on-exec: no program we start gets a pipe.
#[cfg(target_os = "linux")]
mod sys {
    use super::Pipes;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::mem::ManuallyDrop;
    use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};

    const F_GETFD: i32 = 1;
    const F_DUPFD_CLOEXEC: i32 = 1030;
    const FD_CLOEXEC: i32 = 1;
    const O_CLOEXEC: i32 = 0o2000000;

    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        fn dup3(old: i32, new: i32, flags: i32) -> i32;
    }

    /// The number is free, or was only handed down to us by whatever started the program (our
    /// own files are all close-on-exec).
    fn takeable(fd: RawFd) -> bool {
        let flags = unsafe { fcntl(fd, F_GETFD) };
        flags < 0 || flags & FD_CLOEXEC == 0
    }

    /// The same pipe end on a number of at least 10, out of the way of 3 and 4.
    fn moved_up(end: impl Into<OwnedFd>) -> Option<OwnedFd> {
        let end: OwnedFd = end.into();
        let fd = unsafe { fcntl(end.as_raw_fd(), F_DUPFD_CLOEXEC, 10) };
        (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// Call before anything else opens a file that stays open.
    pub fn pipes() -> Option<Pipes> {
        if !takeable(3) || !takeable(4) {
            eprintln!("Extensions can't be managed: file descriptors 3 and 4 are in use.");
            return None;
        }
        let (cmd_read, cmd_write) = std::io::pipe().ok()?;
        let (ans_read, ans_write) = std::io::pipe().ok()?;
        let (cmd_read, cmd_write) = (moved_up(cmd_read)?, moved_up(cmd_write)?);
        let (ans_read, ans_write) = (moved_up(ans_read)?, moved_up(ans_write)?);
        // Chromium owns 3 and 4 from here on; the moved copies close when they go out of scope.
        if unsafe { dup3(cmd_read.as_raw_fd(), 3, O_CLOEXEC) } < 0
            || unsafe { dup3(ans_write.as_raw_fd(), 4, O_CLOEXEC) } < 0
        {
            return None;
        }
        Some(Pipes {
            answers: ans_read.into_raw_fd() as usize,
            commands: cmd_write.into_raw_fd() as usize,
            switch: "3,4".into(),
        })
    }

    /// Our ends stay open for as long as the program runs.
    fn file(end: usize) -> ManuallyDrop<File> {
        ManuallyDrop::new(unsafe { File::from_raw_fd(end as RawFd) })
    }

    pub fn read(end: usize, buf: &mut [u8]) -> usize {
        file(end).read(buf).unwrap_or(0)
    }

    pub fn write(end: usize, bytes: &[u8]) -> bool {
        file(end).write_all(bytes).is_ok()
    }
}

/// Make the pipes and start reading answers. Returns the value for `--remote-debugging-io-pipes`.
/// Call once, before CEF starts.
pub fn setup() -> Option<String> {
    let Pipes {
        answers,
        commands,
        switch,
    } = sys::pipes()?;
    let _ = WRITE_END.set(commands);
    *PENDING.lock().unwrap() = Some(HashMap::new());
    std::thread::spawn(move || read_loop(answers));
    Some(switch)
}

fn read_loop(end: usize) {
    let mut acc: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let got = sys::read(end, &mut buf);
        if got == 0 {
            return;
        }
        acc.extend_from_slice(&buf[..got]);
        while let Some(pos) = acc.iter().position(|b| *b == 0) {
            let msg: Vec<u8> = acc.drain(..=pos).collect();
            let Ok(v) = serde_json::from_slice::<Value>(&msg[..msg.len() - 1]) else {
                continue;
            };
            let Some(id) = v.get("id").and_then(Value::as_i64) else {
                continue; // an event, not an answer
            };
            let cb = PENDING.lock().unwrap().as_mut().and_then(|m| m.remove(&id));
            if let Some(cb) = cb {
                match v.get("error") {
                    Some(e) => cb(Err(e
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("failed")
                        .to_string())),
                    None => cb(Ok(v.get("result").cloned().unwrap_or(Value::Null))),
                }
            }
        }
    }
}

/// Send one command; `cb` runs on the reader thread with the result.
pub fn call(method: &str, params: Value, cb: impl FnOnce(Result<Value, String>) + Send + 'static) {
    call_in(None, method, params, cb);
}

/// The same, inside a target's session (`Target.attachToTarget` with `flatten: true` gives its id).
pub fn call_in(
    session: Option<&str>,
    method: &str,
    params: Value,
    cb: impl FnOnce(Result<Value, String>) + Send + 'static,
) {
    let Some(w) = WRITE_END.get().copied() else {
        cb(Err("The browser channel is not available.".into()));
        return;
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Some(m) = PENDING.lock().unwrap().as_mut() {
        m.insert(id, Box::new(cb));
    }
    let mut message = json!({ "id": id, "method": method, "params": params });
    if let Some(s) = session {
        message["sessionId"] = json!(s);
    }
    let mut bytes = message.to_string().into_bytes();
    bytes.push(0);
    if !sys::write(w, &bytes)
        && let Some(cb) = PENDING.lock().unwrap().as_mut().and_then(|m| m.remove(&id))
    {
        cb(Err("Could not talk to the browser.".into()));
    }
}
