//! A private DevTools channel to Chromium itself, over two anonymous pipes (no network port).
//!
//! It is used for browser-level commands that no CEF call offers: loading and removing extensions
//! while the browser runs (`Extensions.loadUnpacked`, `Extensions.uninstall`). Chromium reads
//! commands from one pipe and writes answers to the other (`--remote-debugging-pipe` with
//! `--remote-debugging-io-pipes=<read>,<write>`, messages end with a NUL byte). Only this
//! process holds the pipe ends, so no other program and no web page can use it.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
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
                on_event(&v); // an event, not an answer
                continue;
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

// ---- extension workers (side panels) --------------------------------------------------------
//
// Every tab of ours is a window of its own, so Chromium's tab groups do not work, and a side panel
// is a tab as far as the extension can tell. Claude's panel needs both to be otherwise (see
// `worker_shim.js`). The extension's background worker is caught as it starts, paused before its
// first script, given that file, and let go. Only when an extension with a side panel is in use.

/// What runs in the extension's worker before its own code.
const WORKER_SHIM: &str = include_str!("worker_shim.js");

/// How long a worker keeps our session after it was told to go on.
const LET_GO: std::time::Duration = std::time::Duration::from_millis(1500);

static WATCHING: AtomicBool = AtomicBool::new(false);

/// A worker caught at its start: its session, and the breakpoint that holds it before its first
/// script.
struct Caught {
    /// Chromium's id of the extension.
    extension: String,
    breakpoint: Option<String>,
    injected: bool,
}

static CAUGHT: Mutex<Option<HashMap<String, Caught>>> = Mutex::new(None);

/// Extensions the user had before this start, and the version that ran last.
static HAD_BEFORE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// Chromium takes every extension we load for a new one, so each start told them they had just been
/// installed (and Claude's opened its sign-in page). `worker_shim.js` puts that right with this.
/// `version`: the one that ran last, `None` for an extension that really is new.
pub fn extension_had_before(id: &str, version: Option<&str>) {
    let mut had = HAD_BEFORE.lock().unwrap();
    let had = had.get_or_insert_with(HashMap::new);
    match version {
        Some(v) => had.insert(id.to_string(), v.to_string()),
        None => had.remove(id),
    };
}

/// Whether workers are caught as they start (see [`watch_workers`]).
pub fn watching() -> bool {
    WATCHING.load(Ordering::Relaxed)
}

/// Starts catching extension workers as they start (once). Other workers are let go at once.
pub fn watch_workers() {
    if WATCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    *CAUGHT.lock().unwrap() = Some(HashMap::new());
    call(
        "Target.setAutoAttach",
        json!({
            "autoAttach": true,
            "waitForDebuggerOnStart": true,
            "flatten": true,
            // Only workers: a page held at its start would be a blank tab. Chromium holds windows
            // that a page opens all the same: see `let_popup_go`.
            "filter": [{ "type": "service_worker" }, { "exclude": true }],
        }),
        |_| {},
    );
}

/// Lets a worker go and drops our session with it (a worker with a debugger attached is never
/// put to sleep).
fn release(session: &str) {
    call_in(Some(session), "Debugger.disable", json!({}), |_| {});
    call(
        "Target.detachFromTarget",
        json!({ "sessionId": session }),
        |_| {},
    );
    if let Some(m) = CAUGHT.lock().unwrap().as_mut() {
        m.remove(session);
    }
}

fn on_event(v: &Value) {
    match v.get("method").and_then(Value::as_str) {
        Some("Target.attachedToTarget") => {
            let params = &v["params"];
            let session = params["sessionId"].as_str().unwrap_or_default().to_string();
            let info = &params["targetInfo"];
            if session.is_empty() || info["type"].as_str() != Some("service_worker") {
                return;
            }
            let extension = info["url"]
                .as_str()
                .and_then(|u| u.strip_prefix("chrome-extension://"))
                .and_then(|u| u.split('/').next());
            if let Some(extension) = extension {
                if let Some(m) = CAUGHT.lock().unwrap().as_mut() {
                    m.insert(
                        session.clone(),
                        Caught {
                            extension: extension.to_string(),
                            breakpoint: None,
                            injected: false,
                        },
                    );
                }
                call_in(Some(&session), "Debugger.enable", json!({}), |_| {});
                let for_session = session.clone();
                call_in(
                    Some(&session),
                    "Debugger.setInstrumentationBreakpoint",
                    json!({ "instrumentation": "beforeScriptExecution" }),
                    move |res| {
                        if let Ok(r) = res
                            && let Some(id) = r["breakpointId"].as_str()
                            && let Some(m) = CAUGHT.lock().unwrap().as_mut()
                            && let Some(c) = m.get_mut(&for_session)
                        {
                            c.breakpoint = Some(id.to_string());
                        }
                    },
                );
                call_in(
                    Some(&session),
                    "Runtime.runIfWaitingForDebugger",
                    json!({}),
                    |_| {},
                );
                // Never leave a worker held: if it never reached a script, let it go.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    let still = CAUGHT
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(|m| m.contains_key(&session));
                    if still {
                        release(&session);
                    }
                });
            } else {
                // A website's own worker: on it goes. Letting go of it in the same moment lost the
                // "go on" now and then, and the site hung on its paused worker (YouTube stayed
                // blank for half a minute and more, Q-41).
                call_in(
                    Some(&session),
                    "Runtime.runIfWaitingForDebugger",
                    json!({}),
                    |_| {},
                );
                std::thread::spawn(move || {
                    std::thread::sleep(LET_GO);
                    call(
                        "Target.detachFromTarget",
                        json!({ "sessionId": session }),
                        |_| {},
                    );
                });
            }
        }
        Some("Debugger.paused") => {
            let Some(session) = v.get("sessionId").and_then(Value::as_str) else {
                return;
            };
            let (first, breakpoint, extension) = {
                let mut guard = CAUGHT.lock().unwrap();
                let Some(c) = guard.as_mut().and_then(|m| m.get_mut(session)) else {
                    return;
                };
                let first = !std::mem::replace(&mut c.injected, true);
                (first, c.breakpoint.clone(), c.extension.clone())
            };
            if first {
                let frame = v["params"]["callFrames"][0]["callFrameId"]
                    .as_str()
                    .unwrap_or_default();
                let had = HAD_BEFORE.lock().unwrap();
                let had = json!(had.as_ref().and_then(|m| m.get(&extension)));
                // A failure in the stand-in must never stop the extension's own code.
                let expression = format!(
                    "try {{ const HAD_BEFORE = {had}; {WORKER_SHIM} }} catch (e) {{ console.error(e) }}"
                );
                call_in(
                    Some(session),
                    "Debugger.evaluateOnCallFrame",
                    json!({ "callFrameId": frame, "expression": expression }),
                    |_| {},
                );
                if let Some(id) = breakpoint {
                    call_in(
                        Some(session),
                        "Debugger.removeBreakpoint",
                        json!({ "breakpointId": id }),
                        |_| {},
                    );
                }
            }
            call_in(Some(session), "Debugger.resume", json!({}), |_| {});
            if first {
                // Not at once: letting go of a worker the moment it is resumed stalls the
                // extension's pages that open while it starts (a side panel stayed blank).
                let session = session.to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(LET_GO);
                    release(&session);
                });
            }
        }
        _ => {}
    }
}
