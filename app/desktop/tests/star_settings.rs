//! Following the shared look, with services that behave well and badly.
#![cfg(target_os = "linux")]

use desktop::{Look, SharedLook};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

const SOON: Duration = Duration::from_secs(5);

fn socket(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.socket"));
    let _ = std::fs::remove_file(&path);
    path
}

fn follow(path: &Path) -> (SharedLook, Receiver<Option<Look>>) {
    let (send, told) = channel();
    let follow = SharedLook::follow(path.to_path_buf(), move |look| {
        let _ = send.send(look);
    });
    (follow.unwrap(), told)
}

/// The next app that watches.
fn app(listener: &UnixListener) -> UnixStream {
    let mut app = listener.accept().unwrap().0;
    let mut call = Vec::new();
    let mut byte = [1];
    while byte[0] != 0 {
        assert_eq!(app.read(&mut byte).unwrap(), 1);
        call.push(byte[0]);
    }
    call.pop();
    let call: Value = serde_json::from_slice(&call).unwrap();
    assert_eq!(call["method"], "io.github.13LA7E.Firmament.Settings1.Watch");
    assert_eq!(call["more"], true);
    app
}

fn say(app: &mut UnixStream, values: Value) {
    let answer = json!({ "parameters": { "values": values }, "continues": true });
    app.write_all(format!("{answer}\0").as_bytes()).unwrap();
}

fn look(value: Value) -> Option<Look> {
    Some(value.as_object().unwrap().clone())
}

#[test]
fn everything_first_then_what_changes() {
    let path = socket("look");
    let listener = UnixListener::bind(&path).unwrap();
    let (follow, told) = follow(&path);
    let mut app = app(&listener);
    say(
        &mut app,
        json!({ "accent": "mint", "stars": "drifting", "shooting-stars": "on", "reduced-motion": "system" }),
    );
    let mut now = json!({ "accent": "Mint", "stars": "Drifting", "shootingStars": true, "reduceMotion": "Auto" });
    assert_eq!(told.recv_timeout(SOON).unwrap(), look(now.clone()));
    say(&mut app, json!({ "accent": "rose" }));
    now["accent"] = json!("Rose");
    assert_eq!(told.recv_timeout(SOON).unwrap(), look(now.clone()));
    // The same again is no news.
    say(&mut app, json!({ "accent": "rose" }));
    // A newer version may know more: such a value is left to the browser's own setting.
    say(
        &mut app,
        json!({ "accent": "violet", "stars": 7, "font": "Serif" }),
    );
    now.as_object_mut().unwrap().remove("accent");
    now.as_object_mut().unwrap().remove("stars");
    assert_eq!(told.recv_timeout(SOON).unwrap(), look(now));

    // Dropped: the connection ends at once, and nothing is told any more.
    drop(follow);
    app.set_read_timeout(Some(SOON)).unwrap();
    assert_eq!(app.read(&mut [0]).unwrap(), 0);
    assert!(told.recv_timeout(SOON).is_err());
}

#[test]
fn a_restart_is_not_seen_but_a_missing_service_is() {
    let path = socket("restart");
    let listener = UnixListener::bind(&path).unwrap();
    let (_follow, told) = follow(&path);
    let mut first = app(&listener);
    say(&mut first, json!({ "accent": "mint" }));
    assert_eq!(
        told.recv_timeout(SOON).unwrap(),
        look(json!({ "accent": "Mint" }))
    );
    drop(first);
    // Whatever was missed comes with the first answer.
    let mut second = app(&listener);
    say(&mut second, json!({ "accent": "amber" }));
    assert_eq!(
        told.recv_timeout(SOON).unwrap(),
        look(json!({ "accent": "Amber" }))
    );
    // Gone for good.
    let gone = Instant::now();
    drop((second, listener));
    assert_eq!(told.recv_timeout(SOON * 2).unwrap(), None);
    assert!(gone.elapsed() >= Duration::from_secs(2), "too hasty");
    // And back.
    std::fs::remove_file(&path).unwrap();
    let listener = UnixListener::bind(&path).unwrap();
    let mut third = app(&listener);
    say(&mut third, json!({ "accent": "amber" }));
    assert_eq!(
        told.recv_timeout(SOON).unwrap(),
        look(json!({ "accent": "Amber" }))
    );
}

#[test]
fn missing_from_the_start() {
    let path = socket("missing");
    let begun = Instant::now();
    let (follow, told) = follow(&path);
    assert_eq!(told.recv_timeout(SOON).unwrap(), None);
    assert!(begun.elapsed() < Duration::from_secs(1));
    // Told once, not with every try.
    assert!(told.recv_timeout(Duration::from_secs(1)).is_err());
    let end = Instant::now();
    drop(follow);
    assert!(end.elapsed() < Duration::from_millis(100));
}

#[test]
fn nonsense_is_not_a_look() {
    for (name, answer) in [
        ("words", &b"hello\0"[..]),
        ("empty", b"\0"),
        ("list", b"[]\0"),
        ("no-values", b"{\"parameters\":{}}\0"),
        ("text", b"{\"parameters\":{\"values\":\"mint\"}}\0"),
        (
            "error",
            b"{\"error\":\"org.varlink.service.MethodNotFound\",\"parameters\":{\"values\":{\"accent\":\"mint\"}}}\0",
        ),
        ("half", b"{\"parameters\""),
        ("endless", &[b'x'; 200 << 10]),
        ("nothing", b""),
    ] {
        let path = socket(name);
        let listener = UnixListener::bind(&path).unwrap();
        thread::spawn(move || {
            loop {
                let mut app = app(&listener);
                let _ = app.write_all(answer);
            }
        });
        let (_follow, told) = follow(&path);
        assert_eq!(told.recv_timeout(SOON).unwrap(), None, "{name}");
    }
}

#[test]
fn a_silent_service_is_given_up() {
    let path = socket("silent");
    let listener = UnixListener::bind(&path).unwrap();
    let (_follow, told) = follow(&path);
    let _app = app(&listener);
    assert_eq!(told.recv_timeout(SOON).unwrap(), None);
}

#[test]
fn a_service_that_keeps_crashing_is_not_asked_all_the_time() {
    let path = socket("crashing");
    let listener = UnixListener::bind(&path).unwrap();
    let (_follow, told) = follow(&path);
    let begun = Instant::now();
    let (count, counted) = channel();
    thread::spawn(move || {
        loop {
            let mut app = app(&listener);
            say(&mut app, json!({ "accent": "mint" }));
            count.send(()).unwrap();
        }
    });
    assert!(told.recv_timeout(SOON).unwrap().is_some());
    // 50, 100, 200, 400, 800 ms between them.
    let times = counted
        .iter()
        .take_while(|()| begun.elapsed() < Duration::from_secs(2));
    assert!(times.count() <= 7);
}
