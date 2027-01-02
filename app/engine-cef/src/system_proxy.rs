//! Whether the computer itself is set to go through a proxy. Chromium follows those settings; our own
//! downloader connects by itself, so it stands back then (docs/EDGE_CASES.md §13c). CEF has no call that
//! says how an address is reached. Not seen: a proxy that Windows finds by itself in the network (WPAD),
//! where the mark for looking is set on nearly every computer that has none.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Asked again after some seconds: it costs a little, and can change at any time.
pub fn is_set() -> bool {
    static KNOWN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap();
    match *known {
        Some((at, yes)) if at.elapsed() < Duration::from_secs(10) => yes,
        _ => {
            let yes = look();
            *known = Some((Instant::now(), yes));
            yes
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn in_environment(var: impl Fn(&str) -> Option<String>) -> bool {
    ["http_proxy", "https_proxy", "all_proxy"].iter().any(|n| {
        [n.to_string(), n.to_uppercase()]
            .iter()
            .any(|n| var(n).is_some_and(|v| !v.trim().is_empty()))
    })
}

/// KDE: `ProxyType` is 0 for none.
#[cfg(any(target_os = "linux", test))]
fn in_kde(text: &str) -> bool {
    let mut inside = false;
    text.lines().map(str::trim).any(|l| {
        if l.starts_with('[') {
            inside = l == "[Proxy Settings]";
        }
        inside
            && l.strip_prefix("ProxyType")
                .and_then(|v| v.trim_start().strip_prefix('='))
                .is_some_and(|v| v.trim() != "0")
    })
}

#[cfg(target_os = "linux")]
fn look() -> bool {
    if in_environment(|n| std::env::var(n).ok()) {
        return true;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktop.contains("KDE") {
        let folder = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".config")));
        return folder
            .and_then(|f| std::fs::read_to_string(f.join("kioslaverc")).ok())
            .is_some_and(|t| in_kde(&t));
    }
    // The desktops that keep GNOME's settings. Without the program there are none.
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.system.proxy", "mode"])
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).contains("'none'"))
}

#[cfg(windows)]
fn look() -> bool {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: isize,
            sub: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const TEXT: u32 = 2;
    const NUMBER: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
    let (mut on, mut size) = (0u32, 4u32);
    // SAFETY: the names end in zero, and the number has the four bytes that `size` says.
    let fixed = unsafe {
        RegGetValueW(
            CURRENT_USER,
            key.as_ptr(),
            wide("ProxyEnable").as_ptr(),
            NUMBER,
            std::ptr::null_mut(),
            (&raw mut on).cast(),
            &mut size,
        )
    };
    let mut long = 0u32;
    // SAFETY: as above; without room for the text it only says how long that is.
    let script = unsafe {
        RegGetValueW(
            CURRENT_USER,
            key.as_ptr(),
            wide("AutoConfigURL").as_ptr(),
            TEXT,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut long,
        )
    };
    (fixed == 0 && on != 0) || (script == 0 && long > 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_of_the_computer_is_seen() {
        let has = |name: &'static str, v: &'static str| {
            in_environment(move |n| (n == name).then(|| v.to_string()))
        };
        assert!(has("https_proxy", "http://127.0.0.1:3128") && has("ALL_PROXY", "socks5://x:1"));
        assert!(!has("http_proxy", " ") && !has("no_proxy", "localhost"));
        assert!(in_kde("[Proxy Settings]\nNoProxyFor=\nProxyType=1\n"));
        assert!(in_kde(
            "[General]\nProxyType=0\n[Proxy Settings]\nProxyType = 2"
        ));
        assert!(!in_kde("[Proxy Settings]\nProxyType=0\n"));
        assert!(!in_kde("[Other]\nProxyType=3\n") && !in_kde(""));
    }
}
