//! "Clear when Constellations closes" (AUDIT-40).
//!
//! Chromium keeps its data in files in the profile folder, and they are locked while it runs. So
//! the clearing happens at a safe point: after the engine has shut down, and again at the next
//! start if the last run didn't end cleanly (a crash, a kill, a power cut). A `running.lock` file
//! marks a run in progress; it is removed only after a clean exit whose clearing fully succeeded.
//!
//! Folder and file names are Chromium's; names that don't exist in a given version are simply
//! skipped (unverified for future versions: the unit test only uses a made-up profile).

use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LOCK: &str = "running.lock";
/// Beside it while the run that holds it is closing.
const CLOSING: &str = "closing.mark";

/// Chromium's own browsing history, favicons and suggestion data (under `Default/`).
const CHROMIUM_HISTORY: &[&str] = &[
    "History",
    "History-journal",
    "Favicons",
    "Favicons-journal",
    "Top Sites",
    "Top Sites-journal",
    "Visited Links",
    "Shortcuts",
    "Shortcuts-journal",
    "Network Action Predictor",
    "Network Action Predictor-journal",
    "DownloadMetadata",
];

/// Cookies, site storage and caches (under `Default/`). Chromium keeps its network files in
/// `Network/` on Windows and straight in `Default/` on Linux, so both places are listed (AUDIT-44).
const SITE_DATA: &[&str] = &[
    "Cookies",
    "Cookies-journal",
    "Reporting and NEL",
    "Reporting and NEL-journal",
    "Device Bound Sessions",
    "Device Bound Sessions-journal",
    "WebStorage",
    "Network/Cookies",
    "Network/Cookies-journal",
    "Network/Reporting and NEL",
    "Network/Reporting and NEL-journal",
    "Network/Trust Tokens",
    "Network/Trust Tokens-journal",
    "Network/Device Bound Sessions",
    "Network/Device Bound Sessions-journal",
    "Local Storage",
    "Session Storage",
    "IndexedDB",
    "Service Worker",
    "File System",
    "Storage",
    "blob_storage",
    "shared_proto_db",
    "Cache",
    "Code Cache",
    "DIPS",
    "DIPS-wal",
    "Trust Tokens",
    "Trust Tokens-journal",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub history: bool,
    pub site_data: bool,
}

impl Flags {
    pub fn from_settings(settings: &Value) -> Self {
        let on = |k: &str| settings.get(k).and_then(Value::as_bool).unwrap_or(false);
        Self {
            history: on("clearHistoryOnExit"),
            site_data: on("clearSiteDataOnExit"),
        }
    }
    fn any(self) -> bool {
        self.history || self.site_data
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub removed: usize,
    pub failed: Vec<String>,
}

fn remove(path: &Path, report: &mut Report) {
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else if path.exists() {
        std::fs::remove_file(path)
    } else {
        return;
    };
    match result {
        Ok(()) => report.removed += 1,
        Err(e) => report.failed.push(format!("{}: {e}", path.display())),
    }
}

/// Folder in the profile with the notes about unfinished downloads (`segdl::set_keep_folder`).
pub const UNFINISHED: &str = "unfinished-downloads";

/// Chromium's web and code caches, where they live outside the profile (Linux, L-11).
const CACHES: &[&str] = &["Cache", "Code Cache"];

/// Removes what the flags ask for from `profile` and its cache folder (the same folder on
/// Windows). Never touches settings, saved logins, open tabs or the shell's other files.
pub fn clear(profile: &Path, cache: &Path, flags: Flags) -> Report {
    let mut report = Report::default();
    if flags.history {
        for suffix in ["", "-wal", "-shm"] {
            remove(&profile.join(format!("history.db{suffix}")), &mut report);
        }
        for name in CHROMIUM_HISTORY {
            remove(&profile.join("Default").join(name), &mut report);
        }
        forget_closed_tabs(profile, &mut report);
        // Saved assistant conversations are browsing history too.
        remove(&profile.join("chats.json"), &mut report);
        // The list of downloads, not the files.
        remove(&profile.join("downloads.json"), &mut report);
        // Parts of unfinished ones nobody would know of any more.
        let _ = segdl::discard_all(&profile.join(UNFINISHED));
        remove(&profile.join("chat-images"), &mut report);
    }
    if flags.site_data {
        for name in SITE_DATA {
            remove(&profile.join("Default").join(name), &mut report);
        }
        for name in CACHES {
            remove(&cache.join("Default").join(name), &mut report);
        }
    }
    report
}

/// Files of Chromium's that name sites and that nothing of ours needs; it makes them anew.
const NAME_SITES: &[&str] = &[
    "Top Sites",
    "Top Sites-journal",
    "Visited Links",
    "Shortcuts",
    "Shortcuts-journal",
    "Network Action Predictor",
    "Network Action Predictor-journal",
    "Sessions",
    "Sessions_Encrypted",
    "DIPS",
    "DIPS-wal",
    "Reporting and NEL",
    "Reporting and NEL-journal",
    "Network Persistent State",
    "Network/Reporting and NEL",
    "Network/Reporting and NEL-journal",
    "Network/Network Persistent State",
    "Site Characteristics Database",
    // Only for a session of Chromium's own; our tabs start with a new one.
    "Session Storage",
];

/// Sites to take out of Chromium's files once it has closed.
static TO_FORGET: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub fn forget_when_closed(site: &str) {
    TO_FORGET.lock().unwrap().insert(site.to_string());
}

pub fn to_forget() -> Vec<String> {
    TO_FORGET.lock().unwrap().iter().cloned().collect()
}

/// The sites with "Forget on close", from Chromium's settings file (for after a crash, before it
/// starts).
pub fn forgotten_in(profile: &Path) -> Vec<String> {
    let settings: Option<Value> = std::fs::read(profile.join("Default/Preferences"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok());
    let rules = settings
        .as_ref()
        .and_then(|s| s.pointer("/profile/content_settings/exceptions/cookies"));
    let mut sites: Vec<String> = rules
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, rule)| rule["setting"] == 4) // only until the browser closes
        .filter_map(|(place, _)| {
            let place = place.split(',').next()?.split("://").last()?;
            let place = place.trim_start_matches("[*.]");
            let host = match place.rsplit_once(':') {
                Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
                _ => place,
            };
            (!host.is_empty()).then(|| host.to_string())
        })
        .collect();
    sites.sort();
    sites.dedup();
    sites
}

/// Takes `sites` out of what Chromium writes down by itself. Only while it is not running.
pub fn forget_sites(profile: &Path, cache: &Path, sites: &[String]) {
    if sites.is_empty() {
        return;
    }
    let mut report = Report::default();
    let folder = profile.join("Default");
    if let Err(e) = history::forget_in_chromium(&folder, sites) {
        // Better no such file than one that names the site: we have our own history.
        eprintln!("Chromium's history: {e}");
        for name in ["History", "History-journal", "Favicons", "Favicons-journal"] {
            remove(&folder.join(name), &mut report);
        }
    }
    for name in NAME_SITES {
        remove(&folder.join(name), &mut report);
    }
    // What Chromium notes about how it is used, with addresses.
    remove(&profile.join("segmentation_platform"), &mut report);
    for name in CACHES {
        forget_cached(&cache.join("Default").join(name), sites, &mut report);
    }
    if !report.failed.is_empty() {
        eprintln!("Couldn't forget everything: {:?}", report.failed);
    }
}

/// Chromium keeps a list of downloads of its own, also of those that went into the private folder
/// and of those you took off our list. Nothing reads it. Only while it is not running.
pub fn forget_chromiums_downloads(profile: &Path) {
    let folder = profile.join("Default");
    let mut report = Report::default();
    if let Err(e) = history::forget_downloads_in_chromium(&folder) {
        // Then the whole list goes: our own history is in another file.
        eprintln!("Chromium's downloads: {e}");
        for name in ["History", "History-journal"] {
            remove(&folder.join(name), &mut report);
        }
    }
    remove(&folder.join("DownloadMetadata"), &mut report);
    if !report.failed.is_empty() {
        eprintln!("Couldn't forget everything: {:?}", report.failed);
    }
}

/// On Linux every cached file starts with the addresses it belongs to. On Windows they share big
/// files, so there the whole cache goes.
fn forget_cached(folder: &Path, sites: &[String], report: &mut Report) {
    if cfg!(windows) {
        remove(folder, report);
        return;
    }
    let Ok(list) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in list.flatten() {
        let path = entry.path();
        if path.is_dir() {
            forget_cached(&path, sites, report);
            continue;
        }
        let mut start = [0u8; 2048];
        let length = std::fs::File::open(&path)
            .and_then(|mut f| f.read(&mut start))
            .unwrap_or(0);
        if names_site(&start[..length], sites) {
            remove(&path, report);
        }
    }
}

/// Whether an address of one of `sites` is in `data`.
fn names_site(data: &[u8], sites: &[String]) -> bool {
    let text = String::from_utf8_lossy(data);
    text.split("://").skip(1).any(|rest| {
        let host: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
            .collect();
        sites.iter().any(|s| history::belongs_to(&host, s))
    })
}

/// The "reopen closed tab" list is history too: drop it from `session.json` (open tabs stay).
fn forget_closed_tabs(profile: &Path, report: &mut Report) {
    let path = profile.join("session.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(mut v) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    if let Some(o) = v.as_object_mut()
        && o.get("closed")
            .is_some_and(|c| c.as_array().is_some_and(|a| !a.is_empty()))
    {
        o.insert("closed".into(), Value::Array(Vec::new()));
        let tmp = profile.join("session.json.tmp");
        let written = serde_json::to_string_pretty(&v)
            .map_err(|e| e.to_string())
            .and_then(|t| std::fs::write(&tmp, t).map_err(|e| e.to_string()))
            .and_then(|()| std::fs::rename(&tmp, &path).map_err(|e| e.to_string()));
        match written {
            Ok(()) => report.removed += 1,
            Err(e) => report.failed.push(format!("session.json: {e}")),
        }
    }
}

/// The lock file, held by the system for as long as this run lasts.
static HELD: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// Call once at start. Returns true when the previous run did not end cleanly: its file is still
/// there, and nobody holds it. Then takes it for this run. A copy that is open right now holds it:
/// this one will only hand over to that, and must leave its data alone. One that is closing takes no
/// address any more but still tidies the same files: this one waits for it.
pub fn mark_running(profile: &Path) -> bool {
    take_lock(profile, Duration::from_secs(15))
}

fn take_lock(profile: &Path, patience: Duration) -> bool {
    let path = profile.join(LOCK);
    let mut held = HELD.lock().unwrap();
    *held = None;
    let _ = std::fs::create_dir_all(profile);
    let end = Instant::now() + patience;
    let mut waited = false;
    loop {
        let mut open = std::fs::File::options();
        open.write(true);
        let (file, there) = match open.clone().create_new(true).open(&path) {
            Ok(file) => (file, false),
            Err(_) => match open.open(&path) {
                Ok(file) => (file, true),
                // Taken away in between.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && Instant::now() < end => {
                    continue;
                }
                Err(_) => return false,
            },
        };
        if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
            if !profile.join(CLOSING).exists() || Instant::now() > end {
                return false;
            }
            waited = true;
            drop(file);
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if waited && there {
            // The other one lets go and then takes its file away: a lock on a file without a name is none.
            waited = false;
            drop(file);
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let _ = std::fs::remove_file(profile.join(CLOSING));
        *held = Some(out_of_the_way(file));
        return there;
    }
}

/// From now on this copy only tidies up (see `mark_running`).
pub fn mark_closing(profile: &Path) {
    if HELD.lock().unwrap().is_some() {
        let _ = std::fs::write(profile.join(CLOSING), "");
    }
}

/// Whether the profile is this copy's to tidy up. One that started without the lock asks for it again.
pub fn holds(profile: &Path) -> bool {
    let has = || HELD.lock().unwrap().is_some();
    has() || {
        take_lock(profile, Duration::ZERO);
        has()
    }
}

/// Chromium's channel to us needs the file numbers 3 and 4 (`dtpipe.rs`): without it no extension
/// runs and no page gets a location.
#[cfg(unix)]
fn out_of_the_way(file: std::fs::File) -> std::fs::File {
    use std::os::fd::{AsRawFd, FromRawFd};
    // SAFETY: copies a descriptor that is open; the copy has no other owner and holds the lock too.
    let copy = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 10) };
    if copy < 0 {
        return file;
    }
    unsafe { std::fs::File::from_raw_fd(copy) }
}

#[cfg(windows)]
fn out_of_the_way(file: std::fs::File) -> std::fs::File {
    file
}

/// After a clean exit (the engine has shut down): clear per the settings and, if that fully
/// worked, remove the lock. If something couldn't be removed the lock stays, so the next start
/// tries again.
pub fn on_clean_exit(profile: &Path, cache: &Path, flags: Flags) -> Report {
    let report = if flags.any() {
        clear(profile, cache, flags)
    } else {
        Report::default()
    };
    // Let go first: Windows removes no file that is open.
    *HELD.lock().unwrap() = None;
    if report.failed.is_empty() {
        let _ = std::fs::remove_file(profile.join(LOCK));
    }
    // Last: a start that waits goes by it.
    let _ = std::fs::remove_file(profile.join(CLOSING));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_profile() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "privacy-test-{}-{}",
            std::process::id(),
            rand_suffix()
        ));
        let d = dir.join("Default");
        std::fs::create_dir_all(d.join("Network")).unwrap();
        std::fs::create_dir_all(d.join("Local Storage").join("leveldb")).unwrap();
        std::fs::create_dir_all(d.join("IndexedDB")).unwrap();
        std::fs::create_dir_all(d.join("Cache")).unwrap();
        for f in [
            "History",
            "History-journal",
            "Favicons",
            "Network/Cookies",
            "Local Storage/leveldb/000003.log",
        ] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        for f in [
            "history.db",
            "history.db-wal",
            "settings.json",
            "vault.json",
        ] {
            std::fs::write(dir.join(f), b"{}").unwrap();
        }
        std::fs::write(
            dir.join("session.json"),
            r#"{"tabs":[{"url":"https://open.example","title":"Open","opener_index":null}],"active_tab_index":0,"rail_width":56,"active_space":0,"closed":[{"url":"https://closed.example","title":"C","host":"closed.example","closed_at":1}]}"#,
        )
        .unwrap();
        dir
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    #[test]
    fn a_forgotten_site_leaves_chromiums_files() {
        let p = fake_profile();
        std::fs::remove_file(p.join("Default/History")).unwrap();
        std::fs::remove_file(p.join("Default/Favicons")).unwrap();
        std::fs::write(
            p.join("Default/Preferences"),
            r#"{"profile":{"content_settings":{"exceptions":{"cookies":{
                "https://[*.]shop.org,*":{"setting":4},"http://[*.]shop.org:81,*":{"setting":4},
                "https://[*.]kept.org,*":{"setting":1}}}}}}"#,
        )
        .unwrap();
        assert_eq!(forgotten_in(&p), ["shop.org"]);
        let cache = p.join("Default/Cache/Cache_Data");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(
            cache.join("1"),
            "\u{1}1/0/_dk_https://shop.org https://cdn.net/a.js",
        )
        .unwrap();
        std::fs::write(
            cache.join("2"),
            "1/0/_dk_https://kept.org https://myshop.org/a.js",
        )
        .unwrap();
        std::fs::write(p.join("Default/Top Sites"), "x").unwrap();
        forget_sites(&p, &p, &forgotten_in(&p));
        assert!(!p.join("Default/Top Sites").exists());
        assert!(!cache.join("1").exists());
        assert_eq!(cache.join("2").exists(), !cfg!(windows));
        assert!(
            p.join("Default/Network/Cookies").exists(),
            "Chromium's own rule does those"
        );
        std::fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn nothing_is_cleared_when_the_switches_are_off() {
        let p = fake_profile();
        let r = on_clean_exit(&p, &p, Flags::default());
        assert_eq!(r, Report::default());
        assert!(p.join("history.db").exists() && p.join("Default/Network/Cookies").exists());
        assert!(!p.join(LOCK).exists(), "a clean exit removes the lock");
    }

    #[test]
    fn history_switch_clears_history_but_not_site_data_or_other_files() {
        let p = fake_profile();
        let r = clear(
            &p,
            &p,
            Flags {
                history: true,
                site_data: false,
            },
        );
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(!p.join("history.db").exists() && !p.join("history.db-wal").exists());
        assert!(!p.join("Default/History").exists() && !p.join("Default/Favicons").exists());
        assert!(
            p.join("Default/Network/Cookies").exists(),
            "site data stays"
        );
        assert!(p.join("settings.json").exists() && p.join("vault.json").exists());
        let s: Value =
            serde_json::from_str(&std::fs::read_to_string(p.join("session.json")).unwrap())
                .unwrap();
        assert_eq!(
            s["closed"].as_array().unwrap().len(),
            0,
            "closed tabs are history"
        );
        assert_eq!(s["tabs"].as_array().unwrap().len(), 1, "open tabs stay");
    }

    #[test]
    fn site_data_is_found_where_each_os_keeps_it() {
        let d = std::env::temp_dir().join(format!("privacy-layout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let files = [
            "Default/Cookies",
            "Default/Cookies-journal",
            "Default/Reporting and NEL",
            "Default/Network/Cookies",
            "Default/Preferences",
        ];
        for f in files {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let r = clear(
            &d,
            &d,
            Flags {
                history: false,
                site_data: true,
            },
        );
        assert!(r.failed.is_empty());
        for f in &files[..4] {
            assert!(!d.join(f).exists(), "{f} should be gone");
        }
        assert!(d.join("Default/Preferences").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn site_data_switch_clears_cookies_storage_and_caches_only() {
        let p = fake_profile();
        let r = clear(
            &p,
            &p,
            Flags {
                history: false,
                site_data: true,
            },
        );
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        for gone in [
            "Default/Network/Cookies",
            "Default/Local Storage",
            "Default/IndexedDB",
            "Default/Cache",
        ] {
            assert!(!p.join(gone).exists(), "{gone} removed");
        }
        assert!(p.join("history.db").exists() && p.join("Default/History").exists());
    }

    #[test]
    fn a_crash_is_noticed_and_the_lock_stays_until_clearing_works() {
        let p = fake_profile();
        assert!(!mark_running(&p), "first start: no crash");
        assert!(
            mark_running(&p),
            "the lock was still there: the last run did not exit cleanly"
        );
        // clean exit with clearing on
        let r = on_clean_exit(
            &p,
            &p,
            Flags {
                history: true,
                site_data: true,
            },
        );
        assert!(r.failed.is_empty());
        assert!(!p.join(LOCK).exists());
        assert!(
            !mark_running(&p),
            "after a clean exit the next start sees no crash"
        );
        // A copy that is open holds the file: a second start must not take that for a crash, or it
        // would clear the data of the first.
        *HELD.lock().unwrap() = None;
        let other = std::fs::File::open(p.join(LOCK)).unwrap();
        other.lock().unwrap();
        assert!(!mark_running(&p), "the other copy is open");
        drop(other);
        assert!(mark_running(&p), "now nobody holds it");
        // One that is closing: this start waits until that has tidied up, and then has a lock of its own.
        *HELD.lock().unwrap() = None;
        let other = std::fs::File::open(p.join(LOCK)).unwrap();
        other.lock().unwrap();
        std::fs::write(p.join(CLOSING), "").unwrap();
        let (lock, closing) = (p.join(LOCK), p.join(CLOSING));
        let closes = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(other);
            let _ = std::fs::remove_file(lock);
            let _ = std::fs::remove_file(closing);
        });
        let from = Instant::now();
        assert!(!mark_running(&p), "it ended cleanly");
        assert!(from.elapsed() > Duration::from_millis(400));
        closes.join().unwrap();
        assert!(holds(&p) && p.join(LOCK).exists());
        on_clean_exit(&p, &p, Flags::default());
    }

    #[test]
    fn a_cache_folder_outside_the_profile_is_cleared_with_the_site_data() {
        let p = fake_profile();
        let cache = fake_profile(); // any second folder with Default/Cache in it
        std::fs::create_dir_all(cache.join("Default/Code Cache")).unwrap();
        let flags = Flags {
            history: false,
            site_data: true,
        };
        let r = clear(&p, &cache, flags);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(!cache.join("Default/Cache").exists());
        assert!(!cache.join("Default/Code Cache").exists());
        assert!(
            cache.join("Default/Network/Cookies").exists(),
            "only the caches are removed there"
        );
    }

    #[test]
    fn a_missing_profile_is_fine() {
        let p = std::env::temp_dir().join("privacy-test-does-not-exist-xyz");
        assert_eq!(
            clear(
                &p,
                &p,
                Flags {
                    history: true,
                    site_data: true
                }
            ),
            Report::default()
        );
    }

    #[test]
    fn a_list_of_chromiums_that_cannot_be_read_goes_as_a_whole() {
        let dir = std::env::temp_dir().join(format!("privacy-list-{}", std::process::id()));
        let folder = dir.join("Default");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("History"), "not a database, but a name.pdf").unwrap();
        forget_chromiums_downloads(&dir);
        assert!(!folder.join("History").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
