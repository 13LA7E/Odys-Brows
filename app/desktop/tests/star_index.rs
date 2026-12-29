//! The client against services that behave well and badly.
#![cfg(target_os = "linux")]

use desktop::{Failure, FileSearch, Found, Kind, StarIndex};
use serde_json::{Value, json};
use std::cell::Cell;
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

fn socket(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.socket"));
    let _ = std::fs::remove_file(&path);
    path
}

fn call(client: &mut UnixStream) -> Option<Value> {
    let mut message = Vec::new();
    let mut byte = [0];
    loop {
        if client.read(&mut byte).ok()? == 0 {
            return None;
        }
        if byte[0] == 0 {
            return serde_json::from_slice(&message).ok();
        }
        message.push(byte[0]);
    }
}

fn status(state: &str) -> Vec<u8> {
    format!("{{\"parameters\":{{\"state\":\"{state}\",\"version\":\"1\"}}}}\0").into_bytes()
}

const NOTHING: &[u8] = b"{\"parameters\":{\"files\":[]}}\0";

fn never() -> bool {
    false
}

/// One connection for each script; one entry of a script answers one call.
fn serve(listener: UnixListener, scripts: Vec<Vec<Vec<u8>>>) -> thread::JoinHandle<Vec<Value>> {
    thread::spawn(move || {
        let mut calls = Vec::new();
        for script in scripts {
            let mut client = listener.accept().unwrap().0;
            for answer in script {
                calls.extend(call(&mut client));
                // The other side may have given up.
                let _ = client.write_all(&answer);
            }
        }
        calls
    })
}

#[test]
fn a_search_and_what_comes_back() {
    let path = socket("search");
    let answer = json!({ "parameters": { "next": 1, "files": [
        { "name": "Übung.pdf", "path": "/home/a/Übung.pdf", "kind": "file", "size": 5, "modified": -7 },
        { "name": "x", "path": "/caf\u{fffd}", "pathBytes": "L2NhZuk=", "kind": "folder", "size": 0, "modified": 0 },
        { "name": "y", "path": "/y", "kind": "something new", "size": 0, "modified": 0, "color": "red" },
    ] } });
    let script = vec![
        status("starting"),
        format!("{answer}\0").into_bytes(),
        status("updating"),
        NOTHING.to_vec(),
        NOTHING.to_vec(),
    ];
    let service = serve(UnixListener::bind(&path).unwrap(), vec![script]);
    let search = StarIndex::at(path);
    let found = search.search("übung \0\"", 3, &never).unwrap();
    assert!(found.more && found.incomplete);
    assert_eq!(found.files[0].path, PathBuf::from("/home/a/Übung.pdf"));
    assert_eq!((found.files[0].size, found.files[0].modified), (5, -7));
    assert_eq!(
        found.files[1].path.as_os_str(),
        OsStr::from_bytes(b"/caf\xe9")
    );
    let kinds: Vec<_> = found.files.iter().map(|file| file.kind).collect();
    assert_eq!(kinds, [Kind::File, Kind::Folder, Kind::Other]);
    // The same connection is used on; its state is asked for until it is complete.
    assert_eq!(search.search("b", 9999, &never), Ok(Found::default()));
    assert_eq!(search.search("c", 1, &never), Ok(Found::default()));
    // Not worth a question.
    assert_eq!(search.search("", 1, &never), Ok(Found::default()));
    assert_eq!(
        search.search(&"a".repeat(1025), 1, &never),
        Ok(Found::default())
    );
    let calls = service.join().unwrap();
    let methods: Vec<_> = calls
        .iter()
        .map(|call| call["method"].as_str().unwrap().rsplit('.').next().unwrap())
        .collect();
    assert_eq!(methods, ["Status", "Search", "Status", "Search", "Search"]);
    assert_eq!(
        calls[1]["parameters"],
        json!({ "text": "übung \0\"", "limit": 3 })
    );
    assert_eq!(calls[3]["parameters"]["limit"], 200);
}

#[test]
fn a_service_that_was_started_anew() {
    let path = socket("anew");
    let one = || vec![status("ready"), NOTHING.to_vec()];
    let service = serve(
        UnixListener::bind(&path).unwrap(),
        vec![one(), one(), one()],
    );
    let search = StarIndex::at(path);
    for _ in 0..3 {
        // Each time it has closed the connection meanwhile.
        assert_eq!(search.search("a", 1, &never), Ok(Found::default()));
        thread::sleep(Duration::from_millis(20));
    }
    service.join().unwrap();
}

#[test]
fn a_service_that_is_missing_or_makes_no_sense() {
    let path = socket("bad");
    let search = StarIndex::at(path.clone());
    assert_eq!(search.search("a", 1, &never), Err(Failure::Missing));
    let error = |name: &str| format!("{{\"error\":\"org.varlink.service.{name}\"}}\0").into_bytes();
    let file = |file: &str| format!("{{\"parameters\":{{\"files\":[{file}]}}}}\0").into_bytes();
    let bad = [
        (b"".to_vec(), Failure::Broken),
        (b"{\"parameters\":{\"files\":[".to_vec(), Failure::Broken),
        (b"nonsense\0".to_vec(), Failure::Broken),
        (b"[]\0".to_vec(), Failure::Broken),
        (b"{}\0".to_vec(), Failure::Broken),
        (b"{\"error\":5}\0".to_vec(), Failure::Broken),
        (
            b"{\"parameters\":{\"files\":7}}\0".to_vec(),
            Failure::Broken,
        ),
        (vec![b'x'; 5 << 20], Failure::Broken),
        (file("7"), Failure::Broken),
        (
            file(r#"{"path":"not/absolute","kind":"file","size":1,"modified":1}"#),
            Failure::Broken,
        ),
        (
            file(r#"{"path":"/a\u0000b","kind":"file","size":1,"modified":1}"#),
            Failure::Broken,
        ),
        (
            file(r#"{"path":"/a","kind":"file","size":-1,"modified":1}"#),
            Failure::Broken,
        ),
        (
            file(r#"{"path":"/a","pathBytes":"%","kind":"file","size":1,"modified":1}"#),
            Failure::Broken,
        ),
        (error("InterfaceNotFound"), Failure::OtherVersion),
        (error("MethodNotFound"), Failure::OtherVersion),
        (error("InvalidParameter"), Failure::OtherVersion),
        (error("PermissionDenied"), Failure::Broken),
    ];
    let scripts = bad
        .iter()
        .map(|(answer, _)| vec![status("ready"), answer.clone()])
        .collect();
    let service = serve(UnixListener::bind(&path).unwrap(), scripts);
    for (answer, failure) in &bad {
        let start = Instant::now();
        let answer = String::from_utf8_lossy(&answer[..answer.len().min(80)]);
        assert_eq!(search.search("a", 1, &never), Err(*failure), "{answer}");
        assert!(start.elapsed() < Duration::from_secs(1), "{answer}");
        assert!(!failure.message().is_empty());
    }
    service.join().unwrap();
    // Nobody listens any more, but the socket is still there, as after a crash.
    assert_eq!(search.search("a", 1, &never), Err(Failure::Missing));
}

#[test]
fn a_service_that_never_answers() {
    let path = socket("slow");
    let listener = UnixListener::bind(&path).unwrap();
    let search = StarIndex::at(path);
    // Someone types on.
    let start = Instant::now();
    let looks = Cell::new(0);
    let give_up = || {
        looks.set(looks.get() + 1);
        start.elapsed() > Duration::from_millis(100)
    };
    assert_eq!(search.search("a", 1, &give_up), Err(Failure::GivenUp));
    assert!(start.elapsed() < Duration::from_millis(400) && looks.get() > 2);
    // Nobody has accepted a connection for so long that the queue is full.
    let queue: Vec<_> = (0..5000)
        .map_while(|_| (search.search("a", 1, &|| true) != Err(Failure::Slow)).then_some(()))
        .collect();
    assert!(queue.len() < 5000);
    while listener.set_nonblocking(true).is_ok() && listener.accept().is_ok() {}
    listener.set_nonblocking(false).unwrap();
    // Someone waits, while it sends a byte now and then.
    let drip = thread::spawn(move || {
        let mut client = listener.accept().unwrap().0;
        while client.write_all(b"x").is_ok() {
            thread::sleep(Duration::from_millis(50));
        }
    });
    let start = Instant::now();
    assert_eq!(search.search("a", 1, &never), Err(Failure::Slow));
    assert!((2900..4000).contains(&start.elapsed().as_millis()));
    drip.join().unwrap();
}

/// Against the real service, if one is given: `STAR_INDEX=/path/to/socket cargo test -p desktop`.
#[test]
fn the_real_service() {
    let Some(path) = std::env::var_os("STAR_INDEX") else {
        eprintln!("NOT TESTED: no service given");
        return;
    };
    let search = StarIndex::at(path.into());
    let found = search.search("a", 20, &never).unwrap();
    assert!(!found.files.is_empty() && !found.incomplete);
    for file in found.files {
        let meta = std::fs::symlink_metadata(&file.path).unwrap();
        assert_eq!(meta.is_dir(), file.kind == Kind::Folder);
        assert!(meta.is_dir() || meta.len() == file.size);
    }
    assert_eq!(
        search.search("no such file, surely", 5, &never),
        Ok(Found::default())
    );
}
