//! Widevine (the module that plays protected video, D-015) arrives through Chromium's component
//! updater. In this embedded Chromium the updater only runs when asked: it checked for nothing in
//! 200 s on its own (15 Dec 2026), and a page asking for protected video does not start the
//! download. So the shell asks once, like "Check for update" on `chrome://components` does, when
//! the module is not in the profile yet:
//!
//! 1. open `chrome://components` as a hidden target. Without `hidden` it is a window of Chromium's own:
//!    we made it invisible, but it took the keyboard, and what was typed went into its address bar
//!    and from there to its search engine (Q-69),
//! 2. run `chrome.send('checkUpdate', [<the module's id>])` in it,
//! 3. wait for the files to appear, then close the target.
//!
//! The module registers when the program is next started (checked on Linux). One request goes to
//! Google's component update servers; nothing is sent from the user's pages. Not done in private
//! windows, in self-tests, or with `--no-widevine-download`.

use engine_cef::CefEngine;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The module's id in Chromium's component updater.
const MODULE_ID: &str = "oimompecagnajdejgnnjijobebaeigek";

/// True when the module's library (`libwidevinecdm.so`, `widevinecdm.dll`) is in `dir` or below.
/// The folder itself exists from the first start, empty.
fn has_module(dir: &Path, depth: u32) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        if path.is_dir() {
            return depth > 0 && has_module(&path, depth - 1);
        }
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        name == "libwidevinecdm.so" || name == "widevinecdm.dll"
    })
}

/// True when the module is in the profile (a `WidevineCdm` folder a few folders deep, because
/// Chromium puts it in the user data folder).
pub fn installed(profile: &Path) -> bool {
    fn look(dir: &Path, depth: u32) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for e in entries.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            if e.file_name() == "WidevineCdm" {
                return has_module(&path, 4);
            }
            if depth > 0 && look(&path, depth - 1) {
                return true;
            }
        }
        false
    }
    look(profile, 2)
}

/// One DevTools command, waited for. Called from a helper thread only.
pub(crate) fn ask(session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
    let (tx, rx) = mpsc::channel();
    let done = move |r| {
        let _ = tx.send(r);
    };
    match session {
        Some(s) => CefEngine.devtools_call_in(s, method, params, done),
        None => CefEngine.devtools_call(method, params, done),
    }
    rx.recv_timeout(Duration::from_secs(20))
        .map_err(|_| format!("{method}: no answer"))?
}

fn run(profile: PathBuf) {
    // Let the window settle and the first pages start before this.
    std::thread::sleep(Duration::from_secs(20));
    if installed(&profile) {
        return;
    }
    let target = match ask(
        None,
        "Target.createTarget",
        json!({ "url": "chrome://components", "hidden": true }),
    ) {
        Ok(v) => v["targetId"].as_str().unwrap_or_default().to_string(),
        Err(e) => return eprintln!("Widevine: {e}"),
    };
    let close = |target: &str| {
        let _ = ask(None, "Target.closeTarget", json!({ "targetId": target }));
    };
    let attach = ask(
        None,
        "Target.attachToTarget",
        json!({ "targetId": target, "flatten": true }),
    );
    let session = match attach {
        Ok(v) => v["sessionId"].as_str().unwrap_or_default().to_string(),
        Err(e) => {
            close(&target);
            return eprintln!("Widevine: {e}");
        }
    };
    // The page needs a moment before it can take the command.
    let script = format!("chrome.send('checkUpdate', ['{MODULE_ID}']); 'asked'");
    let mut asked = false;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_secs(3));
        let r = ask(
            Some(&session),
            "Runtime.evaluate",
            json!({ "expression": script, "returnByValue": true }),
        );
        if r.as_ref().is_ok_and(|v| v["result"]["value"] == "asked") {
            asked = true;
            break;
        }
    }
    if !asked {
        eprintln!("Widevine: the components page did not answer");
        return close(&target);
    }
    // A download of some 20 MB; give a slow line ten minutes.
    let end = Instant::now() + Duration::from_secs(600);
    while Instant::now() < end && !installed(&profile) {
        std::thread::sleep(Duration::from_secs(5));
    }
    close(&target);
    if installed(&profile) {
        eprintln!("Widevine: downloaded; it works after the next start");
    }
}

/// Starts the one-time request on its own thread. `skip` is true for private windows, self-tests
/// and `--no-widevine-download`.
pub fn ask_once(profile: PathBuf, skip: bool) {
    if skip || installed(&profile) {
        return;
    }
    std::thread::spawn(move || run(profile));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_folder_is_not_the_module() {
        let dir = std::env::temp_dir().join(format!("wv-test-{}", std::process::id()));
        let cdm = dir.join("Constellations").join("WidevineCdm");
        std::fs::create_dir_all(&cdm).unwrap();
        assert!(!installed(&dir));
        let lib = cdm
            .join("4.10")
            .join("_platform_specific")
            .join("linux_x64");
        std::fs::create_dir_all(&lib).unwrap();
        assert!(!installed(&dir));
        std::fs::write(lib.join("libwidevinecdm.so"), b"x").unwrap();
        assert!(installed(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
