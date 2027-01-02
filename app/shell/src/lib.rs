//! The browser: starts the engine, hosts our UI and connects the two. A library, because on
//! Windows Chromium's sandbox only works in a program CEF brings (`bootstrap.exe`), which loads
//! ours (Q-16, see `RunWinMain`). `main.rs` is the ordinary program.

// The settings round-trip test builds one big json! value.
#![recursion_limit = "512"]

mod agent_js;
mod attachments;
mod auth;
mod backup;
mod bookmarks;
mod brand;
mod bridge;
mod chats;
#[cfg(target_os = "linux")]
mod desktop_door;
mod devices;
mod dirs;
mod downloads;
mod edges;
mod extensions;
mod extensions_keep;
mod extensions_update;
mod file_results;
mod files;
mod films;
#[cfg(target_os = "linux")]
mod gpu;
mod live;
#[cfg(target_os = "linux")]
mod location;
mod logins;
mod made_files;
mod notes;
mod office;
mod password_check;
mod pdf_flow;
mod performance;
mod picture;
mod playing;
mod privacy;
mod private_folder;
mod rail;
mod rates;
mod scan;
mod selftest;
mod servers;
mod settings;
mod shortcuts;
mod side_panel;
#[cfg(target_os = "linux")]
mod system_look;
mod translate;
mod translate_language;
mod translate_models;
mod updater;
mod vault_worker;
mod wallpaper;
mod webp;
mod webstore;
mod widevine;

use bridge::{FromUi, ToUi};
use engine_api::{Engine, Rect, ViewId};
use engine_cef::{CefEngine, Hole, Overlays};
use history::HistoryStore;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Collapsed rail width (DESIGN.md §6). The page area starts here.
const RAIL_WIDTH: i32 = 56;

/// Where the profile lives: `%LOCALAPPDATA%\<name>` on Windows, `$XDG_DATA_HOME/<name>` or
/// `~/.local/share/<name>` on Linux, the temp folder as a last resort.
static EDGE_WATCH: AtomicBool = AtomicBool::new(false);
static EDGE_LOOP: AtomicBool = AtomicBool::new(false);

/// Looks at the pointer while the notch and Helm hide over a page, and tells the UI when it reaches
/// an edge ([`edges::Edges`]).
///
/// While the pointer rests, or our window is minimised, it only looks twice a second; the next
/// movement wakes it at once where the system can tell us (Linux). Looking 20 times a second for
/// nothing kept the processor from sleeping.
fn edge_poll(last: &'static str, tick: u32, looked: Instant) {
    // Whatever else was going to call this is out of date now.
    let turn = EDGE_TURN.with(|t| {
        t.set(t.get().wrapping_add(1));
        t.get()
    });
    if !EDGE_WATCH.load(Ordering::Relaxed) {
        EDGE_LOOP.store(false, Ordering::Relaxed);
        if !last.is_empty() {
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::EdgeHover {
                zone: String::new(),
            }));
        }
        return;
    }
    let pointer = CefEngine.cursor_in_main();
    // The time that really went by: a busy computer looks later than it meant to.
    let now = Instant::now();
    let elapsed = now.duration_since(looked).as_millis() as i64;
    let (zone, next_ms) = EDGES.with(|e| e.borrow_mut().look(pointer, elapsed));
    // "page" is repeated now and then: it corrects a hover the UI may have just recorded.
    let resting = EDGES.with(|e| e.borrow().resting());
    if zone != last || (zone == "page" && (resting || tick.is_multiple_of(10))) {
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::EdgeHover { zone: zone.into() }));
    }
    EDGE_LAST.set((zone, tick.wrapping_add(1), now));
    let rest = CefEngine.is_minimised()
        || (resting
            && CefEngine.when_pointer_moves(move || {
                if EDGE_TURN.get() == turn {
                    EDGES.with(|e| e.borrow_mut().moves_again());
                    edge_again();
                }
            }));
    CefEngine.after(if rest { EDGE_REST_MS } else { next_ms }, move || {
        if EDGE_TURN.get() == turn {
            edge_again();
        }
    });
}

/// The next look, now.
fn edge_again() {
    let (last, tick, looked) = EDGE_LAST.get();
    edge_poll(last, tick, looked);
}

const EDGE_REST_MS: i64 = 500;

thread_local! {
    static EDGE_TURN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The zone, the count and the time of the last look.
    static EDGE_LAST: std::cell::Cell<(&'static str, u32, Instant)> =
        std::cell::Cell::new(("", 0, Instant::now()));
}

thread_local! {
    static EDGES: RefCell<edges::Edges> = RefCell::default();
}

thread_local! {
    /// The shell, reachable from tasks posted to the UI thread (the assistant's page control).
    static SHELL_REF: RefCell<Option<Rc<RefCell<Shell>>>> = const { RefCell::new(None) };
}

/// Set once the app is closing: the engine is gone, so nothing may be posted to it any more.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// Says something on a download's row.
fn download_note(id: u32, text: String) {
    note_on_download(id, text, false, false);
}

/// With `quiet` the list of downloads does not open for it.
fn note_on_download(id: u32, text: String, closed: bool, quiet: bool) {
    CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadNote {
        id: id.to_string(),
        text,
        closed,
        install: false,
        quiet,
    }));
}

/// Settings > Downloads, and the number of connections.
fn apply_downloads(settings: &serde_json::Value) {
    let number = |key: &str| settings[key].as_u64().unwrap_or(0);
    segdl::set_connections(number("connections") as usize);
    segdl::set_speed_limit(number("downloadLimit") * 1024);
    segdl::set_at_once(number("downloadsAtOnce") as usize);
    let folder = settings["downloadFolder"].as_str().unwrap_or("");
    let folder = Some(PathBuf::from(folder)).filter(|f| f.is_absolute());
    segdl::set_folder(folder, settings["sortDownloads"] == true);
    engine_cef::ASK_WHERE.store(settings["askWhereToSave"] == true, Ordering::Relaxed);
    let now = segdl::default_download_dir();
    CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadsGoTo {
        folder: now.to_string_lossy().into_owned(),
    }));
}

/// A download is complete: warn when it can run programs or came from an address on a danger list,
/// and have the scanners of this computer look at it.
fn check_download(id: u32, path: PathBuf, from_danger: bool) {
    std::thread::spawn(move || {
        if !scan::wait_for(&path) {
            return;
        }
        let runs_code = files::runs_code(&path);
        let first = if from_danger {
            Some((
                "The address this came from is on a list of harmful software. Don't open this file."
                    .to_string(),
                true,
            ))
        } else {
            // Said at once: a scan can take a while.
            scan::summary(&[], runs_code)
        };
        let show = |(text, harmful): (String, bool), quiet: bool| {
            CefEngine.post_ui(move || {
                if harmful {
                    on_shell(move |s| s.mark_infected(id));
                }
                note_on_download(id, text, harmful, quiet);
            });
        };
        if let Some(first) = first {
            show(first, false);
        }
        let results = scan::scan(&path);
        match scan::summary(&results, runs_code) {
            // A scan that finds nothing does not take the warning about the address back.
            Some((_, false)) if from_danger => {}
            // Nothing found is no reason to open the list again: it comes seconds later, when you
            // may have closed it.
            Some(found) if !results.is_empty() => {
                show(found, results.iter().all(|(_, s)| *s == scan::Scan::Clean));
            }
            _ => {}
        }
    });
}

/// A download is complete: a WebP picture is turned into a JPG first, everything else is checked.
fn turn_or_check(id: u32, url: String, path: PathBuf, danger: bool) {
    std::thread::spawn(move || {
        if !scan::wait_for(&path) || !webp::wanted(&url, &path) {
            return check_download(id, path, danger);
        }
        on_shell(move |s| s.turn_picture(id, path, danger));
        // Should the UI never answer, the picture stays and is checked like the others.
        std::thread::sleep(std::time::Duration::from_secs(40));
        on_shell(move |s| s.picture_kept(id));
    });
}

/// From a worker thread: sends a message to our UI.
fn to_ui(msg: ToUi) {
    if !CLOSING.load(Ordering::Relaxed) {
        CefEngine.post_ui(move || CefEngine.send_to_ui(&bridge::to_json(&msg)));
    }
}

/// From a worker thread: runs `f` on the UI thread with the shell.
fn on_shell(f: impl FnOnce(&mut Shell) + Send + 'static) {
    if CLOSING.load(Ordering::Relaxed) {
        return;
    }
    CefEngine.post_ui(move || {
        SHELL_REF.with(|r| {
            if let Some(sh) = r.borrow().as_ref()
                && let Ok(mut s) = sh.try_borrow_mut()
            {
                f(&mut s);
            }
        });
    });
}

/// Lets a password or key that is still being stored get there before the process ends.
fn finish_vault_work() {
    CLOSING.store(true, Ordering::Relaxed);
    let vault = SHELL_REF.with(|r| r.borrow().as_ref().map(|s| s.borrow().vault.clone()));
    if let Some(vault) = vault
        && !vault.finish(std::time::Duration::from_secs(3))
    {
        eprintln!("Gave up waiting for the secure store.");
    }
}

fn vault_loaded(v: &vault::VaultStore) -> ToUi {
    ToUi::VaultLoaded {
        entries: v.list(),
        notice: v.load_notice.clone(),
        never: v.never.clone(),
    }
}

/// Browsing data, saved logins and open tabs (`dirs` has the settings and cache folders).
/// Removes the folder of a private window. Right after the browser process has finished, Windows
/// still holds some files in it (its own `chrome_debug.log` and others, "being used by another
/// process", seen in CI by `private_disk.py`). So: one try now, and if that fails a small separate
/// program run (this one, `--cleanup-private=<folder>`) keeps trying after this process is gone.
fn remove_private_folder(dir: &Path) {
    if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
        return;
    }
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap_or_default());
    cmd.arg(format!("--cleanup-private={}", dir.display()))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NO_WINDOW: no console, not tied to this one.
        cmd.creation_flags(0x0000_0008 | 0x0800_0000);
    }
    if cmd.spawn().is_err() {
        eprintln!("Couldn't remove {}", dir.display());
    }
}

/// `--cleanup-private=<folder>`: the helper run described above. It only ever removes the folder
/// a private window of this program uses, whatever it is told, and gives up after a minute.
fn cleanup_private_main(argument: &str) -> ! {
    let wanted = dirs::private_session();
    if Path::new(argument) == wanted.as_path() {
        for _ in 0..240 {
            if std::fs::remove_dir_all(&wanted).is_ok() || !wanted.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    std::process::exit(0)
}

/// For a browser that is only tried out beside the usual one: says so in the window and its title.
/// Its private windows inherit the variable, and so the label.
fn labelled_as_test() -> bool {
    std::env::var_os("CONSTELLATIONS_TEST_LABEL").is_some_and(|value| value == "1")
}

fn profile_dir() -> PathBuf {
    dirs::data()
}

fn ui_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let source_ui = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("ui");
    engine_api::find_ui_dir(&exe_dir, &source_ui)
}

/// The page area: right of the rail, full height (DESIGN.md §4).
fn page_bounds(engine: &CefEngine, rail_width: i32) -> Rect {
    let (w, h) = engine.client_size();
    Rect {
        x: rail_width,
        y: 0,
        width: (w - rail_width).max(1),
        height: h.max(1),
    }
}

/// Places 0 to 6 are where the shortcuts stand at first (`ui/freestars.js` has the same list).
const SHORTCUTS: u16 = 7;
/// More places than anyone pins; the sky beside the trail scrolls long before.
const MOST_PLACES: u16 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub view: ViewId,
    pub opener: Option<ViewId>,
    pub space: usize,
    pub pinned: bool,
    /// The shortcut of the trail it belongs to ("Mail", ...), or empty.
    pub app: String,
    /// Where its star stands while it is pinned (G6).
    pub place: Option<u16>,
    pub sleeping: bool,
    pub has_audio: bool,
    /// The documents in it that use the camera or the microphone right now.
    pub captures: HashSet<String>,
    /// The address of the picture of what plays there.
    cover: String,
    pub has_form_input: bool,
    pub last_active: i64,
    /// Restored from the last session but not loaded yet; loads when first shown (lazy restore).
    pub restore_pending: bool,
    /// Opened by a page as its own window, and still joined to it.
    pub from_page: bool,
    /// A sign-in style pop-up: the page that opened it waits for its answer, so it stays awake.
    pub popup: bool,
}

impl Tab {
    /// A star of its own beside the trail: pinned, or opened from a shortcut (G5).
    pub fn free(&self) -> bool {
        self.pinned || !self.app.is_empty()
    }

    pub fn new(view: ViewId, opener: Option<ViewId>) -> Self {
        Self::with_details(view, opener, 0, false)
    }

    pub fn with_details(view: ViewId, opener: Option<ViewId>, space: usize, pinned: bool) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Self {
            view,
            opener,
            space,
            pinned,
            app: String::new(),
            place: None,
            sleeping: false,
            has_audio: false,
            captures: HashSet::new(),
            cover: String::new(),
            has_form_input: false,
            last_active: now,
            restore_pending: false,
            from_page: false,
            popup: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ClosedTabRecord {
    pub id: u64,
    pub view: ViewId,
    pub url: String,
    pub title: String,
    pub host: String,
    pub closed_at: i64,
    pub opener: Option<ViewId>,
}

const AI_KEY_NAME: &str = "ai-api-key";

fn load_ai_config(dir: &Path) -> ai::AiConfig {
    let path = dir.join("ai.json");
    let mut config: ai::AiConfig = std::fs::read_to_string(path)
        .ok()
        .and_then(|data| serde_json::from_str(&data).ok())
        .unwrap_or_default();
    // The key lives in the OS secure store, never in ai.json (D-014). It is read when needed,
    // off the UI thread.
    config.api_key = None;
    // A key from before it was noted whose it is belongs to the server it has been used with.
    if config.key_for.is_none() && uses_key(&config) && config.key_stored != Some(false) {
        config.key_for = Some(ai::key_home(&config));
    }
    config
}

/// Cloud providers and Odysseus are the ones that send a key.
fn uses_key(config: &ai::AiConfig) -> bool {
    matches!(
        config.provider,
        ai::ProviderKind::Cloud | ai::ProviderKind::Odysseus
    )
}

/// For request threads: puts the stored key into the config. The secure store can be slow or
/// waiting for its password there without freezing the window.
fn with_key(mut config: ai::AiConfig) -> Result<ai::AiConfig, String> {
    if uses_key(&config)
        && !ai::key_fits(&config)
        && config.key_for.as_deref() != Some("")
        && config.key_stored != Some(false)
    {
        return Err(format!(
            "The saved key belongs to {}. Enter the one for {} under Settings > Odysseus.",
            config.key_for.as_deref().unwrap_or_default(),
            ai::key_home(&config)
        ));
    }
    if uses_key(&config) && config.api_key.is_none() && config.key_stored != Some(false) {
        config.api_key = vault::secrets::get(AI_KEY_NAME)?;
    }
    if uses_key(&config) && config.key_for.as_deref() == Some("") && config.api_key.take().is_some()
    {
        return Err(format!(
            "There is a saved key, but not for which server. Enter the one for {} under Settings > Odysseus.",
            ai::key_home(&config)
        ));
    }
    Ok(config)
}

/// A picture or a film instead of an answer. Nothing of it is kept from a private window.
async fn make_it(
    client: &ai::AiClient,
    config: &ai::AiConfig,
    make: &str,
    words: &str,
    save: bool,
    cancel: &AtomicBool,
    sink: &(dyn Fn(ai::AiEvent) + Send + Sync),
) {
    let model = config.model.trim();
    sink(ai::AiEvent::Used(model.into()));
    if make == "picture" {
        sink(ai::AiEvent::Step("Making the picture".into()));
        let work = client.make_picture(config, words);
        let stopped = async {
            while !cancel.load(Ordering::Relaxed) {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        };
        tokio::select! {
            r = work => sink(r.map_or_else(ai::AiEvent::Error, ai::AiEvent::Picture)),
            _ = stopped => {}
        }
        return;
    }
    if !save {
        sink(ai::AiEvent::Error(
            "A film is saved as a file, which a private window doesn't do.".into(),
        ));
        return;
    }
    let step = |s: &str| sink(ai::AiEvent::Step(s.into()));
    sink(match client.make_film(config, words, cancel, step).await {
        Ok(film) => {
            let path = segdl::unique_path(&segdl::default_download_dir(), "Film.mp4");
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            match std::fs::write(&path, film) {
                Ok(()) => ai::AiEvent::Delta(format!("The film is in your downloads: **{name}**")),
                Err(e) => ai::AiEvent::Error(format!("The film could not be saved: {e}")),
            }
        }
        Err(e) => ai::AiEvent::Error(e),
    });
}

#[derive(Debug, PartialEq, Eq)]
enum KeyChange {
    Keep,
    Clear,
    Set(String),
}

/// Splits a config sent by the UI into the settings and what to do with the stored key. A save
/// with no key keeps it; an explicit empty string clears it.
fn apply_ai_config(
    current: &ai::AiConfig,
    mut incoming: ai::AiConfig,
) -> (ai::AiConfig, KeyChange) {
    let change = match incoming.api_key.take() {
        None => KeyChange::Keep,
        Some(k) if k.trim().is_empty() => KeyChange::Clear,
        Some(k) => KeyChange::Set(k.trim().to_string()),
    };
    incoming.key_stored = current.key_stored;
    // A key from before it was noted whose it is: only the server it is used with right now can be that.
    // Without one (the models were on this computer) nobody knows, and it goes to none.
    incoming.key_for = match &current.key_for {
        Some(home) => Some(home.clone()),
        None if current.key_stored == Some(false) => None,
        None if uses_key(current) => Some(ai::key_home(current)),
        None => Some(String::new()),
    };
    incoming.api_key = current
        .api_key
        .clone()
        .filter(|_| !uses_key(&incoming) || ai::key_fits(&incoming));
    (incoming, change)
}

fn save_ai_config(dir: &Path, config: &ai::AiConfig) {
    let path = dir.join("ai.json");
    if let Ok(data) = serde_json::to_string_pretty(config) {
        let _ = std::fs::write(path, data);
    }
}

#[derive(Debug)]
struct Shell {
    tabs: Vec<Tab>,
    shown: Option<ViewId>,
    /// Two tabs that show side by side whenever one of them is chosen (Q-12): left, right, and
    /// where the gap is.
    split: Option<(ViewId, ViewId, f32)>,
    /// Until then a page window that gets the keyboard got it by being shown, not from you.
    split_settles: Option<Instant>,
    rail_width: i32,
    active_space: usize,
    /// The tab you were on last in each space (Home, Work, Personal), so switching back returns to it.
    space_last: [Option<ViewId>; 3],
    /// The tab on screen that you are closing: the one after it gets the keyboard. True: you were in
    /// that page (Ctrl+W), not in our UI.
    closing: Option<(ViewId, bool)>,
    is_private: bool,
    /// The program has just started on an empty tab: the address bar takes the keyboard as soon
    /// as the UI has loaded.
    focus_address_on_load: bool,
    history: Option<HistoryStore>,
    tab_visit_id: HashMap<ViewId, i64>,
    tab_urls: HashMap<ViewId, String>,
    /// Tabs that were just opened again from an earlier run, or woken, and until when that counts
    /// (`search_again`).
    reopened: HashMap<ViewId, Instant>,
    /// Page scripts the assistant started, waiting for the page's answer: request id -> (tab, reply).
    agent_pending: HashMap<u64, (ViewId, tokio::sync::oneshot::Sender<String>)>,
    /// The reading view opened last (Q-14): its tab, the id its choices come in under, and how many
    /// more are taken (a page could send them too).
    reading: Option<(ViewId, u64, u8)>,
    /// Questions to the user ("allow this click?") waiting for the answer.
    agent_confirms: HashMap<u64, tokio::sync::oneshot::Sender<String>>,
    agent_next: u64,
    /// Files found for what is typed after a colon in the Helm (S-02).
    found: file_results::FileResults,
    /// The extension popup that is open (a small window under the notch), if any.
    popup: Option<ViewId>,
    /// A newer, signed version that was found, and the downloaded file once it has been checked.
    update_available: Option<updater::Available>,
    update_file: Option<PathBuf>,
    /// The web tab you were on last. The assistant works there when you are on a page of ours (the
    /// chat page is a tab too).
    last_web: Option<ViewId>,
    /// Screenshots the UI asked for (to attach to a message): DevTools id -> (tab, UI request id).
    ui_captures: HashMap<u64, (ViewId, u64)>,
    /// The still picture being taken of the page on screen: DevTools id, tab.
    still: Option<(u64, ViewId)>,
    /// When the last one was asked for.
    still_at: Option<std::time::Instant>,
    /// Pages being saved as a picture: DevTools id -> tab.
    pictures: HashMap<u64, ViewId>,
    /// Pages brought up off to the side for a screenshot: DevTools id -> tab (a page that is not
    /// shown draws no frames, so it cannot be captured until it is shown).
    shot_hidden: HashMap<u64, ViewId>,
    /// Whole-page captures that fell back to the visible part.
    shot_partial: std::collections::HashSet<u64>,
    tab_titles: HashMap<ViewId, String>,
    /// "Download the video", from the question to the choice.
    finding: films::Finding,
    /// Films whose download has just begun, by its number.
    films: HashMap<u32, segdl::Film>,
    /// Each tab's site icon as a `data:` URL (N-05), saved with the session.
    tab_icons: HashMap<ViewId, String>,
    closed_tabs: VecDeque<ClosedTabRecord>,
    next_closed_id: u64,
    /// The sites with "Forget on close". `None`: not asked for yet.
    forgotten: Option<Vec<String>>,
    /// Which of them each tab was on: the site, and the places (`https://host:port`) of it.
    forget_later: HashMap<ViewId, std::collections::HashSet<(String, String)>>,
    extensions: extensions::ExtensionsStore,
    /// Extensions that are being started with the browser and have not answered yet. Until they have,
    /// pages wait, or the extensions' scripts would be missing in them (Q-71).
    starting: std::collections::HashSet<String>,
    /// Where the location comes from, as the engine was last told.
    #[cfg(target_os = "linux")]
    location: location::Location,
    /// Tabs whose page waits for that. Their address is in `tab_urls`.
    held: Vec<ViewId>,
    /// Store ids of extensions running in this browser right now (no restart needed for these).
    live_ext: std::collections::HashSet<String>,
    /// Owns the saved logins; all secure-store work runs on its thread.
    vault: vault_worker::Worker,
    ai_client: Arc<ai::AiClient>,
    ai_config: ai::AiConfig,
    ai_cancel: Arc<AtomicBool>,
    zoom_index: HashMap<ViewId, usize>,
    download_paths: HashMap<u32, String>,
    /// Finished downloads already looked at, and the files ClamAV found something in.
    checked_downloads: std::collections::HashSet<u32>,
    /// Pictures being turned into JPG: the file, and whether it came from a dangerous address.
    turning: HashMap<u32, (PathBuf, bool)>,
    /// Downloads that went on after they had stopped, counted for their numbers.
    resumed: u32,
    /// The list that survives a restart, and which of its entries is which download of this run.
    downloads: downloads::Downloads,
    /// Files our own pages are handing over, part by part.
    made_files: made_files::MadeFiles,
    bookmarks: bookmarks::Bookmarks,
    notes: notes::Notes,
    /// In a private window: notes may be written from it.
    notes_allowed: bool,
    /// Waits for the answer whether it may go into the notes: the page and the text.
    note_asked: Option<(ViewId, String)>,
    /// The file being restored, until its password is right.
    backup_file: Vec<u8>,
    devices: devices::Devices,
    /// Whether the battery saver was at work the last time we looked.
    saving_power: bool,
    /// What Chromium was last told about privacy (Q-01).
    privacy_applied: Option<engine_cef::PrivacyOptions>,
    /// The extension side panel on screen: its view and whose it is.
    side_panel: Option<(ViewId, String)>,
    /// The open panel that belongs to no tab, and those that belong to one, by tab (as in Chrome).
    /// Tabs an extension opens from a panel share it.
    any_tab_panel: Option<(ViewId, String)>,
    tab_panels: HashMap<ViewId, (ViewId, String)>,
    panel_for_next_tab: Option<(ViewId, String)>,
    /// Extension packages waiting for the user's yes, by download.
    crx_offers: HashMap<u32, CrxOffer>,
    download_keys: HashMap<u32, u64>,
    /// Extension downloads we already took over (see fetch_and_install_extension).
    crx_ids: std::collections::HashSet<u32>,
    /// Downloads in progress and the tab that started them (those tabs don't sleep).
    active_downloads: HashMap<u32, Option<ViewId>>,
    /// The URL last written to history per tab, so one navigation isn't recorded twice.
    last_recorded: HashMap<ViewId, String>,
    /// The app is closing: the pages closing with it must not change the saved session or the
    /// closed-tabs list (a normal close used to save an empty session).
    quitting: bool,
    logins: logins::Logins,
    next_request: u64,
    last_persist: std::cell::Cell<Option<Instant>>,
    persist_dirty: std::cell::Cell<bool>,
}

/// Autofill only on https, or on this machine (a plain http site could be read by others).
fn autofill_allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let host = vault::host_key(url);
    url.starts_with("http://")
        && (host.starts_with("localhost")
            || host.starts_with("127.0.0.1")
            || host.starts_with("[::1]"))
}

fn setting_on(name: &str) -> bool {
    load_settings_or_default(&dirs::config())
        .get(name)
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Chrome's zoom steps (percent / 100).
const ZOOM_LEVELS: [f64; 15] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];
const ZOOM_DEFAULT: usize = 7;

impl Default for Shell {
    fn default() -> Self {
        let dir = profile_dir();
        let ai_cfg = load_ai_config(&dirs::config());
        let vault = vault_worker::Worker::start(dir.join("vault.json"));
        Self {
            tabs: Vec::new(),
            shown: None,
            split: None,
            split_settles: None,
            rail_width: RAIL_WIDTH,
            active_space: 0,
            space_last: [None; 3],
            closing: None,
            is_private: false,
            focus_address_on_load: false,
            history: None,
            tab_visit_id: HashMap::new(),
            tab_urls: HashMap::new(),
            reopened: HashMap::new(),
            agent_pending: HashMap::new(),
            reading: None,
            agent_confirms: HashMap::new(),
            agent_next: 0,
            found: Default::default(),
            popup: None,
            update_available: None,
            update_file: None,
            last_web: None,
            ui_captures: HashMap::new(),
            still: None,
            still_at: None,
            pictures: HashMap::new(),
            shot_hidden: HashMap::new(),
            shot_partial: std::collections::HashSet::new(),
            tab_titles: HashMap::new(),
            finding: films::Finding::default(),
            films: HashMap::new(),
            tab_icons: HashMap::new(),
            closed_tabs: VecDeque::new(),
            forgotten: None,
            forget_later: HashMap::new(),
            next_closed_id: 1,
            extensions: extensions::ExtensionsStore::default(),
            starting: Default::default(),
            #[cfg(target_os = "linux")]
            location: Default::default(),
            held: Vec::new(),
            live_ext: std::collections::HashSet::new(),
            vault,
            ai_client: Arc::new(ai::AiClient::new()),
            ai_config: ai_cfg,
            ai_cancel: Arc::new(AtomicBool::new(false)),
            zoom_index: HashMap::new(),
            download_paths: HashMap::new(),
            checked_downloads: Default::default(),
            turning: Default::default(),
            resumed: 0,
            downloads: Default::default(),
            made_files: Default::default(),
            backup_file: Vec::new(),
            devices: devices::Devices::default(),
            bookmarks: Default::default(),
            notes: Default::default(),
            notes_allowed: false,
            note_asked: None,
            saving_power: false,
            privacy_applied: None,
            crx_offers: HashMap::new(),
            side_panel: None,
            any_tab_panel: None,
            tab_panels: HashMap::new(),
            panel_for_next_tab: None,
            download_keys: HashMap::new(),
            crx_ids: std::collections::HashSet::new(),
            active_downloads: HashMap::new(),
            last_recorded: HashMap::new(),
            quitting: false,
            logins: logins::Logins::default(),
            next_request: 0,
            last_persist: std::cell::Cell::new(None),
            persist_dirty: std::cell::Cell::new(false),
        }
    }
}

fn backup_done(result: Result<(String, Option<String>), String>) {
    to_ui(match result {
        Ok((text, path)) => ToUi::BackupDone {
            ok: true,
            text,
            path,
        },
        Err(text) => ToUi::BackupDone {
            ok: false,
            text,
            path: None,
        },
    });
}

/// Locks the backup and writes it to the downloads folder, readable by you alone.
fn write_backup(
    mut backup: backup::Backup,
    password: &str,
) -> Result<(String, Option<String>), String> {
    use std::io::Write;
    let left;
    (backup.notes, backup.note_pictures, left) =
        notes::Notes::new(profile_dir().join("notes")).pack(backup::LARGEST / 2);
    let file = backup::lock(&backup, password)?;
    let path = segdl::unique_path(&segdl::default_download_dir(), "constellations.backup");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(&path)
        .and_then(|mut f| f.write_all(&file).and_then(|()| f.sync_all()))
        .map_err(|e| format!("Not saved: {e}"))?;
    let path = path.to_string_lossy().into_owned();
    let but = match left {
        0 => String::new(),
        n => format!(". Pictures in notes that did not fit: {n}"),
    };
    Ok((format!("Saved {path}{but}"), Some(path)))
}

fn bookmark_note(text: String, added: Option<usize>, path: Option<String>) {
    to_ui(ToUi::BookmarkNote { text, added, path });
}

const OUR_PAGES: [&str; 9] = [
    "bookmarks",
    "notes",
    "history",
    "downloads",
    "settings",
    "extensions",
    "chat",
    "pictures",
    "pdf",
];

/// How well a tab fits what was typed (lower case): 0 when the words stand together in its title
/// or address, 1 when each is somewhere in them, `None` when one is missing.
fn tab_match(query: &str, title: &str, url: &str) -> Option<u8> {
    let text = format!("{title} {}", url.split_once("://").map_or(url, |u| u.1)).to_lowercase();
    if query.is_empty() || !query.split_whitespace().all(|word| text.contains(word)) {
        return None;
    }
    Some(u8::from(!text.contains(query)))
}

impl Shell {
    /// Moves one Chrome zoom step (`dir` < 0 out, > 0 in, 0 reset) and returns the factor.
    fn zoom_step(&mut self, view: ViewId, dir: i32) -> f64 {
        let cur = self.zoom_index.get(&view).copied().unwrap_or(ZOOM_DEFAULT);
        let next = match dir {
            0 => ZOOM_DEFAULT,
            d if d > 0 => (cur + 1).min(ZOOM_LEVELS.len() - 1),
            _ => cur.saturating_sub(1),
        };
        self.zoom_index.insert(view, next);
        ZOOM_LEVELS[next]
    }

    fn space_tabs(&self) -> Vec<ViewId> {
        self.tabs
            .iter()
            .filter(|t| t.space == self.active_space)
            .map(|t| t.view)
            .collect()
    }

    fn vault_path() -> PathBuf {
        profile_dir().join("vault.json")
    }

    fn send_vault(&self) {
        self.vault.run(|v| to_ui(vault_loaded(v)));
    }

    /// Runs a change to the saved logins, writes them out and shows the result. A failure is
    /// told to the user, never swallowed.
    fn change_vault(
        &self,
        change: impl FnOnce(&mut vault::VaultStore) -> Result<(), String> + Send + 'static,
    ) {
        let path = Self::vault_path();
        self.vault.run(move |v| {
            if let Err(message) = change(v).and_then(|()| v.save(&path)) {
                to_ui(ToUi::VaultError { message });
            }
            to_ui(vault_loaded(v));
        });
    }

    fn send_servers(&self, about: &str, done: Result<String, String>) {
        to_ui(ToUi::McpServers {
            servers: servers::load(&dirs::config()),
            about: about.into(),
            ok: done.is_ok(),
            message: done.unwrap_or_else(|e| e),
        });
    }

    /// Changes the list of servers, then tells the UI. Not from a private window.
    fn change_servers(
        &self,
        about: &str,
        change: impl FnOnce(&mut Vec<ai::mcp::Server>) -> Result<String, String>,
    ) -> bool {
        let done = if self.is_private {
            Err("Servers can't be changed in a private window.".into())
        } else {
            let dir = dirs::config();
            let mut all = servers::load(&dir);
            change(&mut all).and_then(|m| servers::save(&dir, &all).map(|()| m))
        };
        let good = done.is_ok();
        self.send_servers(about, done);
        good
    }

    /// Asks a server for its tools, off this thread, and switches it on when it answers.
    fn test_server(&self, id: String) {
        let Some(s) = servers::load(&dirs::config())
            .into_iter()
            .find(|s| s.id == id)
        else {
            return;
        };
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let found = (|| {
                let key = if s.has_key {
                    vault::secrets::get(&servers::key_name(&s.id))?
                } else {
                    None
                };
                rt.block_on(async {
                    let mut t = ai::mcp::Talk::open(&s.url, key).await?;
                    let found = t.tools().await;
                    t.close().await;
                    found
                })
            })();
            on_shell(move |shell| match found {
                Ok(tools) => {
                    let n = tools.len();
                    shell.change_servers(&id, |all| {
                        // Changed or removed while it was asked: this answer is not about it.
                        let now = all.iter_mut().find(|x| x.id == id && x.url == s.url);
                        let now = now.ok_or("It was changed meanwhile. Test it again.")?;
                        servers::renew(now, tools);
                        now.on = true;
                        Ok(match n {
                            0 => "It answers, but has no tools.".into(),
                            1 => "It works: 1 tool.".into(),
                            n => format!("It works: {n} tools."),
                        })
                    });
                }
                Err(e) => shell.send_servers(&id, Err(e)),
            });
        });
    }

    fn send_ai_config(&self) {
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::AiConfigLoaded {
            config: ai::AiSettingsUi::from(&self.ai_config),
        }));
    }

    /// For a config from before `key_stored`: asks the secure store once whether there is a key.
    fn look_up_ai_key(&self) {
        if !uses_key(&self.ai_config)
            || self.ai_config.key_stored.is_some()
            || self.ai_config.api_key.is_some()
        {
            return;
        }
        self.vault.run(|_| match vault::secrets::get(AI_KEY_NAME) {
            Ok(key) => on_shell(move |s| {
                // Unless a key was typed in meanwhile.
                if s.ai_config.api_key.is_none() && s.ai_config.key_stored.is_none() {
                    s.ai_config.key_stored = Some(key.is_some());
                    s.ai_config.api_key = key;
                    if !s.is_private {
                        save_ai_config(&dirs::config(), &s.ai_config);
                    }
                    s.send_ai_config();
                }
            }),
            Err(e) => eprintln!("AI key: {e}"),
        });
    }

    /// Stores or removes the AI key, then tells the UI what is now saved.
    fn change_ai_key(&mut self, change: KeyChange) {
        let before = (
            self.ai_config.api_key.clone(),
            self.ai_config.key_stored,
            self.ai_config.key_for.clone(),
        );
        // Requests made while the store is working already use the new key.
        let new = match &change {
            KeyChange::Keep => return,
            KeyChange::Clear => None,
            KeyChange::Set(k) => Some(k.clone()),
        };
        self.ai_config.key_stored = Some(new.is_some());
        self.ai_config.key_for = new.as_ref().map(|_| ai::key_home(&self.ai_config));
        self.ai_config.api_key = new.clone();
        self.vault.run(move |_| {
            let result = match &new {
                Some(k) => vault::secrets::set(AI_KEY_NAME, k),
                None => vault::secrets::delete(AI_KEY_NAME),
            };
            on_shell(move |s| {
                if let Err(message) = result {
                    // Nothing was stored: go back to what there was.
                    (
                        s.ai_config.api_key,
                        s.ai_config.key_stored,
                        s.ai_config.key_for,
                    ) = before;
                    to_ui(ToUi::VaultError { message });
                }
                if !s.is_private {
                    save_ai_config(&dirs::config(), &s.ai_config);
                }
                s.send_ai_config();
            });
        });
    }

    /// Runs a shortcut's command. The same code serves a key pressed in a page window (the
    /// engine's key hook) and in our own window (the UI sends `run-command`).
    fn run_command(&mut self, id: &str, view: Option<ViewId>) {
        let engine = &mut CefEngine;
        let v = view.or(self.shown);
        let open = |url: &str| FromUi::Open {
            url: url.into(),
            opener: None,
        };
        match id {
            "newTab" => self.handle(engine, open("")),
            "privateWindow" => open_private_window(),
            "closeTab" => {
                if let Some(v) = v {
                    self.handle(engine, FromUi::Close { view: Some(v) });
                }
            }
            "reopenTab" => self.handle(engine, FromUi::RelightClosedTab { id: None }),
            "tab1" | "tab2" | "tab3" | "tab4" | "tab5" | "tab6" | "tab7" | "tab8" | "tab9" => {
                let ids = self.space_tabs();
                let n: usize = id[3..].parse().unwrap_or(1);
                // 9 is the last one, however many there are.
                let target = if n == 9 { ids.last() } else { ids.get(n - 1) };
                if let Some(&target) = target {
                    self.show(engine, target);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: target }));
                    engine.focus_page(target);
                }
            }
            "nextTab" | "prevTab" => {
                let msg = if id == "nextTab" {
                    FromUi::NextTab
                } else {
                    FromUi::PrevTab
                };
                self.handle(engine, msg);
                if let Some(target) = self.shown {
                    engine.focus_page(target);
                }
            }
            "address" => {
                engine.focus_ui();
                engine.send_to_ui(&bridge::to_json(&ToUi::HelmFocus));
            }
            "ask" => engine.send_to_ui(&bridge::to_json(&ToUi::ToggleAsk)),
            "find" => {
                if let Some(v) = v {
                    engine.send_to_ui(&bridge::to_json(&ToUi::FindInPagePrompt { view: v }));
                }
            }
            "history" => self.handle(engine, open("constellations://history")),
            "downloads" => self.handle(engine, open("constellations://downloads")),
            "video" => {
                if let Some(view) = v {
                    self.find_film(view, "");
                }
            }
            "bookmark" => {
                if let Some(view) = v {
                    self.handle(engine, FromUi::ToggleBookmark { view });
                }
            }
            "bookmarks" => self.handle(engine, open("constellations://bookmarks")),
            "note" => {
                self.handle(engine, open("constellations://notes"));
                to_ui(ToUi::NoteOpen { id: None });
            }
            "settings" => self.handle(engine, open("constellations://settings")),
            "reload" => {
                if let Some(v) = v {
                    engine.reload(v);
                }
            }
            "back" => {
                if let Some(v) = v {
                    engine.go_back(v);
                }
            }
            "forward" => {
                if let Some(v) = v {
                    engine.go_forward(v);
                }
            }
            "zoomIn" | "zoomOut" | "zoomReset" => {
                if let Some(v) = v {
                    let dir = match id {
                        "zoomIn" => 1,
                        "zoomOut" => -1,
                        _ => 0,
                    };
                    let f = self.zoom_step(v, dir);
                    engine.set_zoom(v, f);
                }
            }
            "print" => {
                if let Some(v) = v {
                    engine.print(v);
                }
            }
            "devtools" => {
                if let Some(v) = v {
                    engine.open_devtools(v);
                }
            }
            _ => {}
        }
    }

    /// Tells the UI which wallpaper is saved (none in private windows).
    fn send_wallpaper(&self, engine: &mut CefEngine, error: Option<String>) {
        let data = if self.is_private {
            None
        } else {
            wallpaper::load(&profile_dir())
        };
        engine.send_to_ui(&bridge::to_json(&ToUi::Wallpaper { data, error }));
    }

    fn send_update(&self, state: &str, version: &str, notes: &str, message: &str, progress: f64) {
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::UpdateStatus {
            state: state.into(),
            version: version.into(),
            notes: notes.into(),
            message: message.into(),
            progress,
        }));
    }

    /// Looks for a newer version. `silent` (the automatic check) says nothing unless one is found.
    fn begin_update_check(&mut self, silent: bool) {
        if self.is_private {
            return;
        }
        let settings = load_settings_or_default(&dirs::config());
        if silent && settings["autoUpdateCheck"] == false {
            return;
        }
        let custom = settings["updateUrl"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let url = if custom.is_empty() {
            updater::DEFAULT_MANIFEST_URL.to_string()
        } else {
            custom
        };
        if !silent {
            self.send_update("checking", "", "", "", 0.0);
        }
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let res = rt.block_on(updater::check(&url, &updater::current_version()));
            CefEngine.post_ui(move || {
                SHELL_REF.with(|r| {
                    if let Some(sh) = r.borrow().as_ref()
                        && let Ok(mut s) = sh.try_borrow_mut()
                    {
                        s.on_update_checked(res, silent);
                    }
                });
            });
        });
    }

    fn on_update_checked(&mut self, res: Result<Option<updater::Available>, String>, silent: bool) {
        match res {
            Ok(Some(a)) if updater::can_self_update() => {
                self.send_update("available", &a.version, &a.notes, "", 0.0);
                self.update_available = Some(a);
            }
            // Installed by a package or from source: that is what updates it (L-12).
            Ok(Some(a)) => {
                self.update_available = None;
                self.send_update("manual", &a.version, &a.notes, "", 0.0);
            }
            Ok(None) => {
                self.update_available = None;
                if !silent {
                    self.send_update("uptodate", &updater::current_version(), "", "", 0.0);
                }
            }
            Err(e) => {
                if !silent {
                    self.send_update("error", "", "", &e, 0.0);
                }
            }
        }
    }

    fn begin_update_download(&mut self) {
        let Some(a) = self.update_available.clone() else {
            self.send_update("error", "", "", "There is no update to download.", 0.0);
            return;
        };
        self.send_update("downloading", &a.version, &a.notes, "", 0.0);
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            // Linux's temporary folder is shared between users: someone else could swap the file
            // after it was checked.
            let dir = if cfg!(windows) {
                std::env::temp_dir().join("Constellations-Updates")
            } else {
                dirs::cache().join("updates")
            };
            let last = std::sync::atomic::AtomicU64::new(0);
            let version = a.version.clone();
            let notes = a.notes.clone();
            let res = rt.block_on(updater::download(&a, &dir, |got, total| {
                // about ten messages a second at most
                let pct = (got * 1000 / total.max(1)).min(1000);
                if last.swap(pct, std::sync::atomic::Ordering::Relaxed) != pct {
                    let (v, n) = (version.clone(), notes.clone());
                    CefEngine.post_ui(move || {
                        CefEngine.send_to_ui(&bridge::to_json(&ToUi::UpdateStatus {
                            state: "downloading".into(),
                            version: v,
                            notes: n,
                            message: String::new(),
                            progress: pct as f64 / 1000.0,
                        }));
                    });
                }
            }));
            let res = res.and_then(updater::prepare);
            CefEngine.post_ui(move || {
                SHELL_REF.with(|r| {
                    if let Some(sh) = r.borrow().as_ref()
                        && let Ok(mut s) = sh.try_borrow_mut()
                    {
                        match res {
                            Ok(path) => {
                                s.update_file = Some(path);
                                s.send_update("ready", &a.version, &a.notes, "", 1.0);
                            }
                            Err(e) => s.send_update("error", &a.version, &a.notes, &e, 0.0),
                        }
                    }
                });
            });
        });
    }

    fn next_agent_id(&mut self) -> u64 {
        self.agent_next += 1;
        // Not to be guessed by a page: any frame of one can write into the console. The top bit keeps
        // them apart from the small numbers of captures, which only the engine itself answers.
        use ring::rand::SecureRandom;
        let mut luck = [0; 4];
        let _ = ring::rand::SystemRandom::new().fill(&mut luck);
        engine_api::SCRIPT_ANSWER
            | (u64::from(u32::from_ne_bytes(luck)) << 20)
            | (self.agent_next & 0xFFFFF)
    }

    /// The tab the assistant reads and acts on: the one being shown if it is a web page, otherwise
    /// the last web page you had open.
    fn agent_target(&self) -> Option<ViewId> {
        self.shown.filter(|v| self.is_web_tab(*v)).or_else(|| {
            self.last_web
                .filter(|v| self.contains(*v) && self.is_web_tab(*v))
        })
    }

    /// Takes a screenshot of `view`. A page that is not being shown is brought up far off to the
    /// side for a moment (it is never visible on screen), because hidden pages draw nothing.
    /// A picture of the page on screen, for the desktop's window previews (Q-49). Nothing is brought
    /// up for it, and one that never arrives is simply replaced by the next.
    fn take_still(&mut self, engine: &mut CefEngine, view: ViewId) {
        if self.quitting || self.shown != Some(view) || !self.is_web_tab(view) {
            return;
        }
        self.agent_next += 1;
        let id = self.agent_next & 0x7FFF_FFFF;
        self.still = Some((id, view));
        self.still_at = Some(std::time::Instant::now());
        engine.capture_screenshot(view, id as i32, false, false);
    }

    fn start_capture(&mut self, engine: &mut CefEngine, view: ViewId, id: u64, full: bool) {
        if self.on_screen(view) {
            engine.capture_screenshot(view, id as i32, full, self.pictures.contains_key(&id));
            self.watch_capture(engine, view, id, full);
            return;
        }
        // Put the page where it belongs but make it a see-through ghost for a moment: a window
        // that is not on screen draws no frames, so it cannot be captured.
        engine.set_bounds(view, page_bounds(engine, self.rail_width));
        engine.set_ghost(view, true);
        engine.set_visible(view, true);
        self.shot_hidden.insert(id, view);
        engine.after(1200, move || {
            SHELL_REF.with(|r| {
                if let Some(sh) = r.borrow().as_ref()
                    && let Ok(s) = sh.try_borrow()
                    && s.shot_hidden.contains_key(&id)
                {
                    let sharp = s.pictures.contains_key(&id);
                    CefEngine.capture_screenshot(view, id as i32, full, sharp);
                }
            });
        });
        self.watch_capture(engine, view, id, full);
    }

    /// If a picture does not arrive: a whole-page capture is retried as the visible part (some pages
    /// do not answer a second whole-page request), and after that it is reported as failed. Either
    /// way a page brought up for the picture goes back into hiding.
    /// The extensions for the UI, with which of them already run in this browser.
    fn ext_list(&self) -> Vec<extensions::ExtensionInfo> {
        let mut list = self.extensions.list();
        for e in &mut list {
            e.live = e.enabled && self.live_ext.contains(&e.id);
        }
        list
    }

    fn send_ext_list(&self) {
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::ExtensionsLoaded {
            extensions: self.ext_list(),
        }));
    }

    /// Start an extension in the running browser (a private DevTools command), so it works at once.
    /// If Chromium refuses, it stays registered and starts at the next launch.
    fn activate_extension(&mut self, key: String, download: Option<String>) {
        let Some(info) = self.extensions.list().into_iter().find(|e| e.id == key) else {
            return;
        };
        let Some(path) = info.path.clone() else {
            return;
        };
        if self.is_private || self.live_ext.contains(&key) {
            return;
        }
        if info.side_panel.is_some() {
            // Its worker is helped from its first start (Claude's panel needs it).
            CefEngine.watch_extension_workers();
            CefEngine.extension_had_before(&info.chrome_id, info.ran_last());
        }
        let answer = move |res| {
            CefEngine.post_ui(move || {
                SHELL_REF.with(|r| {
                    if let Some(sh) = r.borrow().as_ref()
                        && let Ok(mut s) = sh.try_borrow_mut()
                    {
                        s.extension_activated(key, res, download);
                    }
                });
            });
        };
        if extensions_keep::wanted(&info) {
            std::thread::spawn(move || answer(extensions_keep::load(&info)));
            return;
        }
        CefEngine.devtools_call(
            "Extensions.loadUnpacked",
            serde_json::json!({ "path": path }),
            answer,
        );
    }

    fn extension_activated(
        &mut self,
        key: String,
        res: Result<serde_json::Value, String>,
        download: Option<String>,
    ) {
        if self.starting.remove(&key) && self.starting.is_empty() {
            self.load_held(&mut CefEngine);
        }
        let name = self
            .extensions
            .list()
            .into_iter()
            .find(|e| e.id == key)
            .map(|e| e.name)
            .unwrap_or_default();
        let note = match res {
            Ok(v) => {
                self.live_ext.insert(key.clone());
                if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                    #[cfg(target_os = "linux")]
                    CefEngine.no_location_for(id);
                    self.extensions.set_chrome_id(&key, id);
                }
                if let Some(e) = self.extensions.extensions.get_mut(&key) {
                    e.last_run = Some(e.version.clone());
                }
                let _ = self.extensions.save(&profile_dir());
                format!("Installed {name}. It is ready to use.")
            }
            Err(e) => {
                eprintln!("Extension {name}: live load failed: {e}");
                format!("Installed {name}. Restart Constellations to use it.")
            }
        };
        self.send_ext_list();
        if let Some(id) = download {
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadNote {
                id,
                text: note,
                closed: true,
                install: false,
                quiet: false,
            }));
        }
    }

    /// Stop an extension in the running browser.
    fn deactivate_extension(&mut self, key: &str) {
        if !self.live_ext.remove(key) {
            return;
        }
        if let Some(info) = self.extensions.list().into_iter().find(|e| e.id == key)
            && !info.chrome_id.is_empty()
        {
            CefEngine.devtools_call(
                "Extensions.uninstall",
                serde_json::json!({ "id": info.chrome_id }),
                |res| {
                    if let Err(e) = res {
                        eprintln!("Extension unload: {e}");
                    }
                },
            );
        }
    }

    /// Opens an extension's side panel, or closes it (`None`, or the one that is open).
    fn toggle_side_panel(&mut self, engine: &mut CefEngine, id: Option<String>) {
        let was = self.side_panel.clone();
        if let Some((view, _)) = &was {
            self.close_panel(engine, *view);
        }
        let wanted = id.filter(|id| was.as_ref().is_none_or(|(_, open)| open != id));
        let ext = wanted.and_then(|id| {
            self.extensions
                .list()
                .into_iter()
                .find(|e| e.id == id && e.enabled && !e.chrome_id.is_empty())
        });
        if let Some(ext) = ext
            && let Some(page) = ext.side_panel.as_deref()
        {
            let url = format!("chrome-extension://{}/{page}", ext.chrome_id);
            let wants_tab = ext
                .path
                .as_deref()
                .is_some_and(|p| extensions::panel_wants_tab(Path::new(p)));
            let tab = self.shown.filter(|_| wants_tab);
            let page = self.shown_url();
            let view = engine.create_side_panel(&url, tab, move |target| {
                side_panel::shim(&page, wants_tab, target)
            });
            match tab {
                Some(tab) => {
                    self.tab_panels.insert(tab, (view, ext.id));
                }
                None => self.any_tab_panel = Some((view, ext.id)),
            }
        }
        self.sync_side_panel(engine);
    }

    /// Shows the panel that goes with the tab on screen, if there is one.
    fn sync_side_panel(&mut self, engine: &mut CefEngine) {
        let wanted = self
            .shown
            .and_then(|tab| self.tab_panels.get(&tab))
            .or(self.any_tab_panel.as_ref())
            .cloned();
        if wanted == self.side_panel {
            return;
        }
        engine.show_side_panel(wanted.as_ref().map(|(view, _)| *view));
        let name = wanted.as_ref().map(|(_, id)| {
            let ext = self.extensions.list().into_iter().find(|e| e.id == *id);
            ext.map(|e| e.name).unwrap_or_default()
        });
        self.side_panel = wanted;
        engine.send_to_ui(&bridge::to_json(&ToUi::SidePanel {
            width: name.as_ref().map_or(0, |_| engine_cef::SIDE_PANEL_WIDTH),
            name: name.unwrap_or_default(),
        }));
    }

    fn is_side_panel(&self, view: ViewId) -> bool {
        self.any_tab_panel
            .iter()
            .chain(self.tab_panels.values())
            .any(|(v, _)| *v == view)
    }

    fn close_panel(&mut self, engine: &mut CefEngine, panel: ViewId) {
        if !self.is_side_panel(panel) {
            return;
        }
        self.any_tab_panel.take_if(|(v, _)| *v == panel);
        self.tab_panels.retain(|_, (v, _)| *v != panel);
        self.sync_side_panel(engine);
        engine.close_view(panel);
    }

    /// An extension goes away: so do its panels, on every tab.
    fn close_panels_of(&mut self, engine: &mut CefEngine, id: &str) {
        let open: Vec<ViewId> = self
            .any_tab_panel
            .iter()
            .chain(self.tab_panels.values())
            .filter(|(_, whose)| whose == id)
            .map(|(view, _)| *view)
            .collect();
        for view in open {
            self.close_panel(engine, view);
        }
    }

    /// A tab is gone: its panel goes too, unless another tab shares it.
    fn drop_panel_of_tab(&mut self, tab: ViewId) {
        if let Some((panel, _)) = self.tab_panels.remove(&tab)
            && !self.is_side_panel(panel)
        {
            if self.side_panel.as_ref().is_some_and(|(v, _)| *v == panel) {
                self.sync_side_panel(&mut CefEngine);
            }
            CefEngine.close_view(panel);
        }
    }

    /// An extension opened a tab: it belongs to the page on screen, and so to the panel beside it
    /// (Claude goes on working there).
    fn open_extension_tab(&mut self, engine: &mut CefEngine, url: &str) {
        let from = self.shown.filter(|v| self.contains(*v));
        self.panel_for_next_tab = from.and_then(|tab| self.tab_panels.get(&tab).cloned());
        // The page makes way for the new one. If it had the keyboard, that goes along: Windows would
        // leave it with the window that is hidden now, and what is typed would be lost (Q-70).
        // Whoever types in the side panel or the address bar keeps it.
        let had_keyboard = from.is_some_and(|tab| engine.page_is_active(tab));
        self.open_tab(engine, url, from, false);
        if had_keyboard && let Some(new) = self.shown {
            engine.focus_page(new);
        }
    }

    /// Every option that protects the user, handed to the engine.
    fn apply_protection(&mut self, engine: &CefEngine, settings: &serde_json::Value) {
        engine.set_global_privacy_control(settings["globalPrivacyControl"] != false);
        engine.set_fingerprint_protection(settings["fingerprintProtection"] == true);
        engine.set_shields_enabled(settings["shieldsEnabled"] != false);
        engine.set_danger_warnings(settings["warnDangerousSites"] != false);
        engine.set_hide_cookie_notices(settings["hideCookieNotices"] != false);
        engine.set_clean_links(settings["cleanLinks"] != false);
        let wanted = settings::privacy_options(settings);
        // Other settings are saved often; Chromium only hears of a change.
        if self.privacy_applied.as_ref() != Some(&wanted) {
            for reason in engine.apply_privacy(&wanted) {
                eprintln!("Privacy option refused: {reason}");
            }
            self.privacy_applied = Some(wanted);
        }
    }

    /// Tells the engine where the location comes from, if that has changed. The first time, pages wait
    /// until it is settled: a site that was allowed before must not get a place the user switched off.
    #[cfg(target_os = "linux")]
    fn apply_location(&mut self, settings: &serde_json::Value) {
        let wanted = location::source_in(settings);
        // The unit tests have no engine to tell.
        if cfg!(test) || self.location.source == Some(wanted) {
            return;
        }
        if self.location.source.is_none() {
            self.starting.insert(LOCATION.to_string());
        }
        let extensions: Vec<String> = self
            .extensions
            .list()
            .into_iter()
            .filter(|e| e.enabled && !e.chrome_id.is_empty())
            .map(|e| e.chrome_id)
            .collect();
        CefEngine.set_location(wanted, &extensions, |r| {
            if let Err(e) = r {
                eprintln!("Location: {e}");
            }
            on_shell(|s| {
                if s.starting.remove(LOCATION) && s.starting.is_empty() {
                    s.load_held(&mut CefEngine);
                }
            });
        });
        self.location.set_source(wanted);
    }

    fn shown_url(&self) -> String {
        self.shown
            .and_then(|v| self.tab_urls.get(&v))
            .cloned()
            .unwrap_or_default()
    }

    /// The panel's extension asks "which tab is this?": keep it told.
    fn tell_side_panel(&self) {
        if let Some((view, _)) = &self.side_panel {
            CefEngine.run_page_script(*view, &side_panel::page_changed(&self.shown_url()));
        }
    }

    /// Keeps the list up to date with what the engine reports about a download.
    fn record_download(&mut self, info: &engine_api::DownloadInfo) {
        use downloads::State;
        let state = if info.complete {
            State::Done
        } else if info.cancelled {
            State::Cancelled
        } else if info.interrupted {
            if info.kept {
                State::Paused
            } else {
                State::Failed
            }
        } else {
            State::Active
        };
        let size = info.total_bytes.unwrap_or(info.received_bytes);
        let key = *self.download_keys.entry(info.id).or_insert_with(|| {
            self.downloads.add(downloads::Entry {
                name: info.file_name.clone(),
                url: info.url.clone(),
                when: u64::try_from(unix_now()).unwrap_or(0),
                film: self.films.remove(&info.id),
                private: info.private,
                ..Default::default()
            })
        });
        let Some(entry) = self.downloads.get_mut(key) else {
            return;
        };
        let changed = entry.state != state || (entry.path.is_empty() && !info.path.is_empty());
        if !info.path.is_empty() {
            entry.path = info.path.clone();
        }
        // The engine's first report can come before the name is known. In the private folder the file's own
        // name says nothing.
        let named = std::path::Path::new(&entry.path).file_name();
        let name = named.filter(|_| !info.private).map_or_else(
            || info.file_name.clone(),
            |n| n.to_string_lossy().into_owned(),
        );
        let changed = changed || (!name.is_empty() && entry.name != name);
        if !name.is_empty() {
            entry.name = name;
        }
        entry.size = size.max(entry.size);
        // A film's size is only a guess until it is there.
        if info.complete
            && entry.film.is_some()
            && let Ok(m) = std::fs::metadata(&entry.path)
        {
            entry.size = m.len() as i64;
        }
        if entry.state != State::Infected {
            entry.state = state;
        }
        if changed {
            self.downloads.save();
            self.send_downloads();
        }
    }

    fn mark_infected(&mut self, id: u32) {
        let key = self.download_keys.get(&id).copied();
        if let Some(entry) = key.and_then(|k| self.downloads.get_mut(k)) {
            entry.state = downloads::State::Infected;
            self.downloads.save();
            self.send_downloads();
        }
    }

    fn send_notes(&self) {
        to_ui(ToUi::Notes {
            items: self.notes.list(),
            asks: self.is_private && !self.notes_allowed,
        });
    }

    /// A private window keeps nothing, unless it was told to.
    fn may_write_notes(&self) -> Result<(), String> {
        if self.is_private && !self.notes_allowed {
            return Err("This window is private, so nothing was saved.".into());
        }
        Ok(())
    }

    fn notes_done(&self, done: Result<(), String>) {
        if let Err(text) = done {
            to_ui(ToUi::NoteNote { text, path: None });
        }
        self.send_notes();
    }

    /// "Save to Notes" in a page's menu: the page, or the words selected on it, with the link.
    fn note_from_page(&mut self, view: ViewId, words: &str) {
        let url = self.tab_urls.get(&view).cloned().unwrap_or_default();
        if !bookmarks::allowed(&url) {
            return;
        }
        let page = self.tab_titles.get(&view).cloned().unwrap_or_default();
        let text = notes::from_page(words, &page, &url);
        // Asked every time: what is kept says where you were.
        if self.is_private {
            let title = notes::title(&text);
            self.note_asked = Some((view, text));
            to_ui(ToUi::NoteAsk { view, title });
        } else {
            self.keep_note(view, &text);
        }
    }

    fn keep_note(&mut self, view: ViewId, text: &str) {
        let (id, error) = match self.notes.keep(text) {
            Ok(id) => (id, None),
            Err(e) => (String::new(), Some(e)),
        };
        to_ui(ToUi::NoteKept {
            view,
            id,
            title: notes::title(text),
            error,
        });
        self.send_notes();
    }

    fn send_bookmarks(&mut self, sources: Option<Vec<String>>) {
        self.share_marks();
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::Bookmarks {
            items: self.bookmarks.list().to_vec(),
            sources,
            undo: self.bookmarks.can_undo(),
            read_only: self.bookmarks.read_only(),
        }));
    }

    fn add_bookmarks(&mut self, found: Result<Vec<bookmarks::Bookmark>, String>) {
        match found.and_then(|items| self.bookmarks.add(items)) {
            Ok(added) => {
                bookmark_note(String::new(), Some(added), None);
                self.send_bookmarks(None);
            }
            Err(text) => bookmark_note(text, None, None),
        }
    }

    /// Tells the UI about a change, or why there is none.
    fn bookmarks_changed(&mut self, result: Result<(), String>) {
        if let Err(text) = result {
            bookmark_note(text, None, None);
        }
        self.send_bookmarks(None);
    }

    /// Adds a file that was made here, not fetched, to the list of downloads.
    fn turn_picture(&mut self, id: u32, path: PathBuf, danger: bool) {
        let name = path.file_stem().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        match made_files::give(path.clone()) {
            Some(url) => {
                self.turning.insert(id, (path, danger));
                CefEngine.send_to_ui(&bridge::to_json(&ToUi::TurnPicture { id, name, url }));
            }
            None => check_download(id, path, danger),
        }
    }

    fn picture_kept(&mut self, id: u32) {
        if let Some((path, danger)) = self.turning.remove(&id) {
            check_download(id, path, danger);
        }
    }

    /// `made` is the JPG or PNG for download `id`: it takes the old file's place, here and in the list.
    fn picture_turned(&mut self, id: u32, made: PathBuf) {
        let Some((old, danger)) = self.turning.remove(&id) else {
            // Too late, the old one stays.
            let _ = std::fs::remove_file(made);
            return;
        };
        let path = webp::replace(&old, made);
        let size = std::fs::metadata(&path).map_or(0, |m| m.len() as i64);
        let shown = path.to_string_lossy().into_owned();
        let name = path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        self.download_paths.insert(id, shown.clone());
        let key = self.download_keys.get(&id).copied();
        if let Some(entry) = key.and_then(|k| self.downloads.get_mut(k)) {
            entry.path = shown.clone();
            entry.name = name.clone();
            entry.size = size;
            self.downloads.save();
            self.send_downloads();
        }
        let done = engine_api::Event::Download(engine_api::DownloadInfo {
            id,
            file_name: name,
            path: shown,
            received_bytes: size,
            total_bytes: Some(size),
            complete: true,
            ..Default::default()
        });
        if let Some(msg) = bridge::event_to_ui(&done) {
            CefEngine.send_to_ui(&bridge::to_json(&msg));
        }
        check_download(id, path, danger);
    }

    fn list_made_file(&mut self, path: &std::path::Path) -> i64 {
        let size = std::fs::metadata(path).map_or(0, |m| m.len() as i64);
        let name = path.file_name().unwrap_or_default();
        self.downloads.add(downloads::Entry {
            name: name.to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            size,
            when: unix_now() as u64,
            state: downloads::State::Done,
            ..Default::default()
        });
        self.downloads.save();
        self.send_downloads();
        size
    }

    /// PDF to Word or back, next to the old file (Q-21). The new one joins the downloads.
    fn convert_file(&mut self, key: Option<u64>, path: PathBuf) {
        let say = move |text: String, missing: bool| {
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::ConvertNote { key, text, missing }));
        };
        if self.downloads.infected(&path.to_string_lossy()) {
            return say(
                "Not converted: this file is known to be harmful.".into(),
                false,
            );
        }
        say(
            match office::target(&path) {
                Some(office::To::Pdf) => "Making a PDF…".into(),
                _ => "Making a Word document…".into(),
            },
            false,
        );
        let scratch = if self.is_private {
            dirs::private_session()
        } else {
            dirs::cache()
        };
        std::thread::spawn(move || {
            let done = office::turn(&path, &scratch, &segdl::default_download_dir());
            on_shell(move |s| match done {
                Ok((new, text)) => {
                    s.list_made_file(&new);
                    say(text, false);
                }
                Err(office::Trouble::Missing) => say(
                    "This needs LibreOffice, a free office program, on this computer.".into(),
                    true,
                ),
                Err(office::Trouble::Failed(why)) => say(why, false),
            });
        });
    }

    /// A download for the private folder is whole.
    fn private_arrived(&mut self, info: &engine_api::DownloadInfo) {
        let (id, path) = (info.id, PathBuf::from(&info.path));
        let about = private_folder::About {
            name: info.file_name.clone(),
            url: info.url.clone(),
            when: unix_now().max(0) as u64,
        };
        let from = path.clone();
        playing::arrived(path, about, move |s, text, good| {
            // What could not be taken in is not left lying about in the clear.
            let _ = std::fs::remove_file(from);
            s.download_paths.remove(&id);
            if let Some(key) = s.download_keys.remove(&id) {
                s.downloads.remove(key);
                s.send_downloads();
            }
            note_on_download(id, text, !good, false);
        });
    }

    fn send_downloads(&self) {
        let mut items = self.downloads.list();
        for e in items
            .iter_mut()
            .filter(|e| e.state == downloads::State::Active)
        {
            let id = self.download_keys.iter().find(|(_, k)| **k == e.key);
            e.id = id.map(|(id, _)| *id);
        }
        for e in items
            .iter_mut()
            .filter(|e| e.exists && e.state == downloads::State::Done)
        {
            e.play = playing::address_of(&e.path);
        }
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadsList { items }));
    }

    /// The list's key of a download, given by that key or by its number in this run.
    fn download_key(&self, key: Option<u64>, id: Option<String>) -> Option<u64> {
        key.or_else(|| {
            let id = id?.parse::<u32>().ok()?;
            self.download_keys.get(&id).copied()
        })
    }

    fn resume_download(&mut self, key: u64) {
        let Some(entry) = self.downloads.get(key) else {
            return;
        };
        if entry.state != downloads::State::Paused {
            return;
        }
        let Some(state) = segdl::unfinished(entry.path.as_ref()) else {
            // Somebody deleted the parts.
            if let Some(e) = self.downloads.get_mut(key) {
                e.state = downloads::State::Failed;
            }
            self.downloads.save();
            return self.send_downloads();
        };
        // Far from the engine's own numbers and from those of `picture_progress`.
        self.resumed += 1;
        let id = 0x2000_0000 + self.resumed;
        self.download_keys.retain(|_, k| *k != key);
        self.download_keys.insert(id, key);
        CefEngine.resume_download(id, state);
    }

    /// A downloaded Chrome extension (.crx) is unpacked into the profile and added to Extensions,
    /// instead of being handed to some other browser.
    /// The file is renamed into place just after the "complete" event, so look again a few times.
    fn install_downloaded_extension_try(
        &mut self,
        id: String,
        path: String,
        store_id: Option<String>,
        attempt: u32,
    ) {
        if !std::path::Path::new(&path).exists() && attempt < 8 {
            CefEngine.after(500, move || {
                SHELL_REF.with(|r| {
                    if let Some(sh) = r.borrow().as_ref()
                        && let Ok(mut s) = sh.try_borrow_mut()
                    {
                        s.install_downloaded_extension_try(id, path, store_id, attempt + 1);
                    }
                });
            });
            return;
        }
        let path = path.as_str();
        let note = |text: String| {
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadNote {
                id: id.to_string(),
                text,
                closed: true,
                install: false,
                quiet: false,
            }));
        };
        if self.is_private {
            note("Not installed: extensions are not added from a private window.".into());
            return;
        }
        let dest = profile_dir().join("extensions");
        let installed =
            extensions::unpack_crx(std::path::Path::new(path), &dest, store_id.as_deref())
                .and_then(|(dir, key)| {
                    // Only a store extension gets the key, which gives it the store's id.
                    if store_id.is_some() {
                        extensions::set_key(&dir, &key)?;
                    }
                    self.extensions.load_unpacked(&dir)
                });
        match installed {
            Ok(info) => {
                if let Some(wanted) = store_id
                    && let Some(e) = self.extensions.extensions.get_mut(&info.id)
                {
                    e.store_id = wanted;
                }
                let _ = self.extensions.save(&profile_dir());
                self.send_ext_list();
                note(format!("Installing {}...", info.name));
                self.activate_extension(info.id.clone(), Some(id.to_string()));
            }
            Err(e) => note(format!("Not installed: {e}")),
        }
    }

    /// A package that did not come through the Web Store's own button: say so and wait to be told.
    fn offer_extension(&mut self, id: u32, offer: CrxOffer) {
        self.crx_offers.insert(id, offer);
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadNote {
            id: id.to_string(),
            text: "An extension, not added from the Web Store's page. Install it only if you trust where it came from.".into(),
            closed: true,
            install: true,
            quiet: false,
        }));
    }

    /// The store's id of an installed extension we unpacked: remembered, or (for installs made
    /// before that) the name of its folder.
    fn store_id_of(info: &extensions::ExtensionInfo) -> Option<String> {
        if webstore::is_id(&info.store_id) {
            return Some(info.store_id.clone());
        }
        let dir = PathBuf::from(info.path.as_deref()?);
        if dir.parent() != Some(&profile_dir().join("extensions")) {
            return None;
        }
        let name = dir.file_name()?.to_str()?;
        let id = name.get(..32)?;
        (name.ends_with("crx") && webstore::is_id(id)).then(|| id.to_string())
    }

    /// At start, before anything is loaded: newer versions that were downloaded take their place.
    fn apply_extension_updates(&mut self) {
        let mut changed = false;
        for old in self.extensions.list() {
            let Some(dir) = old.path.clone().map(PathBuf::from) else {
                continue;
            };
            if !extensions_update::swap(&dir) {
                continue;
            }
            if let Ok(new) = self.extensions.load_unpacked(&dir)
                && let Some(e) = self.extensions.extensions.get_mut(&new.id)
            {
                e.enabled = old.enabled;
                e.store_id = Self::store_id_of(&old).unwrap_or_default();
            }
            changed = true;
        }
        if changed {
            let _ = self.extensions.save(&profile_dir());
        }
    }

    /// Looks for newer versions of the installed extensions, and on KDE fetches Plasma's once.
    fn check_extensions(&mut self) {
        if self.is_private {
            return;
        }
        let settings = load_settings_or_default(&dirs::config());
        let mut wanted = Vec::new();
        if settings["updateExtensions"] != false {
            for info in self.extensions.list() {
                let (Some(store_id), Some(dir)) = (Self::store_id_of(&info), info.path.as_deref())
                else {
                    continue;
                };
                let newest = if info.pending.is_empty() {
                    info.version.clone()
                } else {
                    info.pending.clone()
                };
                let store_id_copy = store_id.clone();
                wanted.push(extensions_update::Wanted {
                    key: info.id.clone(),
                    store_id,
                    version: newest,
                    into: PathBuf::from(format!("{dir}.new")),
                    // Only if it already runs under the store's id: a new id would lose its data.
                    with_key: info.chrome_id == store_id_copy,
                });
            }
        }
        if let Some(store_id) = self.missing_default_extension() {
            wanted.push(extensions_update::Wanted {
                key: String::new(),
                into: profile_dir()
                    .join("extensions")
                    .join(format!("{store_id}crx")),
                store_id,
                version: "0".into(),
                with_key: true,
            });
        }
        if wanted.is_empty() {
            return;
        }
        let holding = dirs::cache().join("extension-downloads");
        std::thread::spawn(move || {
            let fetched = extensions_update::fetch(&wanted, &holding);
            CefEngine.post_ui(move || {
                SHELL_REF.with(|r| {
                    if let Some(sh) = r.borrow().as_ref()
                        && let Ok(mut s) = sh.try_borrow_mut()
                    {
                        s.extensions_fetched(fetched);
                    }
                });
            });
        });
    }

    /// The extension that comes with the browser and is not there yet: Plasma's, on a KDE desktop
    /// that has its other half installed. Offered once: removing it keeps it removed.
    fn missing_default_extension(&self) -> Option<String> {
        if !cfg!(target_os = "linux")
            || std::env::args().any(|a| a == "--no-default-extensions")
            || !std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"))
            || !Path::new(PLASMA_HOST).exists()
            || profile_dir().join(DEFAULTS_DONE).exists()
        {
            return None;
        }
        let have = self
            .extensions
            .list()
            .iter()
            .any(|e| Self::store_id_of(e).as_deref() == Some(PLASMA_ID));
        (!have).then(|| PLASMA_ID.to_string())
    }

    fn extensions_fetched(&mut self, fetched: Vec<extensions_update::Fetched>) {
        for done in fetched {
            if done.key.is_empty() {
                // A new one.
                if let Ok(info) = self.extensions.load_unpacked(&done.into) {
                    if let Some(e) = self.extensions.extensions.get_mut(&info.id) {
                        e.store_id = done.store_id.clone();
                    }
                    let _ = std::fs::write(profile_dir().join(DEFAULTS_DONE), &done.store_id);
                    self.activate_extension(info.id, None);
                }
            } else if let Some(e) = self.extensions.extensions.get_mut(&done.key) {
                e.pending = done.version;
            }
        }
        let _ = self.extensions.save(&profile_dir());
        self.send_ext_list();
    }

    fn fetch_and_install_extension(&mut self, id: u32, url: String) {
        let note = move |text: String| {
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadNote {
                id: id.to_string(),
                text,
                closed: true,
                install: false,
                quiet: false,
            }));
        };
        if self.is_private {
            note("Not installed: extensions are not added from a private window.".into());
            return;
        }
        note("Installing the extension...".into());
        let store_id = webstore::id_from_url(&url);
        // Named after the store id when the link has one, so installing it again replaces it.
        let ext_name = store_id.clone().unwrap_or_else(|| {
            let tail = url
                .split('?')
                .next()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or("");
            let t: String = tail
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(40)
                .collect();
            if t.is_empty() { format!("ext{id}") } else { t }
        });
        // What is unpacked here runs in the browser: not in Linux's shared temporary folder.
        let holding = if cfg!(windows) {
            std::env::temp_dir().join("Constellations-Extensions")
        } else {
            dirs::cache().join("extension-downloads")
        };
        let dest = holding.join(format!("{ext_name}.crx.zip"));
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let res = rt.block_on(extensions::fetch_crx(&url, &dest));
            CefEngine.post_ui(move || {
                SHELL_REF.with(|r| {
                    if let Some(sh) = r.borrow().as_ref()
                        && let Ok(mut s) = sh.try_borrow_mut()
                    {
                        match res {
                            Ok(()) => {
                                s.install_downloaded_extension_try(
                                    id.to_string(),
                                    dest.to_string_lossy().to_string(),
                                    store_id,
                                    0,
                                );
                                let _ = std::fs::remove_file(&dest);
                            }
                            Err(e) => CefEngine.send_to_ui(&bridge::to_json(&ToUi::DownloadNote {
                                id: id.to_string(),
                                text: format!("Not installed: {e}"),
                                closed: true,
                                install: false,
                                quiet: false,
                            })),
                        }
                    }
                });
            });
        });
    }

    fn watch_capture(&mut self, engine: &mut CefEngine, view: ViewId, id: u64, full: bool) {
        engine.after(7_000, move || {
            SHELL_REF.with(|r| {
                if let Some(sh) = r.borrow().as_ref()
                    && let Ok(mut s) = sh.try_borrow_mut()
                    && full
                    && (s.ui_captures.contains_key(&id) || s.agent_pending.contains_key(&id))
                {
                    s.shot_partial.insert(id);
                    CefEngine.capture_screenshot(view, id as i32, false, false);
                }
            });
        });
        engine.after(16_000, move || {
            SHELL_REF.with(|r| {
                if let Some(sh) = r.borrow().as_ref()
                    && let Ok(mut s) = sh.try_borrow_mut()
                {
                    s.end_capture(id);
                    s.shot_partial.remove(&id);
                    if let Some((_, tx)) = s.agent_pending.remove(&id) {
                        let _ = tx.send("Not done: the page could not be captured.".into());
                    }
                    if let Some(view) = s.pictures.remove(&id) {
                        s.picture_done(id, view, "");
                    }
                    if let Some((_, request)) = s.ui_captures.remove(&id) {
                        CefEngine.send_to_ui(&bridge::to_json(&ToUi::PageCaptured {
                            request,
                            ok: false,
                            data: String::new(),
                            title: String::new(),
                            url: String::new(),
                            message: "The page could not be captured.".into(),
                        }));
                    }
                }
            });
        });
    }

    /// Shows a picture being saved the way a download is shown, first running and then done.
    fn picture_progress(&mut self, id: u64, saved: Option<Result<picture::Saved, String>>) {
        // Far from the engine's own numbers, which count up from 1.
        let id = 0x4000_0000 | u32::try_from(id & 0x3FFF_FFFF).unwrap_or(0);
        let mut info = engine_api::DownloadInfo {
            id,
            file_name: "Picture of the page".into(),
            ..Default::default()
        };
        let mut note = None;
        match saved {
            None => {}
            Some(Ok(done)) => {
                info.file_name = done
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                info.received_bytes = done.bytes;
                info.total_bytes = Some(done.bytes);
                info.complete = true;
                info.path = done.path.to_string_lossy().into_owned();
                self.download_paths.insert(id, info.path.clone());
                if done.cut {
                    note = Some("The page is longer than a picture can be: the first part.".into());
                }
            }
            Some(Err(text)) => {
                info.interrupted = true;
                note = Some(text);
            }
        }
        if info.complete {
            self.record_download(&info);
        }
        if let Some(msg) = bridge::event_to_ui(&engine_api::Event::Download(info)) {
            CefEngine.send_to_ui(&bridge::to_json(&msg));
        }
        if let Some(text) = note {
            download_note(id, text);
        }
    }

    fn picture_done(&mut self, id: u64, view: ViewId, answer: &str) {
        let title = self.tab_titles.get(&view).cloned().unwrap_or_default();
        let answer = answer.to_string();
        // A long page is several megabytes.
        std::thread::spawn(move || {
            let saved = picture::save(&answer, &title, &segdl::default_download_dir());
            on_shell(move |s| s.picture_progress(id, Some(saved)));
        });
    }

    /// Puts a page that was brought up for a screenshot back into hiding.
    fn end_capture(&mut self, id: u64) {
        if let Some(view) = self.shot_hidden.remove(&id)
            && !self.on_screen(view)
        {
            CefEngine.set_visible(view, false);
            CefEngine.set_ghost(view, false);
            CefEngine.set_bounds(view, page_bounds(&CefEngine, self.rail_width));
            CefEngine.focus_ui();
        }
    }

    /// Puts a backup's things back: the settings replace yours, the rest is added to what is here.
    fn restore_backup(&mut self, engine: &mut CefEngine, mut backup: backup::Backup) {
        let mut done = Vec::new();
        if backup.settings.is_object() {
            self.handle(
                engine,
                FromUi::SaveSettings {
                    settings: backup.settings.take(),
                },
            );
            self.handle(engine, FromUi::LoadSettings);
            done.push("settings".to_string());
        }
        let count = |n: usize, one: &str| match n {
            0 => format!("no new {one}s"),
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        let added = self.bookmarks.add(std::mem::take(&mut backup.bookmarks));
        self.send_bookmarks(None);
        match added {
            Ok(n) => done.push(count(n, "bookmark")),
            Err(e) => return backup_done(Err(e)),
        }
        if !backup.notes.is_empty() {
            match self.notes.unpack(&backup.notes, &backup.note_pictures) {
                Ok(n) => done.push(count(n, "note")),
                Err(e) => {
                    let done = done.join(", ");
                    return backup_done(Err(format!("Restored: {done}. The notes were not: {e}")));
                }
            }
            self.send_notes();
        }
        let Some(csv) = backup.passwords else {
            return backup_done(Ok((format!("Restored: {}.", done.join(", ")), None)));
        };
        let path = Self::vault_path();
        self.vault.run(move |v| {
            let imported = v.import_csv(&csv);
            let saved = v.save(&path);
            backup_done(match imported.and_then(|s| saved.map(|()| s)) {
                Ok(s) => {
                    done.push(count(s.added, "password"));
                    Ok((format!("Restored: {}.", done.join(", ")), None))
                }
                Err(e) => Err(format!(
                    "Restored: {}. The passwords were not: {e}",
                    done.join(", ")
                )),
            });
            to_ui(vault_loaded(v));
        });
    }

    /// The size and shade chosen in the reading view, for the next one. From a page's side, so only
    /// these two are read, and `settings::normalize` checks them.
    fn keep_reading_look(&mut self, json: &str) {
        let Ok(look) = serde_json::from_str::<serde_json::Value>(json) else {
            return;
        };
        if self.is_private || !look["size"].is_u64() || !look["light"].is_boolean() {
            return;
        }
        let was = load_settings_or_default(&dirs::config());
        let mut settings = was.clone();
        settings["readingSize"] = look["size"].clone();
        settings["readingLight"] = look["light"].clone();
        let settings = settings::normalize(&settings);
        if settings == was {
            return;
        }
        if let Err(e) = save_settings_atomic(&dirs::config(), &settings) {
            eprintln!("Failed to save settings: {e}");
        }
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::SettingsLoaded { settings }));
    }

    /// The site of `url`, if it has "Forget on close".
    fn forgotten_site(&mut self, url: &str) -> Option<String> {
        let host = history_host(url)?;
        // Nothing to forget in a private window: it keeps nothing.
        if self.is_private || cfg!(test) && self.forgotten.is_none() {
            return None;
        }
        let sites = self
            .forgotten
            .get_or_insert_with(|| CefEngine.forgotten_sites());
        sites
            .iter()
            .find(|s| history::belongs_to(&host, s))
            .cloned()
    }

    /// The tab is gone: what its forgotten sites kept goes too, unless another tab is on them.
    fn forget_after(&mut self, view: ViewId) {
        for (site, place) in self.forget_later.remove(&view).unwrap_or_default() {
            let mut others = self.forget_later.values_mut();
            // Then that tab takes care of this place too.
            match others.find(|places| places.iter().any(|(s, _)| *s == site)) {
                Some(places) => {
                    places.insert((site, place));
                }
                None => CefEngine.forget_data(&site, &[place]),
            }
        }
    }

    fn send_permissions(&mut self) {
        self.forgotten = Some(CefEngine.forgotten_sites());
        self.share_forgotten();
        let items = CefEngine
            .site_permissions()
            .into_iter()
            .map(|p| bridge::SitePermissionRow {
                site: p.site,
                kind: p.kind,
                allowed: p.allowed,
            })
            .collect();
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::SitePermissions { items }));
    }

    fn is_web_tab(&self, view: ViewId) -> bool {
        self.tab_urls
            .get(&view)
            .is_some_and(|u| u.starts_with("http://") || u.starts_with("https://"))
    }

    /// Does one thing the assistant asked for. Always answers `tx` (or drops it, which the
    /// assistant reads as "no answer").
    fn agent_request(
        &mut self,
        engine: &mut CefEngine,
        req: ai::HostRequest,
        tx: tokio::sync::oneshot::Sender<String>,
    ) {
        use ai::HostRequest as R;
        match req {
            R::Script { name, args } => {
                let Some(view) = self.agent_target() else {
                    let _ = tx.send(
                        "No web page is open in this tab. Use new_tab or navigate first.".into(),
                    );
                    return;
                };
                let id = self.next_agent_id();
                let Some(script) = agent_js::script(&name, &args, id) else {
                    let _ = tx.send(format!("Unknown action {name}."));
                    return;
                };
                self.agent_pending.insert(id, (view, tx));
                engine.run_page_script_apart(view, script, 1000);
            }
            R::Where => {
                let at = self.agent_target().and_then(|v| self.tab_urls.get(&v));
                let _ = tx.send(at.cloned().unwrap_or_default());
            }
            R::ListTabs => {
                let mut out = String::new();
                for t in &self.tabs {
                    let url = self.tab_urls.get(&t.view).map(String::as_str).unwrap_or("");
                    let title = self
                        .tab_titles
                        .get(&t.view)
                        .map(String::as_str)
                        .unwrap_or("");
                    let space = ["Home", "Work", "Personal"][t.space.min(2)];
                    out.push_str(&format!(
                        "id {}{} [{}] {} - {}\n",
                        t.view,
                        if Some(t.view) == self.shown {
                            " (shown)"
                        } else {
                            ""
                        },
                        space,
                        title.chars().take(60).collect::<String>(),
                        url.chars().take(100).collect::<String>()
                    ));
                }
                let _ = tx.send(if out.is_empty() {
                    "No tabs.".into()
                } else {
                    out
                });
            }
            R::SwitchTab(id) => {
                if self.contains(id) {
                    self.show(engine, id);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: id }));
                    let _ = tx.send(format!("Switched to tab {id}."));
                } else {
                    let _ = tx.send(format!("There is no tab {id}."));
                }
            }
            R::CloseTab(id) => {
                if self.contains(id) {
                    self.handle(engine, FromUi::Close { view: Some(id) });
                    let _ = tx.send(format!("Closed tab {id}."));
                } else {
                    let _ = tx.send(format!("There is no tab {id}."));
                }
            }
            R::Navigate(url) => match self.agent_target() {
                Some(view) => {
                    engine.navigate(view, &url);
                    let _ = tx.send(format!("Going to {url}."));
                }
                None => {
                    self.handle(
                        engine,
                        FromUi::Open {
                            url: url.clone(),
                            opener: None,
                        },
                    );
                    let _ = tx.send(format!("Opened {url}."));
                }
            },
            R::History(kind) => {
                if let Some(view) = self.agent_target() {
                    match kind.as_str() {
                        "back" => engine.go_back(view),
                        "forward" => engine.go_forward(view),
                        _ => engine.reload(view),
                    }
                    let _ = tx.send(format!("Did {kind}."));
                } else {
                    let _ = tx.send("No web page is open in this tab.".into());
                }
            }
            R::NewTab(url) => {
                self.handle(engine, FromUi::Open { url, opener: None });
                let _ = tx.send(format!(
                    "Opened a new tab (id {}).",
                    self.shown.unwrap_or(0)
                ));
            }
            R::Screenshot { full_page } => {
                let Some(view) = self.agent_target() else {
                    let _ = tx.send("Not done: no web page is open in this tab.".into());
                    return;
                };
                // A small counter is the DevTools message id (the answer does not come through the page).
                self.agent_next += 1;
                let id = self.agent_next & 0x7FFF_FFFF;
                self.agent_pending.insert(id, (view, tx));
                self.start_capture(engine, view, id, full_page);
            }
            R::Confirm(text) => {
                let id = self.next_agent_id();
                self.agent_confirms.insert(id, tx);
                engine.send_to_ui(&bridge::to_json(&ToUi::AgentConfirm { request: id, text }));
            }
        }
    }

    /// What the model can do, and what it sees: worked out off this thread, the server is asked.
    fn ai_about(&self, chat: Option<String>) {
        let settings = load_settings_or_default(&dirs::config());
        let tools = !self.is_private && settings["aiTools"] != false;
        let control = tools && settings["aiControl"] != false;
        let at = self.agent_target().filter(|_| !self.is_private);
        let page = at.is_some();
        let tab = at.filter(|_| control).map(|v| {
            let title = self.tab_titles.get(&v).cloned().unwrap_or_default();
            let site = self.tab_urls.get(&v).map(|u| shields::extract_host(u));
            (title.chars().take(120).collect(), site.unwrap_or_default())
        });
        let servers: Vec<_> = servers::load(&dirs::config())
            .into_iter()
            .filter(|s| tools && s.on && !s.tools.is_empty())
            .collect();
        let saved = chat
            .as_deref()
            .filter(|_| !self.is_private)
            .and_then(|id| chats::get(&profile_dir(), id));
        let (client, config) = (self.ai_client.clone(), self.ai_config.clone());
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let can = match with_key(config) {
                Ok(config) => rt.block_on(client.abilities(&config)),
                Err(_) => ai::Abilities::default(),
            };
            let mut used = ai::tokens(&ai::system_prompt_with(tools, control, None))
                + ai::tokens(&ai::mcp::prompt(&servers));
            let messages = saved.iter().flat_map(|c| &c.messages);
            used += messages
                .map(|m| ai::tokens(&m.for_model()) + 4)
                .sum::<u64>();
            to_ui(ToUi::AiAbout {
                chat,
                can,
                used,
                pieces: saved.as_ref().map(chats::pieces).unwrap_or_default(),
                tab,
                page,
                servers: servers.into_iter().map(|s| s.name).collect(),
            });
        });
    }

    fn shortcuts_now(&self) -> serde_json::Value {
        if self.is_private {
            return serde_json::json!({});
        }
        load_settings_or_default(&dirs::config())
            .get("shortcuts")
            .cloned()
            .unwrap_or_default()
    }

    /// Saves a changed shortcut list (or reports why it can't be), then tells everyone.
    fn finish_shortcut_change(
        &mut self,
        engine: &mut CefEngine,
        result: Result<serde_json::Value, String>,
    ) {
        let shortcuts_value = match result {
            Ok(v) if self.is_private => {
                let _ = v;
                Err("Shortcuts can't be changed in a private window.".to_string())
            }
            other => other,
        };
        let msg = match shortcuts_value {
            Ok(new) => {
                let dir = dirs::config();
                let mut settings = load_settings_or_default(&dir);
                settings["shortcuts"] = new.clone();
                match save_settings_atomic(&dir, &settings) {
                    Ok(()) => {
                        self.publish_shortcuts(&settings, engine);
                        ToUi::ShortcutResult {
                            ok: true,
                            message: String::new(),
                            shortcuts: new,
                        }
                    }
                    Err(e) => ToUi::ShortcutResult {
                        ok: false,
                        message: format!("Couldn't save: {e}"),
                        shortcuts: self.shortcuts_now(),
                    },
                }
            }
            Err(message) => ToUi::ShortcutResult {
                ok: false,
                message,
                shortcuts: self.shortcuts_now(),
            },
        };
        engine.send_to_ui(&bridge::to_json(&msg));
    }

    /// Tell the engine (page windows) and the UI (our window) the current shortcuts.
    fn publish_shortcuts(&self, settings: &serde_json::Value, engine: &mut CefEngine) {
        let custom = settings.get("shortcuts").cloned().unwrap_or_default();
        engine.set_key_bindings(
            shortcuts::bindings(&custom)
                .into_iter()
                .chain(shortcuts::tab_keys(&custom))
                .filter_map(|(command, c)| {
                    Some(engine_cef::KeyBinding {
                        ctrl: c.ctrl,
                        shift: c.shift,
                        alt: c.alt,
                        vk: shortcuts::vk_of(&c.key)?,
                        command,
                    })
                })
                .chain(
                    shortcuts::unbound_defaults(&custom)
                        .into_iter()
                        .filter_map(|c| {
                            Some(engine_cef::KeyBinding {
                                ctrl: c.ctrl,
                                shift: c.shift,
                                alt: c.alt,
                                vk: shortcuts::vk_of(&c.key)?,
                                // no command: the key does nothing (Chromium's own reload etc. is blocked)
                                command: String::new(),
                            })
                        }),
                )
                .collect(),
        );
        engine.send_to_ui(&bridge::to_json(&ToUi::Shortcuts {
            commands: shortcuts::table(&custom),
        }));
    }

    fn is_restore_pending(&self, view: ViewId) -> bool {
        self.held.contains(&view)
            || self
                .tabs
                .iter()
                .any(|t| t.view == view && t.restore_pending)
    }

    /// A view for a web page. While extensions are being started it stays empty until
    /// `load_held` (Q-71).
    fn create_page(&mut self, engine: &mut CefEngine, url: &str) -> ViewId {
        if self.starting.is_empty() || url.is_empty() || url.starts_with("about:") {
            return engine.create_view(url);
        }
        let view = engine.create_view("");
        self.held.push(view);
        view
    }

    /// The extensions have answered, or took too long: the pages that waited load now.
    fn load_held(&mut self, engine: &mut CefEngine) {
        self.starting.clear();
        for view in std::mem::take(&mut self.held) {
            if let Some(url) = self.tab_urls.get(&view).filter(|_| self.contains(view)) {
                engine.navigate(view, url);
            }
        }
    }

    fn is_sleeping(&self, view: ViewId) -> bool {
        self.tabs.iter().any(|t| t.view == view && t.sleeping)
    }

    fn contains(&self, view: ViewId) -> bool {
        self.tabs.iter().any(|t| t.view == view)
    }

    /// The site just got "Forget on close" (`on`), or lost it: what was written down about it goes
    /// at once, and its open tabs are remembered for later.
    fn forget_from_now(&mut self, url: &str, on: bool) {
        if !on {
            let still = self.forgotten.clone().unwrap_or_default();
            for places in self.forget_later.values_mut() {
                places.retain(|(site, _)| still.contains(site));
            }
            self.persist_session();
            return;
        }
        let Some(site) = self.forgotten_site(url) else {
            return;
        };
        if let Some(h) = &self.history
            && let Err(e) = h.forget_site(&site)
        {
            eprintln!("Could not forget the visits: {e}");
        }
        self.closed_tabs
            .retain(|c| !history_host(&c.url).is_some_and(|h| history::belongs_to(&h, &site)));
        for (view, url) in self.tab_urls.clone() {
            self.note_forgotten(view, &url);
        }
        self.persist_session();
    }

    /// Remembers that the tab is on a site to be forgotten. True: write nothing down about it.
    fn note_forgotten(&mut self, view: ViewId, url: &str) -> bool {
        let Some(site) = self.forgotten_site(url) else {
            return false;
        };
        privacy::forget_when_closed(&site);
        self.tab_visit_id.remove(&view);
        if let Some(place) = engine_cef::origin_of(url) {
            let places = self.forget_later.entry(view).or_default();
            places.insert((site, place));
        }
        true
    }

    fn close_tab(&mut self, view: ViewId) -> Option<ClosedTabRecord> {
        let closing = self.tabs.iter().find(|t| t.view == view);
        let parent_opener = closing.and_then(|t| t.opener);
        // In the trail a branch goes on without the tab between. A free star is joined only to what
        // was really opened from it, or what it was opened from (G5).
        let is_free = |v| self.tabs.iter().any(|t| t.view == v && t.free());
        let heir = parent_opener.filter(|p| !is_free(view) && !is_free(*p));
        self.tabs.retain(|t| t.view != view);
        for tab in &mut self.tabs {
            if tab.opener == Some(view) {
                tab.opener = if tab.free() { None } else { heir };
            }
        }
        self.tab_visit_id.remove(&view);
        self.last_recorded.remove(&view);
        if self.shown == Some(view) {
            self.shown = None;
        }
        self.drop_panel_of_tab(view);

        if self.is_private || self.quitting {
            return None;
        }

        let url = self.tab_urls.remove(&view).unwrap_or_default();
        let title = self.tab_titles.remove(&view).unwrap_or_default();
        self.tab_icons.remove(&view);
        if url.is_empty()
            || url.starts_with("constellations://")
            || url.starts_with("odyssey-ui://")
        {
            self.forget_after(view);
            return None;
        }
        let forgotten = self.forgotten_site(&url).is_some();
        self.forget_after(view);
        if forgotten {
            self.persist_session();
            return None;
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let host = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(&url)
            .split(['/', ':', '?', '#'])
            .next()
            .unwrap_or(&url)
            .to_string();

        let id = self.next_closed_id;
        self.next_closed_id += 1;

        let record = ClosedTabRecord {
            id,
            view,
            url,
            title: if title.is_empty() {
                host.clone()
            } else {
                title
            },
            host,
            closed_at: now,
            opener: parent_opener,
        };

        self.closed_tabs.push_front(record.clone());
        // 24 hour expiry (86,400 seconds)
        self.closed_tabs.retain(|c| now - c.closed_at < 86400);

        self.persist_session();
        Some(record)
    }

    /// Whether closing this tab only lets its page go: it is pinned, and has a page to come back to.
    fn keeps_its_place(&self, view: ViewId) -> bool {
        !self.quitting
            && self.tabs.iter().any(|t| t.view == view && t.pinned)
            && self
                .tab_urls
                .get(&view)
                .is_some_and(|u| !u.is_empty() && u != "about:blank")
    }

    /// A pinned tab was closed (Q-46): `new`, an empty view, takes its place and loads when chosen.
    fn put_pinned_away(&mut self, view: ViewId, new: ViewId) -> Option<ToUi> {
        let at = self.tabs.iter().position(|t| t.view == view)?;
        let (opener, space) = (self.tabs[at].opener, self.tabs[at].space);
        let mut tab = Tab::with_details(new, opener, space, true);
        tab.place = self.tabs[at].place;
        tab.sleeping = true;
        tab.restore_pending = true;
        self.tabs[at] = tab;
        for tab in &mut self.tabs {
            if tab.opener == Some(view) {
                tab.opener = Some(new);
            }
        }
        let url = self.tab_urls.remove(&view).unwrap_or_default();
        let title = self.tab_titles.remove(&view).unwrap_or_default();
        let icon = self.tab_icons.remove(&view);
        self.tab_urls.insert(new, url.clone());
        self.tab_titles.insert(new, title.clone());
        if let Some(icon) = &icon {
            self.tab_icons.insert(new, icon.clone());
        }
        self.tab_visit_id.remove(&view);
        self.last_recorded.remove(&view);
        if self.shown == Some(view) {
            self.shown = None;
        }
        self.drop_panel_of_tab(view);
        self.forget_after(view);
        self.persist_session();
        Some(ToUi::PinnedPutAway {
            old: view,
            view: new,
            at,
            url,
            title,
            icon,
            space,
        })
    }

    fn relight_closed_tab(&mut self, id: u64) -> Option<(String, Option<ViewId>)> {
        self.expire_closed();
        let pos = self.closed_tabs.iter().position(|c| c.id == id)?;
        let record = self.closed_tabs.remove(pos)?;
        Some((record.url, record.opener))
    }

    fn relight_last_closed(&mut self) -> Option<(String, Option<ViewId>)> {
        self.expire_closed();
        let record = self.closed_tabs.pop_front()?;
        Some((record.url, record.opener))
    }

    fn expire_closed(&mut self) {
        let now = unix_now();
        self.closed_tabs.retain(|c| now - c.closed_at < 86400);
    }

    /// Closed tabs saved in the last session (those under 24 hours old).
    /// A fresh start ends on an empty tab with the address bar ready. An empty tab left from last
    /// time is used again, so they do not pile up start after start.
    fn open_start_tab(&mut self, engine: &mut CefEngine) {
        let blank = |url: Option<&String>| url.is_none_or(|u| u.is_empty() || u == "about:blank");
        let left = self
            .tabs
            .iter()
            .find(|t| {
                t.space == self.active_space && !t.free() && blank(self.tab_urls.get(&t.view))
            })
            .map(|t| t.view);
        let view = left.unwrap_or_else(|| {
            let view = engine.create_view("");
            self.tabs
                .push(Tab::with_details(view, None, self.active_space, false));
            view
        });
        self.tab_urls.remove(&view);
        self.tab_titles.remove(&view);
        self.show(engine, view);
        self.focus_address_on_load = true;
    }

    fn restore_closed(&mut self, saved: &[SavedClosed]) {
        let now = unix_now();
        for c in saved.iter().filter(|c| now - c.closed_at < 86400) {
            let id = self.next_closed_id;
            self.next_closed_id += 1;
            self.closed_tabs.push_back(ClosedTabRecord {
                id,
                view: 0,
                url: c.url.clone(),
                title: c.title.clone(),
                host: c.host.clone(),
                closed_at: c.closed_at,
                opener: None,
            });
        }
    }

    fn closed_tab_infos(&self) -> Vec<bridge::ClosedTabInfo> {
        let now = unix_now();
        self.closed_tabs
            .iter()
            .filter(|c| now - c.closed_at < 86400)
            .map(|c| {
                let secs = (now - c.closed_at).max(0);
                let closed_ago = if secs < 60 {
                    "Closed just now".to_string()
                } else if secs < 3600 {
                    format!("Closed {} minutes ago", secs / 60)
                } else {
                    format!("Closed {} hours ago", secs / 3600)
                };
                bridge::ClosedTabInfo {
                    id: c.id,
                    title: c.title.clone(),
                    url: c.url.clone(),
                    host: c.host.clone(),
                    closed_ago,
                }
            })
            .collect()
    }

    /// Marks the session changed and writes it at most about once a second; `flush_session`
    /// (called by a timer) writes what is still pending.
    fn persist_session(&self) {
        if self.is_private {
            return;
        }
        if self.quitting {
            return;
        }
        self.persist_dirty.set(true);
        let due = self
            .last_persist
            .get()
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
        if due {
            self.flush_session();
        }
    }

    fn flush_session(&self) {
        if self.is_private || !self.persist_dirty.get() {
            return;
        }
        self.persist_dirty.set(false);
        self.last_persist.set(Some(std::time::Instant::now()));
        let session = self.to_session_data();
        self.share_open_tabs(&session);
        let dir = profile_dir();
        if let Err(e) = save_session_atomic(&dir, &session) {
            eprintln!("Failed to persist session: {e}");
        }
    }

    fn to_session_data(&self) -> SessionData {
        let forgotten = |view: &ViewId| {
            let host = self.tab_urls.get(view).and_then(|u| history_host(u));
            let sites = self.forgotten.iter().flatten();
            host.is_some_and(|h| sites.into_iter().any(|s| history::belongs_to(&h, s)))
        };
        let kept: Vec<&Tab> = self.tabs.iter().filter(|t| !forgotten(&t.view)).collect();
        let tabs = kept
            .iter()
            .map(|t| {
                let url = self.tab_urls.get(&t.view).cloned().unwrap_or_default();
                let title = self.tab_titles.get(&t.view).cloned().unwrap_or_default();
                let opener_index = t
                    .opener
                    .and_then(|op| kept.iter().position(|other| other.view == op));
                SavedTab {
                    icon: self.tab_icons.get(&t.view).cloned(),
                    url,
                    title,
                    opener_index,
                    space: t.space,
                    pinned: t.pinned,
                    app: t.app.clone(),
                    place: t.place,
                }
            })
            .collect();

        let active_tab_index = self
            .shown
            .and_then(|v| kept.iter().position(|t| t.view == v));

        let now = unix_now();
        let closed = self
            .closed_tabs
            .iter()
            .filter(|c| now - c.closed_at < 86400)
            .map(|c| SavedClosed {
                url: c.url.clone(),
                title: c.title.clone(),
                host: c.host.clone(),
                closed_at: c.closed_at,
            })
            .collect();
        SessionData {
            tabs,
            active_tab_index,
            rail_width: self.rail_width,
            active_space: self.active_space,
            closed,
        }
    }

    /// The space a tab belongs to (0 when unknown).
    fn space_of(&self, view: ViewId) -> usize {
        self.tabs
            .iter()
            .find(|t| t.view == view)
            .map_or(self.active_space, |t| t.space)
    }

    fn switch_space_state(&mut self, space: usize) -> Option<ViewId> {
        let space = space.min(2);
        self.active_space = space;
        let current_in_space = self
            .shown
            .and_then(|v| self.tabs.iter().find(|t| t.view == v))
            .map(|t| t.space == space)
            .unwrap_or(false);
        if !current_in_space {
            let remembered = self.space_last[space]
                .filter(|v| self.tabs.iter().any(|t| t.view == *v && t.space == space));
            let target =
                remembered.or_else(|| self.tabs.iter().find(|t| t.space == space).map(|t| t.view));
            if target.is_some() {
                self.shown = target;
            }
            return target;
        }
        None
    }

    fn switch_space(&mut self, engine: &mut CefEngine, space: usize) {
        let before = self.shown;
        if let Some(target) = self.switch_space_state(space) {
            // show() hides the page that was showing, so put it back first (the state step moved it).
            self.shown = before;
            self.show(engine, target);
            engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: target }));
        } else if !self.tabs.iter().any(|t| t.space == self.active_space) {
            // An empty space opens with a new tab, so the page of the space you left is not left showing.
            self.handle(
                engine,
                FromUi::Open {
                    url: String::new(),
                    opener: None,
                },
            );
        }
        self.persist_session();
        engine.send_to_ui(&bridge::to_json(&ToUi::SpaceChanged {
            space: self.active_space,
        }));
    }

    /// A shortcut of the rail (Mail, Calendar, ...). Its tab belongs to its star and not to the
    /// trail (G5). The star is what stays, so closing the tab closes it.
    fn open_pinned_site(&mut self, engine: &mut CefEngine, name: &str) {
        let settings = if self.is_private {
            default_settings()
        } else {
            load_settings_or_default(&dirs::config())
        };
        let url = rail::address(name, &settings);
        let url = url.as_str();
        let here = |t: &&Tab| t.space == self.active_space;
        let existing = self
            .tabs
            .iter()
            .filter(here)
            .find(|t| t.app == name)
            .or_else(|| {
                self.tabs
                    .iter()
                    .filter(here)
                    .find(|t| self.tab_urls.get(&t.view).map(|u| u.as_str()) == Some(url))
            })
            .map(|t| t.view);
        if let Some(view) = existing {
            self.belongs_to(engine, view, name);
            self.show(engine, view);
            engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view }));
        } else {
            let view = engine.create_view(url);
            self.tabs
                .push(Tab::with_details(view, None, self.active_space, false));
            self.show(engine, view);
            self.on_url_changed(view, url);
            engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
                view,
                space: self.space_of(view),
                opener: None,
                url: Some(url.to_string()),
            }));
            self.belongs_to(engine, view, name);
        }
        self.persist_session();
    }

    fn on_icon_changed(&mut self, view: ViewId, icon: Option<&str>) {
        match icon.filter(|i| usable_icon(i)) {
            Some(icon) => self.tab_icons.insert(view, icon.to_string()),
            None => self.tab_icons.remove(&view),
        };
        self.persist_session();
    }

    /// The tab is the one of this shortcut from now on. A pinned tab stays what it is.
    fn belongs_to(&mut self, engine: &mut CefEngine, view: ViewId, app: &str) {
        let tab = self.tabs.iter_mut().find(|t| t.view == view && !t.pinned);
        if let Some(tab) = tab.filter(|t| t.app != app) {
            tab.app = app.to_string();
            engine.send_to_ui(&bridge::to_json(&ToUi::App {
                view,
                app: app.to_string(),
            }));
        }
    }

    /// Somebody typed another site into the tab of a shortcut: it is an ordinary tab of the trail
    /// now. Going there by a link (signing in, say) changes nothing.
    fn leaves_its_app(&mut self, engine: &mut CefEngine, view: ViewId, url: &str) {
        let site = |u: &str| shields::site_of(&shields::extract_host(u));
        let same = self
            .tab_urls
            .get(&view)
            .is_some_and(|u| site(u) == site(url));
        if !same
            && self
                .tabs
                .iter()
                .any(|t| t.view == view && !t.app.is_empty())
        {
            self.belongs_to(engine, view, "");
        }
    }

    /// The first free place for a pinned tab's star, after those of the shortcuts.
    fn free_place(&self, space: usize) -> u16 {
        let taken = |p| {
            let mut pins = self.tabs.iter().filter(|t| t.pinned && t.space == space);
            pins.any(|t| t.place == Some(p))
        };
        (SHORTCUTS..MOST_PLACES).find(|p| !taken(*p)).unwrap_or(0)
    }

    /// Pinned tabs come first, in the order they had. Each has its own star beside the trail.
    fn pin_tab(&mut self, engine: &mut CefEngine, view: ViewId, pinned: bool) {
        let place = pinned.then(|| self.free_place(self.space_of(view)));
        let Some(tab) = self.tabs.iter_mut().find(|t| t.view == view) else {
            return;
        };
        if tab.pinned != pinned {
            tab.place = place;
        }
        tab.pinned = pinned;
        tab.app = String::new();
        let place = tab.place;
        self.tabs.sort_by_key(|t| !t.pinned);
        engine.send_to_ui(&bridge::to_json(&ToUi::App {
            view,
            app: String::new(),
        }));
        engine.send_to_ui(&bridge::to_json(&ToUi::Pinned {
            view,
            pinned,
            place,
        }));
        self.persist_session();
    }

    fn on_url_changed(&mut self, view: ViewId, url: &str) {
        if self.is_sleeping(view) || (self.is_restore_pending(view) && url.starts_with("about:")) {
            // The engine loads about:blank to free memory; the real URL stays ours.
            return;
        }
        if url.starts_with("about:")
            && self
                .tab_urls
                .get(&view)
                .is_some_and(|u| u.starts_with("constellations://"))
        {
            // The blank page behind an internal page; the tab's address stays constellations://.
            return;
        }
        let was = self.tab_urls.get(&view);
        if let Some(again) = was.and_then(|was| search_again(was, url))
            && self
                .reopened
                .remove(&view)
                .is_some_and(|until| Instant::now() < until)
        {
            self.tab_urls.insert(view, again.clone());
            CefEngine.navigate(view, &again);
            return;
        }
        if let Some(name) = url.strip_prefix("constellations://") {
            let title = internal_page_title(name);
            self.tab_titles.insert(view, title.clone());
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::Title { view, title }));
        }
        if !url.is_empty() {
            self.tab_urls.insert(view, url.to_string());
            CefEngine.send_to_ui(&bridge::to_json(&ToUi::Url {
                view,
                url: url.to_string(),
            }));
        }
        if ((url.is_empty() || url.starts_with("about:")) && !self.opened_by_page(view))
            || url.starts_with("constellations://")
            || url.starts_with("odyssey-ui://")
        {
            // One of ours is drawn by our own window, over the whole page area.
            if self.partner(view).is_some() {
                self.end_split(&mut CefEngine);
            }
            if self.shown == Some(view) {
                engine_api::Engine::set_visible(&mut CefEngine, view, false);
            }
            return;
        }
        if self.on_screen(view) {
            engine_api::Engine::set_bounds(
                &mut CefEngine,
                view,
                page_bounds(&CefEngine, self.rail_width),
            );
            engine_api::Engine::set_visible(&mut CefEngine, view, true);
        }
        if self.is_private {
            return;
        }
        if self.last_recorded.get(&view).map(String::as_str) == Some(url) {
            return;
        }
        self.last_recorded.insert(view, url.to_string());
        if self.note_forgotten(view, url) {
            self.persist_session();
            return;
        }
        let opener_visit_id = self
            .tabs
            .iter()
            .find(|t| t.view == view)
            .and_then(|t| t.opener)
            .and_then(|op| self.tab_visit_id.get(&op).copied());
        if let Some(h) = &self.history {
            match h.record(url, "", opener_visit_id) {
                Ok(id) => {
                    self.tab_visit_id.insert(view, id);
                }
                Err(e) => eprintln!("Failed to record history visit: {e}"),
            }
        }
        self.persist_session();
    }

    fn on_title_changed(&mut self, view: ViewId, title: &str) {
        if self.is_sleeping(view) || self.is_restore_pending(view) {
            return;
        }
        self.tab_titles.insert(view, title.to_string());
        if self.is_private {
            return;
        }
        let visit_id = match self.tab_visit_id.get(&view).copied() {
            Some(id) => id,
            None => return,
        };
        if let Some(h) = &self.history {
            let _ = h.update_title(visit_id, title);
        }
        self.persist_session();
    }

    /// The tab that is side by side with `view`.
    fn partner(&self, view: ViewId) -> Option<ViewId> {
        self.split.and_then(|(left, right, _)| match view {
            v if v == left => Some(right),
            v if v == right => Some(left),
            _ => None,
        })
    }

    /// The tab that is shown, or the one beside it.
    fn on_screen(&self, view: ViewId) -> bool {
        self.shown
            .is_some_and(|s| s == view || self.partner(s) == Some(view))
    }

    fn set_split(&mut self, engine: &mut CefEngine, split: Option<(ViewId, ViewId, f32)>) {
        self.split = split;
        engine.set_split(split);
        let (left, right, at) = split.unwrap_or_default();
        engine.send_to_ui(&bridge::to_json(&ToUi::SplitChanged { left, right, at }));
    }

    /// Whether a tab is a page of its own window, so that it can be beside another.
    fn can_split(&self, view: ViewId) -> bool {
        self.contains(view)
            && self
                .tab_urls
                .get(&view)
                .is_some_and(|u| u.starts_with("http") || u.starts_with("file:"))
    }

    /// Shows `view` on the right of the tab that is shown (or in place of the one beside it).
    fn put_beside(&mut self, engine: &mut CefEngine, view: ViewId) {
        let Some(shown) = self.shown.filter(|s| *s != view) else {
            return;
        };
        if !self.can_split(view) || !self.can_split(shown) {
            return;
        }
        let split = match self.split {
            Some((left, right, at)) if left == shown || right == shown => {
                let old = if left == shown { right } else { left };
                if old != view {
                    engine.set_visible(old, false);
                }
                if left == shown {
                    (shown, view, at)
                } else {
                    (view, shown, at)
                }
            }
            _ => (shown, view, 0.5),
        };
        self.set_split(engine, Some(split));
        self.bring_up_beside(engine, view);
        self.show(engine, shown);
        // The new page's window took the keyboard; the page you were on keeps it.
        engine.after(700, move || {
            SHELL_REF.with(|r| {
                if let Some(sh) = r.borrow().as_ref()
                    && let Ok(s) = sh.try_borrow()
                    && s.shown == Some(shown)
                    && s.partner(shown) == Some(view)
                {
                    CefEngine.focus_page(shown);
                }
            });
        });
    }

    /// One page again: the one you are on.
    fn end_split(&mut self, engine: &mut CefEngine) {
        let other = self.shown.and_then(|v| self.partner(v));
        self.set_split(engine, None);
        if let Some(other) = other {
            engine.set_visible(other, false);
        }
    }

    fn show(&mut self, engine: &mut CefEngine, view: ViewId) {
        if !self.contains(view) {
            return;
        }
        let beside = self.partner(view);
        if let Some(old) = self.shown {
            for gone in [Some(old), self.partner(old)].into_iter().flatten() {
                if gone != view && Some(gone) != beside {
                    engine.set_visible(gone, false);
                }
            }
        }
        if let Some(beside) = beside
            && !self.on_screen(view)
        {
            self.bring_up_beside(engine, beside);
        }
        self.bring_up(engine, view);
        self.now_on(view);
    }

    /// `view` is the page you are on from here. Touches no window.
    fn now_on(&mut self, view: ViewId) {
        self.shown = Some(view);
        if self.is_web_tab(view) {
            self.last_web = Some(view);
        }
        self.sync_side_panel(&mut CefEngine);
        self.tell_side_panel();
        if let Some(sp) = self.tabs.iter().find(|t| t.view == view).map(|t| t.space) {
            self.space_last[sp.min(2)] = Some(view);
        }
        self.persist_session();
    }

    /// Showing a window can give it the keyboard, which is then not you choosing that page.
    fn bring_up_beside(&mut self, engine: &mut CefEngine, view: ViewId) {
        self.split_settles =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(600));
        self.bring_up(engine, view);
    }

    /// Loads or wakes the tab if needed, and shows its page where it belongs.
    fn bring_up(&mut self, engine: &mut CefEngine, view: ViewId) {
        let pending_url = self
            .tabs
            .iter_mut()
            .find(|t| t.view == view && t.restore_pending)
            .map(|t| {
                t.restore_pending = false;
                t.view
            })
            .and_then(|v| self.tab_urls.get(&v).cloned())
            .filter(|u| {
                u.starts_with("http://") || u.starts_with("https://") || u.starts_with("file:")
            });
        if let Some(url) = pending_url {
            self.reopened.insert(view, Instant::now() + REOPENED);
            if self.starting.is_empty() {
                engine.navigate(view, &url);
            } else if !self.held.contains(&view) {
                self.held.push(view);
            }
        }
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.view == view) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            tab.last_active = now;
            if tab.sleeping {
                tab.sleeping = false;
                self.reopened.insert(view, Instant::now() + REOPENED);
                engine.wake(view);
                engine.send_to_ui(&bridge::to_json(&ToUi::TabSleeping {
                    view,
                    sleeping: false,
                }));
            }
        }
        // Switching to a page while it is being screenshotted: it has to be seen again.
        if self.shot_hidden.values().any(|v| *v == view) {
            engine.set_ghost(view, false);
        }
        let url = self
            .tab_urls
            .get(&view)
            .map(|s| s.as_str())
            .unwrap_or_default();
        if ((url.is_empty() || url == "about:blank") && !self.opened_by_page(view))
            || url.starts_with("constellations://")
            || url.starts_with("odyssey-ui://")
        {
            engine.set_visible(view, false);
        } else {
            engine.set_bounds(view, page_bounds(engine, self.rail_width));
            engine.set_visible(view, true);
        }
    }

    /// Every few seconds: the battery, tab sleeping and the memory limit (N-10).
    fn performance_tick(&mut self, engine: &mut CefEngine) {
        let settings = if self.is_private {
            default_settings()
        } else {
            load_settings_or_default(&dirs::config())
        };
        let saving = battery_saver_on(&settings);
        if saving != self.saving_power {
            self.saving_power = saving;
            self.send_performance(false);
        }
        if let Some(secs) = sleep_after_secs(&settings, saving) {
            self.check_tab_sleeping(engine, secs);
        }
        let limit_mb = settings["memoryLimit"].as_u64().unwrap_or(0);
        if limit_mb > 0
            && performance::memory_in_use().is_some_and(|(bytes, _)| bytes > limit_mb * 1024 * 1024)
        {
            // One at a time: the memory needs a moment to come back.
            self.sleep_longest_unused(engine);
        }
    }

    fn send_performance(&self, with_memory: bool) {
        let memory = with_memory.then(performance::memory_in_use).flatten();
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::Performance {
            saving: self.saving_power,
            on_battery: performance::on_battery(),
            memory_mb: memory.map(|(bytes, _)| bytes / (1024 * 1024)),
            processes: memory.map(|(_, n)| n),
            cores: performance::cores(),
            cores_total: performance::total_cores(),
        }));
    }

    /// Edge cases §9: never the tab on screen, a pinned one, one playing audio, with typed text or
    /// with a download in progress, or one already asleep.
    fn may_sleep(&self, tab: &Tab, downloading: &[ViewId]) -> bool {
        !(self.on_screen(tab.view)
            || tab.pinned
            || tab.has_audio
            || !tab.captures.is_empty()
            || tab.has_form_input
            || downloading.contains(&tab.view)
            || self.waits_for_a_popup(tab.view)
            || self.tab_panels.contains_key(&tab.view)
            || tab.sleeping)
    }

    fn downloading_views(&self) -> Vec<ViewId> {
        self.active_downloads.values().flatten().copied().collect()
    }

    /// Over the memory limit: the tab not looked at for the longest goes to sleep.
    fn sleep_longest_unused(&mut self, engine: &mut CefEngine) {
        let downloading = self.downloading_views();
        let view = self
            .tabs
            .iter()
            .filter(|t| self.may_sleep(t, &downloading) && !t.restore_pending)
            .filter(|t| {
                self.tab_urls
                    .get(&t.view)
                    .is_some_and(|u| u.starts_with("http") || u.starts_with("file:"))
            })
            .min_by_key(|t| t.last_active)
            .map(|t| t.view);
        if let Some(view) = view {
            self.put_to_sleep(engine, view);
        }
    }

    fn put_to_sleep(&mut self, engine: &mut CefEngine, view: ViewId) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.view == view) {
            tab.sleeping = true;
            engine.sleep(view);
            engine.send_to_ui(&bridge::to_json(&ToUi::TabSleeping {
                view,
                sleeping: true,
            }));
        }
    }

    fn check_tab_sleeping(&mut self, engine: &mut CefEngine, timeout_secs: i64) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let downloading = self.downloading_views();
        let idle: Vec<ViewId> = self
            .tabs
            .iter()
            .filter(|t| self.may_sleep(t, &downloading) && now - t.last_active >= timeout_secs)
            .map(|t| t.view)
            .collect();
        for view in idle {
            self.put_to_sleep(engine, view);
        }
    }

    /// Creates a tab. A background tab is created without being shown.
    fn open_tab(
        &mut self,
        engine: &mut CefEngine,
        url: &str,
        opener: Option<ViewId>,
        background: bool,
    ) {
        let view = self.create_page(
            engine,
            if url.starts_with("constellations://") {
                ""
            } else {
                url
            },
        );
        self.tabs
            .push(Tab::with_details(view, opener, self.active_space, false));
        if let Some(panel) = self.panel_for_next_tab.take() {
            self.tab_panels.insert(view, panel);
        }
        if !url.is_empty() {
            self.tab_urls.insert(view, url.to_string());
        }
        engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
            view,
            space: self.space_of(view),
            opener,
            url: (!url.is_empty()).then(|| url.to_string()),
        }));
        if background {
            engine.set_visible(view, false);
            // To our interface the newest tab is the one in front, unless it is told otherwise.
            if let Some(view) = self.shown {
                engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view }));
            }
        } else {
            self.show(engine, view);
            engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view }));
        }
        if !url.is_empty() {
            self.on_url_changed(view, url);
        }
        self.persist_session();
    }

    /// A window a page opened (`view`, already loading) joins the Trail as its opener's branch.
    fn adopt_tab(
        &mut self,
        engine: &mut CefEngine,
        view: ViewId,
        url: &str,
        opener: ViewId,
        kind: engine_api::NewWindowKind,
    ) {
        // The opener can be something that is not a tab (a side panel, an extension's popup).
        let opener = self.contains(opener).then_some(opener);
        let mut tab = Tab::with_details(view, opener, self.active_space, false);
        tab.from_page = true;
        tab.popup = kind == engine_api::NewWindowKind::Popup;
        self.tabs.push(tab);
        if !url.is_empty() {
            self.tab_urls.insert(view, url.to_string());
        }
        engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
            view,
            space: self.space_of(view),
            opener,
            url: (!url.is_empty()).then(|| url.to_string()),
        }));
        if kind == engine_api::NewWindowKind::BackgroundTab {
            engine.set_visible(view, false);
        } else {
            self.show(engine, view);
            engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view }));
            engine.focus_page(view);
        }
        if !url.is_empty() {
            self.on_url_changed(view, url);
        }
        self.persist_session();
    }

    /// Whether a page opened this tab. Its blank page is then a page in its own right (a script
    /// writes into it, or sends it on), not the backdrop of one of ours.
    fn opened_by_page(&self, view: ViewId) -> bool {
        self.tabs.iter().any(|t| t.view == view && t.from_page)
    }

    /// Whether a pop-up this tab opened is still open.
    fn waits_for_a_popup(&self, view: ViewId) -> bool {
        self.tabs.iter().any(|t| t.popup && t.opener == Some(view))
    }

    fn handle(&mut self, engine: &mut CefEngine, message: FromUi) {
        let known = |s: &Shell, v: ViewId| s.contains(v);
        match message {
            FromUi::Open { url, opener } => {
                // Internal pages are single: reuse the open one instead of adding another.
                if url.starts_with("constellations://") {
                    let existing = self
                        .tabs
                        .iter()
                        .find(|t| {
                            self.tab_urls.get(&t.view).map(String::as_str) == Some(url.as_str())
                        })
                        .map(|t| t.view);
                    if let Some(v) = existing {
                        self.show(engine, v);
                        engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: v }));
                        return;
                    }
                }
                let view = self.create_page(
                    engine,
                    if url.starts_with("constellations://") {
                        ""
                    } else {
                        &url
                    },
                );
                self.tabs
                    .push(Tab::with_details(view, opener, self.active_space, false));
                if !url.is_empty() {
                    self.tab_urls.insert(view, url.clone());
                }
                self.show(engine, view);
                engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
                    view,
                    space: self.space_of(view),
                    opener,
                    url: if url.is_empty() {
                        None
                    } else {
                        Some(url.clone())
                    },
                }));
                if !url.is_empty() {
                    self.on_url_changed(view, &url);
                } else {
                    // A new empty tab: the address bar is ready to type in.
                    engine.focus_ui();
                    engine.send_to_ui(&bridge::to_json(&ToUi::HelmFocus));
                }
            }
            FromUi::Navigate { view, url } => {
                let target = view.or(self.shown);
                if let Some(v) = target {
                    if known(self, v) {
                        self.leaves_its_app(engine, v, &url);
                        if !url.is_empty() {
                            self.tab_urls.insert(v, url.clone());
                        }
                        if url.starts_with("constellations://")
                            || url.starts_with("about:")
                            || url.is_empty()
                        {
                            // Replace the page so it stops running (audio, timers).
                            self.held.retain(|h| *h != v);
                            engine.navigate(v, "about:blank");
                            engine.set_visible(v, false);
                            self.on_url_changed(v, &url);
                        } else {
                            if self.starting.is_empty() {
                                engine.navigate(v, &url);
                            } else if !self.held.contains(&v) {
                                self.held.push(v);
                            }
                            self.show(engine, v);
                            self.on_url_changed(v, &url);
                        }
                    }
                } else if !url.is_empty() {
                    let new_view = self.create_page(engine, &url);
                    self.tabs
                        .push(Tab::with_details(new_view, None, self.active_space, false));
                    self.tab_urls.insert(new_view, url.clone());
                    self.show(engine, new_view);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
                        view: new_view,
                        space: self.space_of(new_view),
                        opener: None,
                        url: Some(url.clone()),
                    }));
                    self.on_url_changed(new_view, &url);
                }
            }
            FromUi::Back { view } => {
                if let Some(v) = view.or(self.shown).filter(|&v| known(self, v)) {
                    engine.go_back(v);
                }
            }
            FromUi::Forward { view } => {
                if let Some(v) = view.or(self.shown).filter(|&v| known(self, v)) {
                    engine.go_forward(v);
                }
            }
            FromUi::Reload { view } => {
                if let Some(v) = view.or(self.shown).filter(|&v| known(self, v)) {
                    engine.reload(v);
                }
            }
            FromUi::Stop { view } => {
                if let Some(v) = view.or(self.shown).filter(|&v| known(self, v)) {
                    engine.stop(v);
                }
            }
            FromUi::Show { view } => {
                let target = view.or(self.shown);
                if let Some(v) = target
                    && known(self, v)
                {
                    self.show(engine, v);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: v }));
                    // Its window may be in front without its page having the keyboard: no shortcut
                    // would arrive anywhere then.
                    engine.focus_page_soon(v);
                    // A tab found by searching can be in another space: go there with it.
                    if let Some(t) = self.tabs.iter().find(|t| t.view == v)
                        && t.space != self.active_space
                    {
                        self.active_space = t.space;
                        engine.send_to_ui(&bridge::to_json(&ToUi::SpaceChanged {
                            space: self.active_space,
                        }));
                    }
                }
            }
            FromUi::DuplicateTab { view } => {
                if let Some(url) = self.tab_urls.get(&view).cloned().filter(|u| !u.is_empty()) {
                    self.handle(
                        engine,
                        FromUi::Open {
                            url,
                            opener: Some(view),
                        },
                    );
                }
            }
            FromUi::LiveDo {
                view,
                press,
                frame,
                by,
            } => {
                if self.contains(view) {
                    engine.tell_live(view, &live::word(press, &frame, by));
                }
            }
            FromUi::MuteTab { view, muted } => {
                if self.contains(view) {
                    engine.set_muted(view, muted);
                }
            }
            FromUi::ReadingView { view } => {
                if self.is_web_tab(view) {
                    let id = self.next_agent_id();
                    self.reading = Some((view, id, 60));
                    let settings = load_settings_or_default(&dirs::config());
                    let look = serde_json::json!({
                        "size": settings["readingSize"], "light": settings["readingLight"],
                    });
                    let no_voice = if cfg!(windows) {
                        "This computer has no voice. Add one in Windows: Settings > Time & language > Speech."
                    } else {
                        "This computer has no voice. Install speech-dispatcher and espeak-ng, then start Constellations again."
                    };
                    engine.run_page_script_apart(
                        view,
                        format!(
                            "{}({look}, (l) => console.debug('__ody_agent__:{id}:' + JSON.stringify(l)), {no_voice:?});",
                            include_str!("reading.js").trim_end()
                        ),
                        60_000, // it only reads
                    );
                }
            }
            FromUi::BackupSave {
                password,
                passwords,
            } => {
                let backup = backup::Backup {
                    settings: load_settings_or_default(&dirs::config()),
                    bookmarks: self.bookmarks.list().to_vec(),
                    ..Default::default()
                };
                let hwnd = engine.main_window_handle();
                let vault = self.vault.clone();
                std::thread::spawn(move || {
                    if !passwords {
                        return backup_done(write_backup(backup, &password));
                    }
                    // Nothing is decrypted before you are verified, as for the export.
                    match auth::verify(hwnd, "Put saved passwords in a backup") {
                        auth::Auth::Verified => vault.run(move |v| {
                            backup_done(v.export_csv().and_then(|csv| {
                                let backup = backup::Backup {
                                    passwords: Some(csv),
                                    ..backup
                                };
                                write_backup(backup, &password)
                            }));
                        }),
                        auth::Auth::Cancelled => backup_done(Err("Not verified".into())),
                        auth::Auth::Unavailable(m) => backup_done(Err(m)),
                    }
                });
            }
            FromUi::BackupPart { data, first } => {
                use base64::Engine as _;
                if first {
                    self.backup_file.clear();
                }
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .unwrap_or_default();
                if self.backup_file.len() + bytes.len() <= backup::LARGEST {
                    self.backup_file.extend(bytes);
                }
            }
            FromUi::BackupRestore { password } => {
                if self.is_private {
                    return backup_done(Err("A private window keeps nothing.".into()));
                }
                let file = std::mem::take(&mut self.backup_file);
                std::thread::spawn(move || match backup::unlock(&file, &password) {
                    // The file stays here for another try.
                    Err(e) => {
                        CefEngine.post_ui(move || {
                            SHELL_REF.with(|r| {
                                if let Some(shell) = r.borrow().as_ref()
                                    && let Ok(mut s) = shell.try_borrow_mut()
                                    && s.backup_file.is_empty()
                                {
                                    s.backup_file = file;
                                }
                            });
                        });
                        backup_done(Err(e));
                    }
                    Ok(backup) => CefEngine.post_ui(move || {
                        SHELL_REF.with(|r| {
                            if let Some(shell) = r.borrow().as_ref()
                                && let Ok(mut s) = shell.try_borrow_mut()
                            {
                                s.restore_backup(&mut CefEngine, backup);
                            }
                        });
                    }),
                });
            }
            FromUi::ListDevices => self.send_devices(),
            FromUi::DeviceCode { on } => self.show_device_code(on),
            FromUi::DeviceDecide { number, yes } => self.decide_device(number, yes),
            FromUi::DeviceRemove { id } => self.remove_device(&id),
            FromUi::SendTab { view, device } => self.send_tab(view, &device),
            FromUi::ArrivedTab { id, what } => {
                if let Some(url) = self.arrived_tab(&id)
                    && what != "discard"
                {
                    self.open_tab(engine, &url, None, what == "keep");
                }
            }
            FromUi::DeviceDeletes { delete } => self.decide_deletes(delete),
            FromUi::ListPermissions => self.send_permissions(),
            FromUi::ForgetOnClose { view, on } => {
                if self.is_web_tab(view)
                    && let Some(url) = self.tab_urls.get(&view)
                {
                    let url = url.clone();
                    engine.set_forget_on_close(&url, on);
                    self.send_permissions();
                    self.forget_from_now(&url, on);
                }
            }
            FromUi::ForgetPermission { site, kind } => {
                CefEngine.forget_permission(&site, &kind);
                self.send_permissions();
            }
            FromUi::TranslatePage { view } => {
                if self.is_web_tab(view) {
                    let settings = load_settings_or_default(&dirs::config());
                    let language = settings["translateTo"].as_str().unwrap_or("English");
                    let with = if settings["translateWith"] == "Local AI" {
                        translate::With::Ai(
                            self.ai_client.clone(),
                            Box::new(self.ai_config.clone()),
                        )
                    } else {
                        translate::With::BuiltIn
                    };
                    translate::start(view, with, language.to_string(), self.saving_power);
                }
            }
            FromUi::TextsTranslated { job, texts, error } => {
                translate::job_done(job, texts, error);
            }
            FromUi::PictureInPicture { view } => {
                if self.is_web_tab(view) {
                    engine.run_page_script_for_user(view, include_str!("pip.js"));
                }
            }
            FromUi::SavePicture { view } => {
                if self.is_web_tab(view) {
                    self.agent_next += 1;
                    let id = self.agent_next & 0x7FFF_FFFF;
                    self.pictures.insert(id, view);
                    self.picture_progress(id, None);
                    self.start_capture(engine, view, id, true);
                }
            }
            FromUi::ForgetSite { view } => {
                let Some(url) = self.tab_urls.get(&view).cloned() else {
                    return;
                };
                if !self.is_web_tab(view) {
                    return;
                }
                let host = shields::extract_host(&url);
                engine.forget_site(view, &url);
                if let Some(h) = &self.history
                    && let Err(e) = h.forget_host(&host)
                {
                    eprintln!("Could not forget the visits: {e}");
                }
                self.closed_tabs
                    .retain(|c| shields::extract_host(&c.url) != host);
                // Chromium's own lists, once it has closed.
                if !self.is_private
                    && let Some(host) = history_host(&url)
                {
                    privacy::forget_when_closed(&host);
                }
                self.persist_session();
            }
            FromUi::CloseOtherTabs { view } => {
                // The other tabs of its space; pinned ones are kept on purpose.
                let space = self.space_of(view);
                let others: Vec<ViewId> = self
                    .tabs
                    .iter()
                    .filter(|t| t.view != view && t.space == space && !t.free())
                    .map(|t| t.view)
                    .collect();
                if self.contains(view) {
                    self.show(engine, view);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view }));
                    for other in others {
                        engine.close_view(other);
                    }
                }
            }
            FromUi::NextTab => {
                let ids = self.space_tabs();
                if !ids.is_empty() {
                    let cur_idx = self
                        .shown
                        .and_then(|cur| ids.iter().position(|v| *v == cur))
                        .unwrap_or(0);
                    let target = ids[(cur_idx + 1) % ids.len()];
                    self.show(engine, target);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: target }));
                }
            }
            FromUi::PrevTab => {
                let ids = self.space_tabs();
                if !ids.is_empty() {
                    let cur_idx = self
                        .shown
                        .and_then(|cur| ids.iter().position(|v| *v == cur))
                        .unwrap_or(0);
                    let target = ids[(cur_idx + ids.len() - 1) % ids.len()];
                    self.show(engine, target);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: target }));
                }
            }
            FromUi::Close { view } => {
                if let Some(v) = view.or(self.shown).filter(|&v| known(self, v)) {
                    if self.keeps_its_place(v) && self.is_restore_pending(v) {
                        return; // pinned, and its page is not there to close
                    }
                    if self.shown == Some(v) {
                        self.closing = Some((v, CefEngine.page_is_active(v)));
                    }
                    engine.close_view(v);
                }
            }
            FromUi::OpenPrivateWindow => open_private_window(),
            FromUi::FocusWindow => engine.focus_ui(),
            FromUi::RunCommand { id } => self.run_command(&id, None),
            FromUi::SetWallpaper { data } => {
                let result = if self.is_private {
                    Err("Wallpapers can't be changed in a private window.".to_string())
                } else {
                    wallpaper::save(&profile_dir(), &data)
                };
                self.send_wallpaper(engine, result.err());
            }
            FromUi::ClearWallpaper => {
                if !self.is_private {
                    wallpaper::clear(&profile_dir());
                }
                self.send_wallpaper(engine, None);
            }
            FromUi::SetShortcut { id, combo } => {
                let current = self.shortcuts_now();
                let result = shortcuts::set_binding(&current, &id, &combo);
                self.finish_shortcut_change(engine, result);
            }
            FromUi::ResetShortcuts { id } => {
                let current = self.shortcuts_now();
                let result = Ok(shortcuts::reset(&current, id.as_deref()));
                self.finish_shortcut_change(engine, result);
            }
            FromUi::AnswerSaveLogin { request, action } => self.answer_save_login(request, &action),
            FromUi::AnswerFill { request, id } => self.answer_fill(request, id.as_deref()),
            FromUi::VaultRemoveNever { host } => {
                self.change_vault(move |v| {
                    v.remove_never(&host);
                    Ok(())
                });
            }
            FromUi::VaultCheck { leaks } => {
                self.vault.run(move |v| {
                    let mut logins = Vec::new();
                    let unreadable = v.inspect(|e, password| {
                        logins.push(password_check::checked(&e.id, &e.origin, password));
                    });
                    // The network part must not hold up saving and filling.
                    std::thread::spawn(move || {
                        let total = logins.len();
                        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        else {
                            return;
                        };
                        let (findings, problem) =
                            rt.block_on(password_check::findings(logins, leaks));
                        to_ui(ToUi::VaultChecked {
                            findings,
                            total,
                            unreadable,
                            leaks: leaks && problem.is_none(),
                            problem,
                        });
                    });
                });
            }
            FromUi::VaultExport => {
                let hwnd = engine.main_window_handle();
                let vault = self.vault.clone();
                std::thread::spawn(move || {
                    let refuse = |message: String| ToUi::VaultExported {
                        ok: false,
                        message,
                        path: String::new(),
                    };
                    // Nothing is decrypted before you are verified.
                    match auth::verify(hwnd, "Export saved passwords") {
                        auth::Auth::Verified => vault.run(move |v| {
                            let written = v.export_csv().and_then(|csv| {
                                let dir = segdl::default_download_dir();
                                let name = format!("constellations-passwords-{}.csv", unix_now());
                                let path = segdl::unique_path(&dir, &name);
                                std::fs::write(&path, csv).map_err(|e| e.to_string())?;
                                Ok(path.to_string_lossy().to_string())
                            });
                            to_ui(match written {
                                Ok(path) => ToUi::VaultExported {
                                    ok: true,
                                    message: String::new(),
                                    path,
                                },
                                Err(e) => refuse(e),
                            });
                        }),
                        auth::Auth::Cancelled => to_ui(refuse("Not verified".to_string())),
                        auth::Auth::Unavailable(m) => to_ui(refuse(m)),
                    }
                });
            }
            FromUi::VaultImport { csv } => {
                let path = Self::vault_path();
                self.vault.run(move |v| {
                    let imported = v.import_csv(&csv);
                    // Also after an error: rows added before it are kept.
                    let saved = v.save(&path);
                    to_ui(match imported.and_then(|s| saved.map(|()| s)) {
                        Ok(summary) => ToUi::VaultImported {
                            added: summary.added,
                            skipped: summary.skipped,
                            error: None,
                        },
                        Err(e) => ToUi::VaultImported {
                            added: 0,
                            skipped: 0,
                            error: Some(e),
                        },
                    });
                    to_ui(vault_loaded(v));
                });
            }
            FromUi::SetNotchHeight { height, width } => {
                let width = width.unwrap_or(0.0).clamp(0.0, 1200.0) as f32;
                if width > 0.0 {
                    EDGES.with(|e| e.borrow_mut().notch_width = width);
                }
                engine.set_notch_height(height.clamp(0.0, 200.0) as f32, width)
            }
            FromUi::SetOverlayRects {
                rects,
                around,
                size,
                moving,
            } => {
                let colour =
                    |c: Option<[u8; 3]>| c.map(|[r, g, b]| u32::from_be_bytes([0, r, g, b]));
                let holes = rects
                    .iter()
                    .take(16)
                    .filter(|r| r.width > 0.0 && r.height > 0.0)
                    .map(|r| Hole {
                        left: r.x as f32,
                        top: r.y as f32,
                        right: (r.x + r.width) as f32,
                        bottom: (r.y + r.height) as f32,
                        radius: r.radius as f32,
                        colour: colour(r.colour),
                        always: r.always,
                    })
                    .collect();
                engine.set_overlays(Overlays {
                    holes,
                    around: colour(around),
                    size: size.clamp(0.5, 3.0) as f32,
                    moving,
                });
            }
            FromUi::AnswerPermission { request, allow } => {
                engine.answer_permission(request, allow);
                // Settings may be open in another tab: it lists what was kept.
                engine.after(700, || {
                    SHELL_REF.with(|r| {
                        if let Some(shell) = r.borrow().as_ref()
                            && let Ok(mut s) = shell.try_borrow_mut()
                        {
                            s.send_permissions();
                        }
                    });
                });
            }
            FromUi::AnswerCertificate { request, proceed } => {
                engine.answer_certificate_error(request, proceed)
            }
            FromUi::MinimizeWindow => engine.minimize_window(),
            FromUi::MaximizeWindow => engine.toggle_maximize_window(),
            FromUi::CloseWindow => engine.close_window(),
            FromUi::SetRailWidth { width } => {
                if width == self.rail_width {
                    return;
                }
                self.rail_width = width;
                for view in [self.shown, self.shown.and_then(|v| self.partner(v))]
                    .into_iter()
                    .flatten()
                {
                    engine.set_bounds(view, page_bounds(engine, self.rail_width));
                }
                self.persist_session();
            }
            FromUi::SaveSettings { settings } => {
                let mut settings = settings::normalize(&settings);
                // The UI never names a path: this one was chosen in the system's window.
                settings["downloadFolder"] =
                    load_settings_or_default(&dirs::config())["downloadFolder"].clone();
                self.apply_protection(engine, &settings);
                self.publish_shortcuts(&settings, engine);
                apply_downloads(&settings);
                self.share_lists(&settings);
                self.share_tabs(settings["syncTabs"] != false);
                let saving = battery_saver_on(&settings);
                if saving != self.saving_power {
                    self.saving_power = saving;
                    self.send_performance(false);
                }
                if !self.is_private {
                    let dir = dirs::config();
                    if let Err(e) = save_settings_atomic(&dir, &settings) {
                        eprintln!("Failed to save settings: {e}");
                    }
                    #[cfg(target_os = "linux")]
                    system_look::follow(settings["matchSystem"] == true);
                }
                #[cfg(target_os = "linux")]
                self.apply_location(&settings);
            }
            FromUi::LoadSettings => {
                let settings = if self.is_private {
                    settings::for_private(&load_settings_or_default(&dirs::config()))
                } else {
                    let dir = dirs::config();
                    load_settings_or_default(&dir)
                };
                apply_downloads(&settings);
                self.apply_protection(engine, &settings);
                self.publish_shortcuts(&settings, engine);
                self.share_lists(&settings);
                self.share_tabs(settings["syncTabs"] != false);
                self.saving_power = battery_saver_on(&settings);
                // Before the settings, so that the window is not drawn in the other look first.
                #[cfg(target_os = "linux")]
                if !self.is_private {
                    system_look::follow(settings["matchSystem"] == true);
                    engine.send_to_ui(&bridge::to_json(&system_look::message()));
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::SettingsLoaded { settings }));
                engine.send_to_ui(&bridge::to_json(&ToUi::ProgramVersion {
                    version: updater::current_version(),
                    engine: engine_cef::version(),
                }));
                engine.send_to_ui(&bridge::to_json(&ToUi::Scanners {
                    names: scan::names(),
                }));
                self.send_bookmarks(None);
                self.send_permissions();
                self.send_devices();
                self.send_performance(false);
                self.send_wallpaper(engine, None);
                for t in &self.tabs {
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
                        view: t.view,
                        space: self.space_of(t.view),
                        opener: t.opener,
                        url: self.tab_urls.get(&t.view).cloned(),
                    }));
                    if let Some(url) = self.tab_urls.get(&t.view) {
                        engine.send_to_ui(&bridge::to_json(&ToUi::Url {
                            view: t.view,
                            url: url.clone(),
                        }));
                    }
                    if let Some(title) = self.tab_titles.get(&t.view) {
                        engine.send_to_ui(&bridge::to_json(&ToUi::Title {
                            view: t.view,
                            title: title.clone(),
                        }));
                    }
                    if let Some(icon) = self.tab_icons.get(&t.view) {
                        engine.send_to_ui(&bridge::to_json(&ToUi::Icon {
                            view: t.view,
                            icon: Some(icon.clone()),
                        }));
                    }
                    if t.pinned {
                        engine.send_to_ui(&bridge::to_json(&ToUi::Pinned {
                            view: t.view,
                            pinned: true,
                            place: t.place,
                        }));
                    }
                    if !t.app.is_empty() {
                        engine.send_to_ui(&bridge::to_json(&ToUi::App {
                            view: t.view,
                            app: t.app.clone(),
                        }));
                    }
                    if t.free() && (t.sleeping || t.restore_pending) {
                        engine.send_to_ui(&bridge::to_json(&ToUi::TabSleeping {
                            view: t.view,
                            sleeping: true,
                        }));
                    }
                    if t.has_audio {
                        engine.send_to_ui(&bridge::to_json(&ToUi::TabSound {
                            view: t.view,
                            playing: true,
                        }));
                    }
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::SpaceChanged {
                    space: self.active_space,
                }));
                // The UI treats the last replayed tab as active; tell it which one really is.
                if let Some(v) = self.shown {
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: v }));
                }
                if std::mem::take(&mut self.focus_address_on_load) {
                    engine.focus_ui();
                    engine.send_to_ui(&bridge::to_json(&ToUi::HelmFocus));
                }
            }
            FromUi::DownloadControl { id, action } => {
                // The UI sends the engine's numeric id; our multi-connection downloader is
                // keyed by the file path, so look the path up first (AUDIT-05).
                match id.parse::<u32>() {
                    Ok(n) => {
                        let handled = self
                            .download_paths
                            .get(&n)
                            .is_some_and(|p| segdl::control(p, &action));
                        if !handled {
                            engine.download_control(n, &action);
                        }
                    }
                    Err(_) => {
                        segdl::control(&id, &action);
                    }
                }
            }
            FromUi::OpenDownload { path } => {
                let p = PathBuf::from(&path);
                let opened = if self.downloads.infected(&path) {
                    Err("Not opened: this file is known to be harmful.".to_string())
                } else {
                    files::open_file(&p)
                };
                if let Err(e) = opened {
                    eprintln!("Failed to open file {path}: {e}");
                    // Say why, on the download's row.
                    if let Some((id, _)) = self.download_paths.iter().find(|(_, d)| **d == path) {
                        download_note(*id, e);
                    }
                }
            }
            FromUi::SavePart {
                id,
                name,
                first,
                last,
                turns,
                data,
            } => {
                let beside = turns.and_then(|t| self.turning.get(&t));
                let beside = beside.and_then(|(p, _)| p.parent()).map(PathBuf::from);
                let dir = beside.unwrap_or_else(segdl::default_download_dir);
                let (path, error) = match self.made_files.part(&dir, id, &name, first, last, &data)
                {
                    Ok(None) => return,
                    Ok(Some(path)) => (path, None),
                    Err(e) => (PathBuf::new(), Some(e)),
                };
                let size = match turns {
                    _ if error.is_some() => 0,
                    Some(id) => {
                        self.picture_turned(id, path.clone());
                        0
                    }
                    None => self.list_made_file(&path),
                };
                let name = path.file_name().unwrap_or_default();
                engine.send_to_ui(&bridge::to_json(&ToUi::FileSaved {
                    id,
                    name: name.to_string_lossy().into_owned(),
                    path: path.to_string_lossy().into_owned(),
                    size: size as u64,
                    error,
                }));
            }
            FromUi::PictureKept { id } => self.picture_kept(id),
            FromUi::EditFile { key } => {
                // Only what the list has, finished and not known to be harmful.
                let path = self.downloads.get(key).and_then(|e| {
                    (e.state == downloads::State::Done).then(|| PathBuf::from(&e.path))
                });
                let page = path.as_deref().and_then(made_files::page_for);
                if let (Some(path), Some(page)) = (path, page)
                    && path.is_file()
                {
                    let name = path.file_name().unwrap_or_default();
                    let name = name.to_string_lossy().into_owned();
                    let Some(url) = made_files::give(path) else {
                        return;
                    };
                    self.handle(
                        engine,
                        FromUi::Open {
                            url: format!("constellations://{page}"),
                            opener: None,
                        },
                    );
                    engine.send_to_ui(&bridge::to_json(&ToUi::FileGiven { page, name, url }));
                }
            }
            m @ (FromUi::AddFiles
            | FromUi::PrivateOpen
            | FromUi::PrivateLock
            | FromUi::PrivateAdd
            | FromUi::PrivateTake { .. }
            | FromUi::PrivateBack { .. }
            | FromUi::PrivateDelete { .. }) => self.on_playing(engine, m),
            FromUi::ConvertFile { key: None } => {
                let title = "Choose a PDF or Word file";
                let endings = [".pdf", ".docx", ".doc", ".odt", ".rtf"];
                engine.choose_file(title, &endings, |path| {
                    on_shell(move |s| s.convert_file(None, path));
                });
            }
            FromUi::ConvertFile { key: Some(key) } => {
                // Only what the list has, finished and not known to be harmful.
                let path = self.downloads.get(key).and_then(|e| {
                    (e.state == downloads::State::Done).then(|| PathBuf::from(&e.path))
                });
                if let Some(path) = path {
                    self.convert_file(Some(key), path);
                }
            }
            FromUi::ToggleBookmark { view } => {
                let url = self.tab_urls.get(&view).cloned().unwrap_or_default();
                if bookmarks::allowed(&url) {
                    let title = self.tab_titles.get(&view).cloned().unwrap_or_default();
                    let done = self.bookmarks.toggle(&url, &title);
                    self.bookmarks_changed(done);
                }
            }
            FromUi::QueryBookmarks => self.send_bookmarks(Some(bookmarks::sources())),
            FromUi::EditBookmark { key, title, folder } => {
                let done = self.bookmarks.edit(key, &title, &folder);
                self.bookmarks_changed(done);
            }
            FromUi::RemoveBookmark { key } => {
                let done = self.bookmarks.remove(key);
                self.bookmarks_changed(done);
            }
            FromUi::UndoBookmark => {
                let done = self.bookmarks.undo();
                self.bookmarks_changed(done);
            }
            FromUi::AddBookmarks { items } => self.add_bookmarks(Ok(items)),
            FromUi::ImportBookmarks { source } => {
                // A big Firefox file takes a moment to read.
                std::thread::spawn(move || {
                    let found = bookmarks::read_from(&source);
                    on_shell(move |shell| shell.add_bookmarks(found));
                });
            }
            FromUi::ExportBookmarks => {
                let name = "constellations-bookmarks.html";
                let path = segdl::unique_path(&segdl::default_download_dir(), name);
                match std::fs::write(&path, self.bookmarks.to_html()) {
                    Ok(()) => {
                        let path = path.to_string_lossy().into_owned();
                        bookmark_note(format!("Saved {path}"), None, Some(path));
                    }
                    Err(e) => bookmark_note(format!("Not saved: {e}"), None, None),
                }
            }
            FromUi::QueryNotes => {
                if !self.is_private {
                    self.notes.clean(86_400_000);
                }
                self.send_notes();
            }
            FromUi::SaveNote {
                id,
                text,
                folder,
                pinned,
            } => {
                let done = self.may_write_notes();
                let done = done.and_then(|()| self.notes.save(&id, &text, &folder, pinned));
                to_ui(ToUi::NoteSaved {
                    id,
                    error: done.err(),
                });
            }
            FromUi::TrashNote { id, trash } => {
                let done = self.may_write_notes();
                self.notes_done(done.and_then(|()| self.notes.trash(&id, trash)));
            }
            FromUi::DeleteNotes { ids } => {
                let done = self.may_write_notes();
                self.notes_done(done.and_then(|()| self.notes.delete(&ids)));
            }
            FromUi::AddNotePicture { request, data } => {
                let done = self.may_write_notes();
                let (name, error) = match done.and_then(|()| self.notes.add_picture(&data)) {
                    Ok(name) => (name, None),
                    Err(e) => (String::new(), Some(e)),
                };
                to_ui(ToUi::NotePicture {
                    request,
                    name,
                    data: error.is_none().then_some(data),
                    error,
                });
            }
            FromUi::QueryNotePicture { name } => to_ui(ToUi::NotePicture {
                request: 0,
                data: self.notes.picture(&name),
                name,
                error: None,
            }),
            FromUi::ExportNotes { ids } => {
                let made = self.notes.export(&ids, &segdl::default_download_dir());
                to_ui(match made.map(|p| p.to_string_lossy().into_owned()) {
                    Ok(path) => ToUi::NoteNote {
                        text: format!("Saved {path}"),
                        path: Some(path),
                    },
                    Err(text) => ToUi::NoteNote { text, path: None },
                });
            }
            FromUi::AllowNotes => {
                self.notes_allowed = true;
                self.send_notes();
            }
            FromUi::AnswerNote { keep } => {
                if let Some((view, text)) = self.note_asked.take()
                    && keep
                {
                    self.keep_note(view, &text);
                }
            }
            FromUi::QueryDownloads => self.send_downloads(),
            FromUi::QueryPerformance => self.send_performance(true),
            FromUi::RemoveDownload { key } => {
                self.downloads.remove(key);
                self.send_downloads();
            }
            FromUi::ClearDownloads => {
                self.downloads.clear();
                self.send_downloads();
            }
            FromUi::ResumeDownload { key, id } => {
                if let Some(key) = self.download_key(key, id) {
                    self.resume_download(key);
                }
            }
            FromUi::DownloadAddress { url, private } => {
                let web = url.starts_with("http://") || url.starts_with("https://");
                let view = self.shown.or_else(|| self.tabs.first().map(|t| t.view));
                match view.filter(|_| web) {
                    Some(view) if private => self.keep_privately(view, url),
                    Some(view) => engine.start_download(view, &url),
                    None => {}
                }
            }
            FromUi::FilmFind { view, frame } => {
                if self.contains(view) {
                    self.find_film(view, &frame);
                }
            }
            FromUi::FilmMore => self.more_films(String::new()),
            FromUi::FilmKeep { n, way, private } => self.keep_film(n, way, private),
            FromUi::DownloadFolder { usual } => {
                fn set(folder: String) {
                    let mut settings = load_settings_or_default(&dirs::config());
                    settings["downloadFolder"] = folder.into();
                    let settings = settings::normalize(&settings);
                    if let Err(e) = save_settings_atomic(&dirs::config(), &settings) {
                        eprintln!("Failed to save settings: {e}");
                    }
                    apply_downloads(&settings);
                    CefEngine.send_to_ui(&bridge::to_json(&ToUi::SettingsLoaded { settings }));
                }
                if self.is_private {
                    // It has no settings of its own to keep.
                } else if usual {
                    set(String::new());
                } else {
                    let now = segdl::default_download_dir();
                    engine.choose_folder("Choose the folder for downloads", &now, |path| {
                        set(path.to_string_lossy().into_owned());
                    });
                }
            }
            FromUi::RetryDownload { key, id } => {
                // By the list's key, or the number of a download of this run.
                let key = self.download_key(key, id);
                let old = key.and_then(|k| self.downloads.get(k)).cloned();
                let old =
                    old.filter(|e| e.url.starts_with("http://") || e.url.starts_with("https://"));
                if let Some(old) = old
                    && let Some(view) = self.shown.or_else(|| self.tabs.first().map(|t| t.view))
                {
                    match old.film {
                        Some(film) => self.fetch_film(Some(view), old.name, film, old.private),
                        None if old.private => self.keep_privately(view, old.url),
                        None => engine.start_download(view, &old.url),
                    }
                    // The new try takes the place of one that did not finish.
                    if let Some(k) = key
                        && self.downloads.get(k).is_some_and(|e| {
                            matches!(
                                e.state,
                                downloads::State::Failed
                                    | downloads::State::Cancelled
                                    | downloads::State::Paused
                            )
                        })
                    {
                        self.downloads.remove(k);
                        self.send_downloads();
                    }
                }
            }
            FromUi::HashDownload { id } => {
                // Only files this run downloaded.
                let found = id
                    .parse::<u32>()
                    .ok()
                    .and_then(|n| Some((n, PathBuf::from(self.download_paths.get(&n)?))));
                if let Some((id, path)) = found {
                    download_note(id, "Working out the SHA-256...".into());
                    std::thread::spawn(move || {
                        let text = match scan::sha256(&path) {
                            Ok(hash) => format!("SHA-256 {hash}"),
                            Err(e) => format!("Couldn't read the file: {e}"),
                        };
                        CefEngine.post_ui(move || download_note(id, text));
                    });
                }
            }
            FromUi::ShowInFolder { path } => {
                let p = PathBuf::from(&path);
                if let Err(e) = files::show_in_folder(&p) {
                    eprintln!("Failed to show in folder {path}: {e}");
                }
            }
            FromUi::QueryHistory => {
                let groups = self
                    .history
                    .as_ref()
                    .and_then(|h| h.query_day_groups().ok())
                    .unwrap_or_default();
                engine.send_to_ui(&bridge::to_json(&ToUi::HistoryLoaded { groups }));
            }
            FromUi::EdgeWatch { on, helm } => {
                EDGES.with(|e| e.borrow_mut().helm = edges::HelmAt::from_setting(&helm));
                EDGE_WATCH.store(on, Ordering::Relaxed);
                if on && !EDGE_LOOP.swap(true, Ordering::Relaxed) {
                    edge_poll("", 0, Instant::now());
                } else if EDGE_LOOP.load(Ordering::Relaxed) {
                    // It may be resting.
                    edge_again();
                }
            }
            FromUi::HelmOver { room } => CefEngine.set_helm_over(room),
            FromUi::GetRates => {
                std::thread::spawn(|| {
                    to_ui(ToUi::Rates {
                        sets: rates::latest(),
                    })
                });
            }
            FromUi::SearchFiles { query } => self.search_files(query),
            FromUi::OpenFound { list, row, folder } => self.open_found(list, row, folder),
            FromUi::AnswerRunFile { request, action } => self.answer_run_file(request, &action),
            FromUi::Suggest { query } => {
                // Pages you visited that match, best first: address starts with it, then the rest;
                // one row per page. Private windows have no history, so no suggestions.
                let q = query.trim().to_lowercase();
                let mut items: Vec<(u8, bridge::Suggestion)> = Vec::new();
                // Open tabs first, from every space, but not the one you are on.
                for t in &self.tabs {
                    if Some(t.view) == self.shown || !self.is_web_tab(t.view) {
                        continue;
                    }
                    let url = self.tab_urls.get(&t.view).cloned().unwrap_or_default();
                    let title = self.tab_titles.get(&t.view).cloned().unwrap_or_default();
                    if let Some(rank) = tab_match(&q, &title, &url) {
                        items.push((
                            rank,
                            bridge::Suggestion {
                                url,
                                title,
                                tab: Some(t.view),
                                bookmark: false,
                            },
                        ));
                    }
                }
                items.sort_by_key(|i| i.0);
                let mut items: Vec<_> = items.into_iter().take(2).map(|i| i.1).collect();
                // Our own pages by name: most have no button.
                items.extend(
                    OUR_PAGES
                        .iter()
                        .filter(|p| q.len() >= 2 && p.starts_with(q.as_str()))
                        .map(|p| bridge::Suggestion {
                            url: format!("constellations://{p}"),
                            title: internal_page_title(p),
                            tab: None,
                            bookmark: false,
                        }),
                );
                // Then bookmarks.
                let mut marks: Vec<_> = self
                    .bookmarks
                    .list()
                    .iter()
                    .filter_map(|b| Some((tab_match(&q, &b.title, &b.url)?, b)))
                    .collect();
                marks.sort_by_key(|m| m.0);
                items.extend(marks.iter().take(2).map(|(_, b)| bridge::Suggestion {
                    url: b.url.clone(),
                    title: b.title.clone(),
                    tab: None,
                    bookmark: true,
                }));
                if !q.is_empty()
                    && q.len() <= 200
                    && let Some(h) = &self.history
                {
                    let mut seen = std::collections::HashSet::new();
                    let mut visits = h.search(&q).unwrap_or_default();
                    let plain = |u: &str| {
                        u.trim_start_matches("https://")
                            .trim_start_matches("http://")
                            .trim_start_matches("www.")
                            .trim_end_matches('/')
                            .to_lowercase()
                    };
                    visits.sort_by_key(|v| !plain(&v.url).starts_with(&q));
                    seen.extend(items.iter().filter(|i| i.bookmark).map(|i| plain(&i.url)));
                    for v in visits {
                        if !v.url.starts_with("http") || !seen.insert(plain(&v.url)) {
                            continue;
                        }
                        items.push(bridge::Suggestion {
                            url: v.url,
                            title: v.title,
                            tab: None,
                            bookmark: false,
                        });
                        if items.len() >= 6 {
                            break;
                        }
                    }
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::Suggestions { query, items }));
            }
            FromUi::SearchHistory { query } => {
                let groups = self
                    .history
                    .as_ref()
                    .map(|h| {
                        let visits = h.search(&query).unwrap_or_default();
                        history::HistoryStore::group_visits(visits)
                    })
                    .unwrap_or_default();
                engine.send_to_ui(&bridge::to_json(&ToUi::HistoryLoaded { groups }));
            }
            FromUi::ForgetVisit { id } => {
                if let Some(h) = &self.history {
                    let _ = h.forget(id);
                }
                let groups = self
                    .history
                    .as_ref()
                    .and_then(|h| h.query_day_groups().ok())
                    .unwrap_or_default();
                engine.send_to_ui(&bridge::to_json(&ToUi::HistoryLoaded { groups }));
            }
            FromUi::ClearHistoryDay { day_start_secs } => {
                if let Some(h) = &self.history {
                    let _ = h.clear_day(day_start_secs);
                }
                let groups = self
                    .history
                    .as_ref()
                    .and_then(|h| h.query_day_groups().ok())
                    .unwrap_or_default();
                engine.send_to_ui(&bridge::to_json(&ToUi::HistoryLoaded { groups }));
            }
            FromUi::ClearAllHistory => {
                if let Some(h) = &self.history {
                    let _ = h.clear_all();
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::HistoryLoaded {
                    groups: Vec::new(),
                }));
            }
            FromUi::RelightClosedTab { id } => {
                let found = match id {
                    Some(cid) => self.relight_closed_tab(cid),
                    None => self.relight_last_closed(),
                };
                if let Some((url, opener)) = found {
                    let view = engine.create_view(if url.starts_with("constellations://") {
                        ""
                    } else {
                        &url
                    });
                    self.tabs
                        .push(Tab::with_details(view, opener, self.active_space, false));
                    self.show(engine, view);
                    self.on_url_changed(view, &url);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ViewOpened {
                        view,
                        space: self.space_of(view),
                        opener,
                        url: Some(url),
                    }));
                    let infos = self.closed_tab_infos();
                    engine.send_to_ui(&bridge::to_json(&ToUi::ClosedTabsUpdated { tabs: infos }));
                }
            }
            FromUi::ForgetClosedTab { id } => {
                self.closed_tabs.retain(|c| c.id != id);
                let infos = self.closed_tab_infos();
                engine.send_to_ui(&bridge::to_json(&ToUi::ClosedTabsUpdated { tabs: infos }));
            }
            FromUi::SetZoom { view, factor } if known(self, view) => {
                if let Some(i) = ZOOM_LEVELS.iter().position(|z| (z - factor).abs() < 0.01) {
                    self.zoom_index.insert(view, i);
                }
                engine.set_zoom(view, factor)
            }
            FromUi::FindInPage {
                view,
                text,
                forward,
                match_case,
                next,
            } if known(self, view) => engine.find(view, &text, forward, match_case, next),
            FromUi::StopFinding {
                view,
                clear_selection,
            } if known(self, view) => engine.stop_finding(view, clear_selection),
            FromUi::PrintPage { view } if known(self, view) => engine.print(view),
            FromUi::OpenDevTools { view } if known(self, view) => engine.open_devtools(view),
            FromUi::SwitchSpace { space } => self.switch_space(engine, space),
            FromUi::Split { view } => self.put_beside(engine, view),
            FromUi::SplitAt { at } => {
                if let Some((left, right, _)) = self.split
                    && at.is_finite()
                {
                    self.set_split(engine, Some((left, right, at.clamp(0.2, 0.8))));
                }
            }
            FromUi::EndSplit => self.end_split(engine),
            FromUi::PinTab { view, pinned } => self.pin_tab(engine, view, pinned),
            FromUi::PlaceTab { view, place } => {
                let tab = self.tabs.iter_mut().find(|t| t.view == view && t.pinned);
                if let Some(tab) = tab.filter(|_| place < MOST_PLACES) {
                    tab.place = Some(place);
                    self.persist_session();
                }
            }
            FromUi::OpenPinnedSite { name } => self.open_pinned_site(engine, &name),
            FromUi::ToggleShieldsException { host } => {
                let active = engine.toggle_shields_exception(&host);
                if let Some(v) = self.shown {
                    let count = engine.shields_count(v);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ShieldsStatus {
                        view: v,
                        count,
                        enabled: active,
                    }));
                }
            }
            FromUi::GetShieldsStatus { view } => {
                if let Some(v) = view.or(self.shown) {
                    let url = self.tab_urls.get(&v).cloned().unwrap_or_default();
                    let host = url
                        .strip_prefix("https://")
                        .or_else(|| url.strip_prefix("http://"))
                        .unwrap_or(&url)
                        .split(['/', ':', '?', '#'])
                        .next()
                        .unwrap_or("");
                    let active = engine.is_shields_active_for(host);
                    let count = engine.shields_count(v);
                    engine.send_to_ui(&bridge::to_json(&ToUi::ShieldsStatus {
                        view: v,
                        count,
                        enabled: active,
                    }));
                }
            }
            FromUi::SetTabSleeping { view, sleeping } => {
                let waiting = self.waits_for_a_popup(view);
                let on_screen = self.on_screen(view);
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.view == view) {
                    if sleeping
                        && !waiting
                        && !on_screen
                        && !tab.pinned
                        && !tab.has_audio
                        && tab.captures.is_empty()
                        && !tab.has_form_input
                    {
                        tab.sleeping = true;
                        engine.sleep(view);
                        engine.send_to_ui(&bridge::to_json(&ToUi::TabSleeping {
                            view,
                            sleeping: true,
                        }));
                    } else if !sleeping {
                        tab.sleeping = false;
                        engine.wake(view);
                        engine.send_to_ui(&bridge::to_json(&ToUi::TabSleeping {
                            view,
                            sleeping: false,
                        }));
                    }
                }
            }
            FromUi::InstallExtension { id } => {
                let offered = id
                    .parse::<u32>()
                    .ok()
                    .and_then(|n| self.crx_offers.remove(&n).map(|o| (n, o)));
                match offered {
                    Some((n, CrxOffer::Address(url))) => self.fetch_and_install_extension(n, url),
                    Some((n, CrxOffer::File(path))) => {
                        self.install_downloaded_extension_try(n.to_string(), path, None, 0);
                    }
                    None => {}
                }
            }
            FromUi::GetExtensions => {
                let list = self.ext_list();
                engine.send_to_ui(&bridge::to_json(&ToUi::ExtensionsLoaded {
                    extensions: list,
                }));
            }
            FromUi::ToggleExtension { id, enabled } => {
                self.extensions.toggle(&id, enabled);
                let _ = self.extensions.save(&profile_dir());
                if enabled {
                    self.activate_extension(id, None);
                } else {
                    self.close_panels_of(engine, &id);
                    self.deactivate_extension(&id);
                }
                self.send_ext_list();
            }
            FromUi::RemoveExtension { id } => {
                self.close_panels_of(engine, &id);
                self.deactivate_extension(&id);
                // An extension we unpacked ourselves is deleted with it; a folder you loaded stays.
                if let Some(path) = self
                    .extensions
                    .list()
                    .into_iter()
                    .find(|e| e.id == id)
                    .and_then(|e| e.path)
                {
                    let managed = profile_dir().join("extensions");
                    let p = PathBuf::from(path);
                    if p.starts_with(&managed) && p != managed {
                        let _ = std::fs::remove_dir_all(&p);
                        let _ = std::fs::remove_dir_all(format!("{}.new", p.display()));
                    }
                }
                self.extensions.remove(&id);
                let _ = self.extensions.save(&profile_dir());
                self.send_ext_list();
            }
            FromUi::LoadUnpackedExtension { path } => {
                let p = PathBuf::from(&path);
                if let Ok(info) = self.extensions.load_unpacked(&p) {
                    let _ = self.extensions.save(&profile_dir());
                    self.send_ext_list();
                    self.activate_extension(info.id, None);
                }
            }
            FromUi::AiGetConfig => {
                let ui_cfg = ai::AiSettingsUi::from(&self.ai_config);
                engine.send_to_ui(&bridge::to_json(&ToUi::AiConfigLoaded { config: ui_cfg }));
            }
            FromUi::AiSaveConfig { config } => {
                let (cfg, change) = apply_ai_config(&self.ai_config, config);
                self.ai_config = cfg;
                if !self.is_private {
                    save_ai_config(&dirs::config(), &self.ai_config);
                }
                if change == KeyChange::Keep {
                    self.send_ai_config();
                    self.look_up_ai_key();
                } else {
                    // Answered once the secure store has.
                    self.change_ai_key(change);
                }
            }
            FromUi::AiTestConnection { mut config } => {
                if config.api_key.as_deref().is_none_or(|k| k.is_empty()) {
                    config.api_key = self.ai_config.api_key.clone();
                    config.key_stored = self.ai_config.key_stored;
                    config.key_for = self.ai_config.key_for.clone();
                }
                let client = self.ai_client.clone();
                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    let res = with_key(config)
                        .map_err(ai::Trouble::from)
                        .and_then(|config| rt.block_on(client.test_connection(&config)));
                    CefEngine.post_ui(move || match res {
                        Ok(msg) => CefEngine.send_to_ui(&bridge::to_json(&ToUi::AiTestResult {
                            ok: true,
                            message: msg,
                            models: Vec::new(),
                        })),
                        Err(e) => CefEngine.send_to_ui(&bridge::to_json(&ToUi::AiTestResult {
                            ok: false,
                            message: e.message,
                            models: e.models,
                        })),
                    });
                });
            }
            FromUi::AgentAnswer { request, allow } => {
                if let Some(tx) = self.agent_confirms.remove(&request) {
                    let _ = tx.send(if allow { "yes" } else { "no" }.into());
                }
            }
            FromUi::AiCancel => {
                // Questions waiting for you are void once the assistant is stopped.
                self.agent_confirms.clear();
                self.ai_cancel.store(true, Ordering::Relaxed);
            }
            FromUi::AiAsk {
                prompt,
                context,
                chat,
                images,
                use_page,
                edit_from,
                regenerate,
                files,
                make,
                hands_off,
            } => {
                self.ai_cancel.store(true, Ordering::Relaxed);
                self.agent_confirms.clear();
                let cancel = Arc::new(AtomicBool::new(false));
                self.ai_cancel = cancel.clone();
                let client = self.ai_client.clone();
                let config = self.ai_config.clone();
                let dir = profile_dir();
                let save = !self.is_private;
                let settings_now = load_settings_or_default(&dirs::config());
                let tools = save && settings_now["aiTools"] != false;
                let control = tools && !hands_off && settings_now["aiControl"] != false;
                let theirs: Vec<_> = servers::load(&dirs::config())
                    .into_iter()
                    .filter(|s| tools && s.on && !s.tools.is_empty())
                    .collect();
                // The browser handle: page control, and reading the page you pointed at.
                let host: Option<ai::Host> = if control || tools || (save && use_page) {
                    Some(Arc::new(|req: ai::HostRequest| {
                        let (tx, rx) = tokio::sync::oneshot::channel();
                        CefEngine.post_ui(move || {
                            SHELL_REF.with(|r| {
                                if let Some(sh) = r.borrow().as_ref()
                                    && let Ok(mut s) = sh.try_borrow_mut()
                                {
                                    s.agent_request(&mut CefEngine, req, tx);
                                }
                            });
                        });
                        rx
                    }))
                } else {
                    None
                };

                // Files you attached: their text is read here (and kept with the message).
                let mut attached: Vec<chats::Attachment> = Vec::new();
                let mut file_problems: Vec<String> = Vec::new();
                let mut media: Vec<ai::Media> = Vec::new();
                let (heard, files): (Vec<_>, Vec<_>) = files
                    .into_iter()
                    .partition(|f| attachments::media_kind(&f.name).is_some());
                for f in heard.into_iter().take(attachments::MAX_FILES) {
                    match attachments::media(f) {
                        Ok((note, m)) => {
                            attached.push(note);
                            media.push(m);
                        }
                        Err(msg) => file_problems.push(msg),
                    }
                }
                for r in attachments::extract_all(&files) {
                    match r {
                        Ok(e) => attached.push(chats::Attachment {
                            name: e.name,
                            text: e.text,
                            truncated: e.truncated,
                            page: false,
                        }),
                        Err(msg) => file_problems.push(msg),
                    }
                }
                let mut chat_id = chat.clone();
                // Editing a message that had files keeps them (the bytes are not sent again).
                if attached.is_empty()
                    && files.is_empty()
                    && save
                    && let (Some(id), Some(i)) = (chat_id.as_deref(), edit_from)
                    && let Some(c) = chats::get(&dir, id)
                    && let Some(old) = c.messages.get(i)
                {
                    attached = old.attachments.clone();
                }
                // What was said before, as the model sees it (a picture is its description, a file is
                // its text). Asking again leaves out the answer being replaced.
                let mut history: Vec<ai::ChatMessage> = Vec::new();
                let history_of = |c: &chats::Chat, upto: usize| -> Vec<ai::ChatMessage> {
                    c.messages
                        .iter()
                        .take(upto)
                        .map(|m| ai::ChatMessage {
                            role: m.role.clone(),
                            content: m.for_model(),
                            images: Vec::new(),
                            media: Vec::new(),
                        })
                        .collect()
                };
                if save && let Some(c) = chat_id.as_deref().and_then(|id| chats::get(&dir, id)) {
                    let upto = if let Some(i) = edit_from {
                        i.min(c.messages.len())
                    } else if regenerate {
                        let mut n = c.messages.len();
                        while n > 0 && c.messages[n - 1].role == "assistant" {
                            n -= 1;
                        }
                        n
                    } else {
                        c.messages.len()
                    };
                    history.extend(history_of(&c, upto));
                }
                let mut user_index: Option<usize> = None;
                let mut image_b64: Vec<String> = Vec::new();
                if !regenerate {
                    use base64::Engine as _;
                    let mut names = Vec::new();
                    for url in images.iter().take(chats::MAX_IMAGES) {
                        if let Ok((_, bytes)) = wallpaper::decode(url) {
                            image_b64.push(base64::engine::general_purpose::STANDARD.encode(bytes));
                            if save && let Ok(n) = chats::save_image(&dir, url) {
                                names.push(n);
                            }
                        }
                    }
                    if save {
                        let mut m = chats::Message::new("user", &prompt);
                        m.images = names;
                        m.attachments = attached.clone();
                        let stored = match (chat_id.as_deref(), edit_from) {
                            // an edit keeps the old version to switch back to
                            (Some(id), Some(i)) => chats::edit_user(&dir, id, i, m),
                            (id, _) => chats::append(&dir, id, m),
                        };
                        if let Ok((id, at)) = stored {
                            chat_id = Some(id);
                            user_index = Some(at);
                        }
                    }
                    let mut text = prompt.clone();
                    for a in &attached {
                        text.push_str(&a.block());
                    }
                    history.push(ai::ChatMessage {
                        media,
                        ..ai::ChatMessage::user(text)
                    });
                }
                if save && let Some(id) = &chat_id {
                    engine.send_to_ui(&bridge::to_json(&ToUi::ChatStarted { id: id.clone() }));
                }

                // The reply is collected as it streams so it can be saved when it is done.
                let reply = Arc::new(std::sync::Mutex::new((
                    String::new(),
                    Vec::<String>::new(),
                    Vec::<chats::Source>::new(),
                    Vec::<String>::new(),
                    Vec::<String>::new(),
                )));
                let reply_sink = reply.clone();
                let cancel_sink = cancel.clone();
                let chat_for_save = chat_id.clone();
                // The question as it was written down: an answer belongs to it and to no other.
                let question = chat_id.as_deref().zip(user_index).and_then(|(id, at)| {
                    let c = chats::get(&dir, id)?;
                    Some((at, c.messages.get(at)?.clone()))
                });
                let sink: Arc<dyn Fn(ai::AiEvent) + Send + Sync> = Arc::new(move |ev| {
                    match &ev {
                        ai::AiEvent::Delta(t) => reply_sink.lock().unwrap().0.push_str(t),
                        ai::AiEvent::Step(s) => reply_sink.lock().unwrap().1.push(s.clone()),
                        ai::AiEvent::Source { title, url } => {
                            reply_sink.lock().unwrap().2.push(chats::Source {
                                title: title.clone(),
                                url: url.clone(),
                            })
                        }
                        ai::AiEvent::Used(t) => {
                            let used = &mut reply_sink.lock().unwrap().3;
                            if !used.contains(t) {
                                used.push(t.clone());
                            }
                        }
                        ai::AiEvent::Picture(p) if save => {
                            match chats::save_image(&profile_dir(), p) {
                                Ok(n) => reply_sink.lock().unwrap().4.push(n),
                                Err(e) => eprintln!("A made picture was not kept: {e}"),
                            }
                        }
                        _ => {}
                    }
                    let done = matches!(ev, ai::AiEvent::Done);
                    // What was written before you stopped it stays; an older answer is not replaced by half a one.
                    let on_time = || !regenerate || !cancel_sink.load(Ordering::Relaxed);
                    let saved = if done && save && on_time() {
                        let (text, steps, sources, tools, images) =
                            reply_sink.lock().unwrap().clone();
                        if text.trim().is_empty() && images.is_empty() {
                            None
                        } else {
                            let mut m = chats::Message::new("assistant", &text);
                            m.steps = steps;
                            m.sources = sources;
                            m.tools = tools;
                            m.images = images;
                            if regenerate && let Some(id) = chat_for_save.as_deref() {
                                chats::add_variant(&profile_dir(), id, m).ok()
                            } else if let (Some(id), Some((at, to))) =
                                (chat_for_save.as_deref(), &question)
                            {
                                chats::answer(&profile_dir(), id, *at, to, m)
                                    .ok()
                                    .map(|_| id.to_string())
                            } else {
                                None
                            }
                        }
                    } else {
                        None
                    };
                    let over = cancel_sink.clone();
                    CefEngine.post_ui(move || {
                        // The page has moved on: what still comes must not end up in the next answer.
                        if !over.load(Ordering::Relaxed) {
                            CefEngine.send_to_ui(&bridge::to_json(&ToUi::AiEvent { event: ev }));
                        }
                        if let Some(id) = saved {
                            CefEngine.send_to_ui(&bridge::to_json(&ToUi::ChatSaved { id }));
                        }
                    });
                });
                let chat_for_notes = chat_id.clone();
                let page_title = (self.agent_target())
                    .and_then(|v| self.tab_titles.get(&v).cloned())
                    .unwrap_or_default();

                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    let config = match with_key(config) {
                        Ok(config) => config,
                        Err(e) => {
                            sink(ai::AiEvent::Error(e));
                            sink(ai::AiEvent::Done);
                            return;
                        }
                    };
                    // Keys of servers: a locked store takes away that server, not the answer.
                    let mut outside = Vec::new();
                    for s in theirs {
                        let key = if s.has_key {
                            vault::secrets::get(&servers::key_name(&s.id))
                        } else {
                            Ok(None)
                        };
                        match key {
                            Ok(key) => outside.push((s, key)),
                            Err(e) => {
                                sink(ai::AiEvent::Step(format!("{} is left out: {e}", s.name)))
                            }
                        }
                    }
                    rt.block_on(async {
                        let mut history = history;
                        for p in &file_problems {
                            sink(ai::AiEvent::Step(p.clone()));
                        }
                        if matches!(make.as_str(), "picture" | "film") {
                            make_it(&client, &config, &make, &prompt, save, &cancel, &*sink).await;
                            sink(ai::AiEvent::Done);
                            return;
                        }
                        // Pictures you attached: a vision model describes them (and the description
                        // is kept for later turns), or the main model gets them directly.
                        if !image_b64.is_empty() {
                            if !config.vision_model.trim().is_empty() {
                                let mut notes = Vec::new();
                                for (i, img) in image_b64.iter().enumerate() {
                                    sink(ai::AiEvent::Step(format!(
                                        "Looking at picture {}",
                                        i + 1
                                    )));
                                    let q = format!(
                                        "Describe this picture in detail for someone who cannot see it: what it shows, any text in it (quote it exactly) and anything notable. The user's question about it: {prompt}"
                                    );
                                    let note = match client.describe_image(&config, img, &q, &cancel).await {
                                        Ok(t) => t,
                                        Err(e) => format!("(the picture could not be described: {e})"),
                                    };
                                    notes.push(note);
                                }
                                if let Some(last) = history.last_mut() {
                                    for (i, n) in notes.iter().enumerate() {
                                        last.content
                                            .push_str(&format!("\n[Attached picture {}: {n}]", i + 1));
                                    }
                                }
                                if save
                                    && let (Some(id), Some(at)) =
                                        (chat_for_notes.as_deref(), user_index)
                                {
                                    let _ = chats::set_notes(&profile_dir(), id, at, notes);
                                }
                            } else if let Some(last) = history.last_mut() {
                                last.images = image_b64.clone();
                            }
                        }
                        // "This page": read it first and hand it over as reference text.
                        let mut context = context;
                        if use_page && let Some(h) = &host {
                            sink(ai::AiEvent::Step("Reading this page".into()));
                            let rx = h(ai::HostRequest::Script {
                                name: "snapshot".into(),
                                args: serde_json::json!({}),
                            });
                            if let Ok(Ok(text)) =
                                tokio::time::timeout(std::time::Duration::from_secs(10), rx).await
                            {
                                if save
                                    && let (Some(id), Some(at)) =
                                        (chat_for_notes.as_deref(), user_index)
                                {
                                    let _ =
                                        chats::set_page(&profile_dir(), id, at, &page_title, &text);
                                }
                                context = Some(text);
                            }
                        }
                        let sink2 = sink.clone();
                        client
                            .run_chat(
                                &config,
                                history,
                                context.as_deref(),
                                tools,
                                control,
                                host,
                                outside,
                                cancel,
                                move |ev| sink2(ev),
                            )
                            .await;
                    });
                });
            }
            FromUi::AiAbout { chat } => self.ai_about(chat),
            FromUi::ChatSeen {
                id,
                at,
                piece,
                seen,
            } => {
                if !self.is_private {
                    let _ = chats::set_seen(&profile_dir(), &id, at, &piece, seen);
                    self.ai_about(Some(id));
                }
            }
            FromUi::ChatBranch { id, at } => {
                let chat = if self.is_private {
                    None
                } else {
                    let dir = profile_dir();
                    let new = chats::branch(&dir, &id, at).ok();
                    new.and_then(|id| chats::get_view(&dir, &id))
                };
                if chat.is_some() {
                    engine.send_to_ui(&bridge::to_json(&ToUi::ChatData { chat }));
                    engine.send_to_ui(&bridge::to_json(&ToUi::ChatList {
                        chats: chats::list(&profile_dir()),
                    }));
                }
            }
            FromUi::McpList => self.send_servers("", Ok(String::new())),
            FromUi::McpSave { id, name, url, key } => {
                let mut saved = None;
                let key = key.map(|k| k.trim().to_string());
                let good = self.change_servers(id.as_deref().unwrap_or("new"), |all| {
                    let (at, moved) = servers::put(all, id.as_deref(), &name, &url)?;
                    let s = &mut all[at];
                    match &key {
                        Some(k) => s.has_key = !k.is_empty(),
                        None if moved => s.has_key = false,
                        None => {}
                    }
                    saved = Some((s.id.clone(), s.has_key));
                    Ok("Asking for its tools…".into())
                });
                if let Some((id, has_key)) = saved.filter(|_| good) {
                    let name = servers::key_name(&id);
                    self.vault.run(move |_| {
                        let kept = match key.filter(|_| has_key) {
                            Some(k) => vault::secrets::set(&name, &k),
                            None if has_key => Ok(()),
                            None => vault::secrets::delete(&name),
                        };
                        on_shell(move |s| match kept {
                            Ok(()) => s.test_server(id),
                            // (without a store there is also nothing to delete)
                            Err(_) if !has_key => s.test_server(id),
                            Err(e) => {
                                let gone = id.clone();
                                s.change_servers(&gone, |all| {
                                    if let Some(x) = all.iter_mut().find(|x| x.id == id) {
                                        x.has_key = false;
                                    }
                                    Ok(String::new())
                                });
                                s.send_servers(&gone, Err(e));
                            }
                        });
                    });
                }
            }
            FromUi::McpTest { id } => self.test_server(id),
            FromUi::McpSwitch { id, on } => {
                self.change_servers(&id, |all| {
                    let s = all.iter_mut().find(|s| s.id == id);
                    s.ok_or("This server is not there any more.")?.on = on;
                    Ok(String::new())
                });
            }
            FromUi::McpFree { id, tool, free } => {
                self.change_servers(&id, |all| {
                    let s = all.iter_mut().find(|s| s.id == id);
                    let s = s.ok_or("This server is not there any more.")?;
                    s.free.retain(|f| *f != tool);
                    if free {
                        if !s.tools.iter().any(|t| t.name == tool && t.reads_only) {
                            return Err(
                                "This tool may change something: you are always asked.".into()
                            );
                        }
                        s.free.push(tool);
                    }
                    Ok(String::new())
                });
            }
            FromUi::McpRemove { id } => {
                if self.change_servers(&id, |all| {
                    all.retain(|s| s.id != id);
                    Ok(String::new())
                }) {
                    let name = servers::key_name(&id);
                    self.vault.run(move |_| {
                        if let Err(e) = vault::secrets::delete(&name) {
                            eprintln!("The key of a removed server: {e}");
                        }
                    });
                }
            }
            FromUi::CheckUpdates => self.begin_update_check(false),
            FromUi::InstallUpdate => self.begin_update_download(),
            FromUi::ApplyUpdate => match self.update_file.clone() {
                Some(path) if path.exists() => match updater::start_installer(&path) {
                    Ok(()) => engine.quit(),
                    Err(e) => self.send_update("error", "", "", &e, 0.0),
                },
                _ => self.send_update(
                    "error",
                    "",
                    "",
                    "The update file is gone; check again.",
                    0.0,
                ),
            },
            FromUi::SidePanel { id } => self.toggle_side_panel(engine, id),
            FromUi::OpenExtensionPopup { id } => {
                if let Some(old) = self.popup.take() {
                    engine.close_view(old);
                }
                let ext = self
                    .extensions
                    .list()
                    .into_iter()
                    .find(|e| e.id == id && e.enabled);
                if let Some(ext) = ext
                    && let Some(page) = ext.popup.as_deref()
                    && !ext.chrome_id.is_empty()
                {
                    let url = format!("chrome-extension://{}/{}", ext.chrome_id, page);
                    let (w, _) = engine.client_size();
                    let view = engine.create_popup(
                        &url,
                        Rect {
                            x: (w - 392).max(0),
                            y: 36,
                            width: 380,
                            height: 540,
                        },
                    );
                    self.popup = Some(view);
                }
            }
            FromUi::CloseExtensionPopup => {
                if let Some(old) = self.popup.take() {
                    engine.close_view(old);
                }
            }
            FromUi::ChatSwitchAlt { id, at, to } => {
                self.ai_cancel.store(true, Ordering::Relaxed);
                if !self.is_private {
                    let _ = chats::switch_alt(&profile_dir(), &id, at, to);
                }
                let chat = if self.is_private {
                    None
                } else {
                    chats::get_view(&profile_dir(), &id)
                };
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatData { chat }));
            }
            FromUi::ChatSwitchVariant { id, index, to } => {
                self.ai_cancel.store(true, Ordering::Relaxed);
                if !self.is_private {
                    let _ = chats::switch_variant(&profile_dir(), &id, index, to);
                }
                let chat = if self.is_private {
                    None
                } else {
                    chats::get_view(&profile_dir(), &id)
                };
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatData { chat }));
            }
            FromUi::Transcribe {
                audio,
                mime,
                request,
            } => {
                use base64::Engine as _;
                let client = self.ai_client.clone();
                let config = self.ai_config.clone();
                std::thread::spawn(move || {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(audio.trim())
                        .unwrap_or_default();
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    let res = with_key(config)
                        .and_then(|config| rt.block_on(client.transcribe(&config, bytes, &mime)));
                    CefEngine.post_ui(move || {
                        let msg = match res {
                            Ok(text) => ToUi::Transcribed {
                                request,
                                ok: true,
                                text,
                                message: String::new(),
                            },
                            Err(message) => ToUi::Transcribed {
                                request,
                                ok: false,
                                text: String::new(),
                                message,
                            },
                        };
                        CefEngine.send_to_ui(&bridge::to_json(&msg));
                    });
                });
            }
            FromUi::ChatList => {
                let chats = if self.is_private {
                    Vec::new()
                } else {
                    chats::list(&profile_dir())
                };
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatList { chats }));
            }
            FromUi::ChatSearch { query } => {
                let chats = if self.is_private {
                    Vec::new()
                } else {
                    chats::search(&profile_dir(), &query)
                };
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatFound { query, chats }));
            }
            FromUi::ChatOpen { id } => {
                let chat = if self.is_private {
                    None
                } else {
                    chats::get_view(&profile_dir(), &id)
                };
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatData { chat }));
            }
            FromUi::ChatRename { id, title } => {
                if !self.is_private {
                    let _ = chats::rename(&profile_dir(), &id, &title);
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatList {
                    chats: if self.is_private {
                        Vec::new()
                    } else {
                        chats::list(&profile_dir())
                    },
                }));
            }
            FromUi::ChatPin { id, pinned } => {
                if !self.is_private {
                    let _ = chats::set_pinned(&profile_dir(), &id, pinned);
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatList {
                    chats: if self.is_private {
                        Vec::new()
                    } else {
                        chats::list(&profile_dir())
                    },
                }));
            }
            FromUi::ChatExport { id } => {
                let msg = match chats::get(&profile_dir(), &id) {
                    Some(c) if !self.is_private => {
                        let dir = segdl::default_download_dir();
                        let safe: String = c
                            .title
                            .chars()
                            .map(|ch| {
                                if ch.is_alphanumeric() || ch == ' ' {
                                    ch
                                } else {
                                    '-'
                                }
                            })
                            .collect();
                        let name =
                            format!("{}.md", safe.trim().chars().take(40).collect::<String>());
                        let path = segdl::unique_path(&dir, &name);
                        match std::fs::write(&path, chats::export_markdown(&c)) {
                            Ok(()) => ToUi::ChatExported {
                                ok: true,
                                path: path.to_string_lossy().to_string(),
                                message: String::new(),
                            },
                            Err(e) => ToUi::ChatExported {
                                ok: false,
                                path: String::new(),
                                message: e.to_string(),
                            },
                        }
                    }
                    _ => ToUi::ChatExported {
                        ok: false,
                        path: String::new(),
                        message: "There is nothing to save.".into(),
                    },
                };
                engine.send_to_ui(&bridge::to_json(&msg));
            }
            FromUi::ChatDelete { id } => {
                self.ai_cancel.store(true, Ordering::Relaxed);
                if !self.is_private {
                    let _ = chats::delete(&profile_dir(), &id);
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatList {
                    chats: if self.is_private {
                        Vec::new()
                    } else {
                        chats::list(&profile_dir())
                    },
                }));
            }
            FromUi::ChatClearAll => {
                self.ai_cancel.store(true, Ordering::Relaxed);
                if !self.is_private {
                    chats::clear(&profile_dir());
                }
                engine.send_to_ui(&bridge::to_json(&ToUi::ChatList { chats: Vec::new() }));
            }
            FromUi::AiListModels => {
                let client = self.ai_client.clone();
                let config = self.ai_config.clone();
                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    let res = rt.block_on(async { client.list_local_models(&config).await });
                    let current = config.model.clone();
                    CefEngine.post_ui(move || {
                        let msg = match res {
                            Ok(models) => ToUi::AiModels {
                                models,
                                current,
                                error: String::new(),
                            },
                            Err(error) => ToUi::AiModels {
                                models: Vec::new(),
                                current,
                                error,
                            },
                        };
                        CefEngine.send_to_ui(&bridge::to_json(&msg));
                    });
                });
            }
            FromUi::AiSetModel { model } => {
                let model: String = model
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(120)
                    .collect();
                if !model.trim().is_empty() {
                    self.ai_config.model = model.trim().to_string();
                    if !self.is_private {
                        save_ai_config(&dirs::config(), &self.ai_config);
                    }
                }
                let ui_cfg = ai::AiSettingsUi::from(&self.ai_config);
                engine.send_to_ui(&bridge::to_json(&ToUi::AiConfigLoaded { config: ui_cfg }));
            }
            FromUi::TakeStill { view } => self.take_still(engine, view),
            FromUi::CapturePage { full, request } => match self.agent_target() {
                Some(view) => {
                    self.agent_next += 1;
                    let id = self.agent_next & 0x7FFF_FFFF;
                    self.ui_captures.insert(id, (view, request));
                    self.start_capture(engine, view, id, full);
                }
                None => engine.send_to_ui(&bridge::to_json(&ToUi::PageCaptured {
                    request,
                    ok: false,
                    data: String::new(),
                    title: String::new(),
                    url: String::new(),
                    message: "There is no web page open in this tab.".into(),
                })),
            },
            FromUi::VaultList => self.send_vault(),
            FromUi::VaultListForOrigin { origin } => self.vault.run(move |v| {
                to_ui(ToUi::VaultLoaded {
                    entries: v.list_for_origin(&origin),
                    notice: v.load_notice.clone(),
                    never: v.never.clone(),
                });
            }),
            FromUi::VaultAdd {
                origin,
                username,
                password,
            } => self.change_vault(move |v| v.add(&origin, &username, &password).map(|_| ())),
            FromUi::VaultUpdate {
                id,
                origin,
                username,
                password,
            } => self.change_vault(move |v| v.update(&id, origin, username, password)),
            FromUi::VaultDelete { id } => self.change_vault(move |v| v.delete(&id)),
            FromUi::VaultReveal { id } => {
                let hwnd = engine.main_window_handle();
                let vault = self.vault.clone();
                std::thread::spawn(move || {
                    let refuse = |id, message| ToUi::VaultRevealDenied { id, message };
                    // Nothing is decrypted before you are verified.
                    match auth::verify(hwnd, "Show a saved password") {
                        auth::Auth::Verified => vault.run(move |v| {
                            to_ui(match v.get_credentials(&id) {
                                Ok((username, password)) => ToUi::VaultCredentials {
                                    id,
                                    username,
                                    password,
                                },
                                Err(e) => refuse(id, e),
                            });
                        }),
                        auth::Auth::Cancelled => to_ui(refuse(id, "Not verified".to_string())),
                        auth::Auth::Unavailable(m) => to_ui(refuse(id, m)),
                    }
                });
            }
            FromUi::SelftestResult { ok, log } => selftest::ipc_result(ok, &log),
            other => eprintln!("bridge: ignored {other:?} (unknown view)"),
        }
    }
}

/// How long the first pages wait at most for the extensions (Q-71).
const EXTENSIONS_MAY_TAKE_MS: i64 = 2000;

/// In `Shell::starting`: the pages also wait for the engine to know where the location comes from.
#[cfg(target_os = "linux")]
const LOCATION: &str = "location";
#[cfg(not(target_os = "linux"))]
const LOCATION: &str = "";

fn connect(
    engine: CefEngine,
    is_private: bool,
    any_selftest: bool,
    urls_file: Option<PathBuf>,
    start_urls: Vec<String>,
) {
    let history_store = if is_private {
        None
    } else {
        HistoryStore::open(&profile_dir().join("history.db")).ok()
    };
    let mut saved_session = if is_private || any_selftest || urls_file.is_some() {
        SessionData::default()
    } else {
        load_session_or_default(&profile_dir())
    };
    // Settings > General > On startup: "New tab" opens without the last session's tabs (the
    // recently closed list is kept).
    if !is_private && load_settings_or_default(&dirs::config())["startup"] == "New tab" {
        // Pinned tabs stay, as in other browsers.
        saved_session.tabs.retain(|t| t.pinned);
        for t in &mut saved_session.tabs {
            t.opener_index = None;
        }
        saved_session.active_tab_index = None;
    }
    // Before the list is read: it asks which unfinished downloads can go on.
    segdl::set_keep_folder((!is_private).then(|| profile_dir().join(privacy::UNFINISHED)));
    let shell = Rc::new(RefCell::new(Shell {
        is_private,
        history: history_store,
        rail_width: saved_session.rail_width,
        active_space: saved_session.active_space,
        extensions: extensions::ExtensionsStore::load_or_default(&profile_dir()),
        made_files: Default::default(),
        downloads: downloads::Downloads::load(
            (!is_private).then(|| profile_dir().join("downloads.json")),
        ),
        bookmarks: bookmarks::Bookmarks::load(profile_dir().join("bookmarks.json"), is_private),
        notes: notes::Notes::new(profile_dir().join("notes")),
        ..Shell::default()
    }));

    shell.borrow_mut().restore_closed(&saved_session.closed);
    // Page windows get the shortcuts straight away (the UI asks for them a moment later).
    shell
        .borrow()
        .publish_shortcuts(&load_settings_or_default(&dirs::config()), &mut CefEngine);

    // The enabled extensions, started further down: pages wait for them (Q-71).
    let keys: Vec<String> = if any_selftest || is_private {
        Vec::new()
    } else {
        shell.borrow_mut().apply_extension_updates();
        let list = shell.borrow().extensions.list();
        list.into_iter()
            .filter(|e| e.enabled && e.path.is_some())
            .map(|e| e.id)
            .collect()
    };
    shell.borrow_mut().starting = keys.iter().cloned().collect();
    #[cfg(target_os = "linux")]
    shell
        .borrow_mut()
        .apply_location(&load_settings_or_default(&dirs::config()));

    // A fresh start opens on an empty tab (owner, 16 Dec 2026), unless it was started with
    // addresses (those are what was asked for) or as a self-test.
    let start_tab = start_urls.is_empty() && urls_file.is_none() && !any_selftest;
    if let Some(path) = urls_file {
        if let Ok(content) = std::fs::read_to_string(path) {
            let mut s = shell.borrow_mut();
            for u in content.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let view = s.create_page(&mut CefEngine, u);
                s.tabs.push(Tab::new(view, None));
                s.on_url_changed(view, u);
            }
            if let Some(first) = s.tabs.first().map(|t| t.view) {
                s.show(&mut CefEngine, first);
            }
        }
    } else if !saved_session.tabs.is_empty() {
        let mut s = shell.borrow_mut();
        let mut created_views = Vec::new();
        let active_idx = saved_session.active_tab_index.unwrap_or(0);
        for (i, tab) in saved_session.tabs.iter().enumerate() {
            // Only the tab in front loads now; the others load when first shown (EDGE_CASES §6).
            let web = tab.url.starts_with("http://") || tab.url.starts_with("https://");
            let lazy = web && (start_tab || i != active_idx);
            let view = s.create_page(&mut CefEngine, if lazy || !web { "" } else { &tab.url });
            created_views.push(view);
            let mut t = Tab::with_details(view, None, tab.space, tab.pinned);
            t.app = tab.app.clone();
            t.place = match tab.place {
                None if tab.pinned => Some(s.free_place(tab.space)), // pinned before 0.2.2
                place => place.filter(|p| *p < MOST_PLACES),
            };
            t.restore_pending = lazy;
            s.tabs.push(t);
            if !lazy {
                s.reopened.insert(view, Instant::now() + REOPENED);
            }
            s.tab_urls.insert(view, tab.url.clone());
            s.tab_titles.insert(view, tab.title.clone());
            if let Some(icon) = tab.icon.as_ref().filter(|i| usable_icon(i)) {
                s.tab_icons.insert(view, icon.clone());
            }
        }
        for (i, t) in s.tabs.iter_mut().enumerate() {
            if let Some(op_idx) = saved_session.tabs[i]
                .opener_index
                .filter(|&idx| idx < created_views.len())
            {
                t.opener = Some(created_views[op_idx]);
            }
        }
        if !start_tab {
            if let Some(active_idx) = saved_session
                .active_tab_index
                .filter(|&idx| idx < created_views.len())
            {
                s.show(&mut CefEngine, created_views[active_idx]);
            } else if let Some(&first) = created_views.first() {
                s.show(&mut CefEngine, first);
            }
        }
    }
    if start_tab {
        shell.borrow_mut().open_start_tab(&mut CefEngine);
    }

    // Addresses the program was started with open as new tabs beside the restored ones, the first
    // one in front.
    if !start_urls.is_empty() && !any_selftest {
        let mut s = shell.borrow_mut();
        let mut first = None;
        for u in &start_urls {
            let view = s.create_page(&mut CefEngine, u);
            let space = s.active_space;
            s.tabs.push(Tab::with_details(view, None, space, false));
            s.tab_urls.insert(view, u.clone());
            s.on_url_changed(view, u);
            first.get_or_insert(view);
        }
        if let Some(first) = first {
            s.show(&mut CefEngine, first);
        }
    }

    let pending_events: Rc<RefCell<VecDeque<engine_api::Event>>> =
        Rc::new(RefCell::new(VecDeque::new()));
    let pending_events_sink = pending_events.clone();
    SHELL_REF.with(|r| *r.borrow_mut() = Some(shell.clone()));
    shell.borrow().look_up_ai_key();
    shell.borrow_mut().start_sync();
    // Start the enabled extensions (same way as adding one, so they can be removed while running).
    if !any_selftest && !is_private {
        let known: Vec<String> = shell
            .borrow()
            .extensions
            .list()
            .into_iter()
            .filter(|e| e.enabled)
            .filter_map(|e| e.path)
            .collect();
        std::thread::spawn(move || extensions_keep::remove_others(&known));
        for k in keys {
            shell.borrow_mut().activate_extension(k, None);
        }
        // One that is slow, or never answers, does not keep the pages waiting for ever.
        CefEngine.after(EXTENSIONS_MAY_TAKE_MS, || {
            SHELL_REF.with(|r| {
                if let Some(sh) = r.borrow().as_ref()
                    && let Ok(mut s) = sh.try_borrow_mut()
                {
                    // But for the location: without that answer nobody knows what a page would get.
                    s.starting.retain(|k| k == LOCATION);
                    if s.starting.is_empty() {
                        s.load_held(&mut CefEngine);
                    }
                }
            });
        });
    }
    // Newer versions of extensions: a first look soon after start, then every few hours.
    if !any_selftest && !is_private {
        let secs = std::env::var("CONSTELLATIONS_EXT_CHECK_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(30);
        schedule_extension_check(secs);
    }
    // A quiet look for a newer version a little after start (not while testing the app itself).
    if !any_selftest && !is_private {
        CefEngine.after(20_000, || {
            std::thread::spawn(updater::clean_up);
            SHELL_REF.with(|r| {
                if let Some(sh) = r.borrow().as_ref()
                    && let Ok(mut s) = sh.try_borrow_mut()
                {
                    s.begin_update_check(true);
                }
            });
        });
    }
    let events_shell = shell.clone();
    fn dispatch_engine_event(s: &mut Shell, event: &engine_api::Event) {
        match event {
            engine_api::Event::Closed { view } => {
                // A window a page opened gives way to that page again.
                let back_to = s
                    .tabs
                    .iter()
                    .find(|t| t.view == *view && t.from_page && s.shown == Some(*view))
                    .and_then(|t| t.opener)
                    .filter(|o| s.contains(*o));
                // Not for a page that closes itself: you may be in another program.
                let closed_here = s.closing.take_if(|(v, _)| v == view).map(|c| c.1);
                let beside = s.partner(*view).filter(|_| s.shown == Some(*view));
                if s.partner(*view).is_some() {
                    s.set_split(&mut CefEngine, None);
                }
                s.login_tab_closed(*view);
                if s.keeps_its_place(*view) {
                    let new = CefEngine.create_view("");
                    if let Some(msg) = s.put_pinned_away(*view, new) {
                        CefEngine.send_to_ui(&bridge::to_json(&msg));
                    }
                } else {
                    s.close_tab(*view);
                }
                // The next one is of the same space, and not a pinned tab that was closed.
                let next = beside.or(back_to).or_else(|| {
                    let mut open = s.tabs.iter().rev();
                    open.find(|t| t.space == s.active_space && !(t.pinned && t.restore_pending))
                        .map(|t| t.view)
                });
                if s.shown.is_none() && next.is_none() && !s.quitting && !s.tabs.is_empty() {
                    s.handle(
                        &mut CefEngine,
                        FromUi::Open {
                            url: String::new(),
                            opener: None,
                        },
                    );
                } else if s.shown.is_none()
                    && let Some(next) = next
                {
                    s.show(&mut CefEngine, next);
                    CefEngine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: next }));
                    if closed_here == Some(false) {
                        CefEngine.focus_page_soon(next);
                    } else if back_to.is_some() || closed_here.is_some() {
                        CefEngine.focus_page(next);
                    }
                }
                let infos = s.closed_tab_infos();
                CefEngine.send_to_ui(&bridge::to_json(&ToUi::ClosedTabsUpdated { tabs: infos }));
            }
            engine_api::Event::UrlChanged { view, url } => {
                s.on_url_changed(*view, url);
            }
            engine_api::Event::TitleChanged { view, title } => {
                s.on_title_changed(*view, title);
            }
            engine_api::Event::FaviconChanged { view, url } => {
                s.on_icon_changed(*view, url.as_deref());
            }
            engine_api::Event::Download(info) => {
                if !info.path.is_empty() {
                    s.download_paths.insert(info.id, info.path.clone());
                }
                if !extensions::is_crx_url(&info.url) {
                    s.record_download(info);
                }
                if extensions::is_crx_url(&info.url) {
                    // An extension link, once (Chromium drops such downloads). Only the Web
                    // Store's own "Add to Chrome" has asked the user already.
                    if s.crx_ids.insert(info.id) {
                        let from_store = webstore::id_from_url(&info.url).is_some()
                            && info
                                .view
                                .and_then(|v| s.tab_urls.get(&v))
                                .is_some_and(|u| webstore::is_store_page(u));
                        if from_store {
                            s.fetch_and_install_extension(info.id, info.url.clone());
                        } else {
                            s.offer_extension(info.id, CrxOffer::Address(info.url.clone()));
                        }
                    }
                } else if info.private {
                    if info.complete && !info.path.is_empty() && s.checked_downloads.insert(info.id)
                    {
                        s.private_arrived(info);
                    }
                } else if info.complete && info.path.to_lowercase().ends_with(".crx.zip") {
                    if s.crx_ids.insert(info.id) {
                        s.offer_extension(info.id, CrxOffer::File(info.path.clone()));
                    }
                } else if info.complete
                    && !info.path.is_empty()
                    && s.checked_downloads.insert(info.id)
                {
                    let path = PathBuf::from(&info.path);
                    let danger = CefEngine.dangerous_address(&info.url);
                    if setting_on("webpToJpg") {
                        turn_or_check(info.id, info.url.clone(), path, danger);
                    } else {
                        check_download(info.id, path, danger);
                    }
                }
                if info.complete || info.cancelled || info.interrupted {
                    s.active_downloads.remove(&info.id);
                } else {
                    s.active_downloads.insert(info.id, info.view);
                }
            }
            engine_api::Event::KeepPressed { view, url } => match url {
                Some(url) => s.keep_privately(*view, url.clone()),
                None => s.find_film(*view, ""),
            },
            engine_api::Event::NotePressed { view, words } => s.note_from_page(*view, words),
            engine_api::Event::Login { view, page, what } => s.on_login(*view, page, what),
            #[cfg(target_os = "linux")]
            engine_api::Event::LocationWanted { views, exact } => {
                s.location.wanted(views.clone(), *exact);
            }
            engine_api::Event::FormInputChanged { view, has_input } => {
                if let Some(t) = s.tabs.iter_mut().find(|t| t.view == *view) {
                    t.has_form_input = *has_input;
                }
            }
            engine_api::Event::PopupDeactivated { view } => {
                if s.popup == Some(*view) {
                    s.popup = None;
                    CefEngine.close_view(*view);
                }
            }
            // You leave the browser: the picture for its preview is taken now.
            // Not each time while you go back and forth between the page and the address bar.
            engine_api::Event::PageDeactivated { view } => {
                if s.still_at.is_none_or(|t| t.elapsed().as_secs() >= 5) {
                    s.take_still(&mut CefEngine, *view);
                }
            }
            engine_api::Event::PageActivated { view } => {
                let settling = s
                    .split_settles
                    .is_some_and(|until| std::time::Instant::now() < until);
                // Both are on screen already, so nothing is brought up here: that would activate
                // windows again, on Windows before this returns, and never end. An activation
                // that is over by now says nothing about where you are.
                if !settling
                    && s.shown.and_then(|v| s.partner(v)) == Some(*view)
                    && CefEngine.page_is_active(*view)
                {
                    s.now_on(*view);
                    CefEngine.send_to_ui(&bridge::to_json(&ToUi::ViewShown { view: *view }));
                }
            }
            engine_api::Event::AgentResult { view, id, json } => {
                if s.still.take_if(|(i, _)| i == id).is_some() {
                    let data = serde_json::from_str::<serde_json::Value>(json)
                        .ok()
                        .and_then(|j| j["data"].as_str().map(str::to_string));
                    if let Some(data) = data.filter(|_| s.shown == Some(*view)) {
                        CefEngine
                            .send_to_ui(&bridge::to_json(&ToUi::PageStill { view: *view, data }));
                    }
                    return;
                }
                s.end_capture(*id);
                if let Some((v, i, left)) = s.reading
                    && (v, i) == (*view, *id)
                {
                    if left > 0 {
                        s.reading = Some((v, i, left - 1));
                        s.keep_reading_look(json);
                    }
                    return;
                }
                if let Some(view) = s.pictures.remove(id) {
                    s.picture_done(*id, view, json);
                    return;
                }
                if let Some((v, request)) = s.ui_captures.remove(id) {
                    let data = serde_json::from_str::<serde_json::Value>(json)
                        .ok()
                        .and_then(|j| j.get("data").and_then(|d| d.as_str()).map(str::to_string));
                    let title = s.tab_titles.get(&v).cloned().unwrap_or_default();
                    let url = s.tab_urls.get(&v).cloned().unwrap_or_default();
                    let partial = s.shot_partial.remove(id);
                    let msg = match data {
                        Some(d) => ToUi::PageCaptured {
                            request,
                            ok: true,
                            data: format!("data:image/jpeg;base64,{d}"),
                            title,
                            url,
                            message: if partial {
                                "Only the visible part could be captured.".into()
                            } else {
                                String::new()
                            },
                        },
                        None => ToUi::PageCaptured {
                            request,
                            ok: false,
                            data: String::new(),
                            title,
                            url,
                            message: "The page could not be captured.".into(),
                        },
                    };
                    CefEngine.send_to_ui(&bridge::to_json(&msg));
                    return;
                }
                if let Some((v, tx)) = s.agent_pending.remove(id) {
                    if v == *view {
                        // A screenshot answers {"data": base64} (or {"error": ..}); a script answers a string.
                        let text = match serde_json::from_str::<serde_json::Value>(json) {
                            Ok(serde_json::Value::String(t)) => t,
                            Ok(v) if v.get("data").and_then(|d| d.as_str()).is_some() => {
                                v["data"].as_str().unwrap_or_default().to_string()
                            }
                            Ok(v) if v.get("error").and_then(|d| d.as_str()).is_some() => {
                                format!("Not done: {}", v["error"].as_str().unwrap_or_default())
                            }
                            _ => json.clone(),
                        };
                        let _ = tx.send(text);
                    } else {
                        s.agent_pending.insert(*id, (v, tx));
                    }
                }
            }
            engine_api::Event::AudioChanged { view, playing } => {
                if let Some(t) = s.tabs.iter_mut().find(|t| t.view == *view) {
                    t.has_audio = *playing;
                }
                CefEngine.send_to_ui(&bridge::to_json(&ToUi::TabSound {
                    view: *view,
                    playing: *playing,
                }));
            }
            engine_api::Event::PageLive { view, json } => {
                let to = || {
                    let settings = load_settings_or_default(&dirs::config());
                    settings["translateTo"]
                        .as_str()
                        .unwrap_or("English")
                        .to_string()
                };
                s.film_said(*view, json);
                let Some(tab) = s.tabs.iter_mut().find(|t| t.view == *view) else {
                    return;
                };
                if let Some((msg, art)) = live::read(*view, json, to) {
                    CefEngine.send_to_ui(&bridge::to_json(&msg));
                    match &msg {
                        ToUi::LiveUses { frame, uses: 0, .. } => {
                            tab.captures.remove(frame);
                        }
                        ToUi::LiveUses { frame, .. } if tab.captures.len() < 64 => {
                            tab.captures.insert(frame.clone());
                        }
                        ToUi::LiveGone { .. } => tab.captures.clear(),
                        _ => {}
                    }
                    if json.is_empty() || (art.is_none() && matches!(msg, ToUi::LiveMedia { .. })) {
                        tab.cover.clear();
                    } else if let Some(art) = art.filter(|a| *a != tab.cover) {
                        CefEngine.fetch_cover(*view, &art);
                        tab.cover = art;
                    }
                }
            }
            engine_api::Event::AppClosing => {
                if !s.quitting {
                    // Save the session as it is now, then ignore the pages closing after it.
                    s.persist_dirty.set(true);
                    s.flush_session();
                    if let Some(place) = engine_cef::window_place().filter(|_| !s.is_private) {
                        write_place(&dirs::data(), place);
                    }
                    s.quitting = true;
                    // Clear history on exit: let go of the database so its file can be removed
                    // once the engine has shut down (Windows can't delete a file that's open).
                    if !s.is_private
                        && privacy::Flags::from_settings(&load_settings_or_default(&dirs::config()))
                            .history
                    {
                        s.history = None;
                    }
                }
            }
            engine_api::Event::ShortcutQuit => CefEngine.quit(),
            engine_api::Event::Command { view, id } => s.run_command(id, Some(*view)),
            engine_api::Event::OpenRequested {
                arguments,
                directory,
            } => {
                let directory = Path::new(directory);
                for url in arguments
                    .iter()
                    .filter_map(|a| external_address(a, Some(directory)))
                    .take(32)
                {
                    s.handle(&mut CefEngine, FromUi::Open { url, opener: None });
                }
            }
            engine_api::Event::PopupAdopted {
                opener,
                view,
                url,
                kind,
            } => s.adopt_tab(&mut CefEngine, *view, url, *opener, *kind),
            engine_api::Event::ExtensionTab { url } => s.open_extension_tab(&mut CefEngine, url),
            engine_api::Event::NewWindowRequested {
                opener,
                url,
                kind,
                user_gesture,
            } => {
                // Pop-ups nobody asked for are blocked (EDGE_CASES §2).
                if !*user_gesture || url.is_empty() {
                    return;
                }
                let background = *kind == engine_api::NewWindowKind::BackgroundTab;
                s.open_tab(&mut CefEngine, url, Some(*opener), background);
            }
            _ => {}
        }
    }

    type Waiting = Rc<RefCell<std::collections::VecDeque<engine_api::Event>>>;
    /// Hands the waiting events to the shell in order; if it is busy, tries again shortly.
    fn drain_events(shell: &Rc<RefCell<Shell>>, waiting: &Waiting) {
        while !waiting.borrow().is_empty() {
            let Ok(mut s) = shell.try_borrow_mut() else {
                let (shell, waiting) = (shell.clone(), waiting.clone());
                CefEngine.after(5, move || drain_events(&shell, &waiting));
                return;
            };
            let next = waiting.borrow_mut().pop_front();
            if let Some(event) = next {
                dispatch_engine_event(&mut s, &event);
            }
        }
    }

    let is_shell_event = |event: &engine_api::Event| {
        matches!(
            event,
            engine_api::Event::Closed { .. }
                | engine_api::Event::UrlChanged { .. }
                | engine_api::Event::TitleChanged { .. }
                | engine_api::Event::FaviconChanged { .. }
                | engine_api::Event::AudioChanged { .. }
                | engine_api::Event::PageLive { .. }
                | engine_api::Event::KeepPressed { .. }
                | engine_api::Event::NotePressed { .. }
                | engine_api::Event::Download(_)
                | engine_api::Event::FormInputChanged { .. }
                | engine_api::Event::Login { .. }
                | engine_api::Event::LocationWanted { .. }
                | engine_api::Event::ShortcutQuit
                | engine_api::Event::AppClosing
                | engine_api::Event::AgentResult { .. }
                | engine_api::Event::PopupDeactivated { .. }
                | engine_api::Event::PageActivated { .. }
                | engine_api::Event::PageDeactivated { .. }
                | engine_api::Event::Command { .. }
                | engine_api::Event::NewWindowRequested { .. }
                | engine_api::Event::PopupAdopted { .. }
                | engine_api::Event::OpenRequested { .. }
                | engine_api::Event::ExtensionTab { .. }
        )
    };

    engine.set_event_sink(move |event| {
        let sleeping_noise = match &event {
            engine_api::Event::UrlChanged { view, .. }
            | engine_api::Event::TitleChanged { view, .. }
            | engine_api::Event::FaviconChanged { view, .. } => events_shell
                .try_borrow()
                .map(|s| s.is_sleeping(*view))
                .unwrap_or(false),
            _ => false,
        };
        if sleeping_noise {
            return;
        }
        // An extension popup is not a tab: its page events must not make one in the UI.
        let popup_noise = match &event {
            engine_api::Event::UrlChanged { view, .. }
            | engine_api::Event::TitleChanged { view, .. }
            | engine_api::Event::FaviconChanged { view, .. }
            | engine_api::Event::LoadingChanged { view, .. }
            | engine_api::Event::AudioChanged { view, .. }
            | engine_api::Event::PageLive { view, .. }
            | engine_api::Event::CoverChanged { view, .. }
            | engine_api::Event::FormInputChanged { view, .. }
            | engine_api::Event::ShieldsCountChanged { view, .. } => events_shell
                .try_borrow()
                .map(|s| s.popup == Some(*view) || s.is_side_panel(*view))
                .unwrap_or(false),
            _ => false,
        };
        if popup_noise {
            return;
        }
        if is_shell_event(&event) {
            // Busy (the engine called back from inside a call of ours): it waits its turn, and is
            // looked at as soon as we are done, not only at the user's next click.
            pending_events_sink.borrow_mut().push_back(event.clone());
            drain_events(&events_shell, &pending_events_sink);
        }
        // `on_url_changed` already tells the UI about a new URL; don't send it twice.
        if matches!(event, engine_api::Event::UrlChanged { .. }) {
            return;
        }
        if let Some(message) = bridge::event_to_ui(&event) {
            CefEngine.send_to_ui(&bridge::to_json(&message));
        }
    });

    let ui_shell = shell.clone();
    let drain_pending = pending_events.clone();
    engine.set_ui_message_sink(move |json| {
        match bridge::parse(&json) {
            Ok(message) => ui_shell.borrow_mut().handle(&mut CefEngine, message),
            Err(reason) => eprintln!("bridge: ignored a malformed message: {reason}"),
        }
        drain_events(&ui_shell, &drain_pending);
    });

    fn schedule_sleep_timer(shell: Rc<RefCell<Shell>>) {
        let timer_shell = shell.clone();
        CefEngine.after(15_000, move || {
            if let Ok(mut s) = timer_shell.try_borrow_mut() {
                s.performance_tick(&mut CefEngine);
            }
            schedule_sleep_timer(timer_shell);
        });
    }
    fn schedule_flush_timer(shell: Rc<RefCell<Shell>>) {
        let timer_shell = shell.clone();
        CefEngine.after(1_000, move || {
            if let Ok(s) = timer_shell.try_borrow() {
                s.flush_session();
            }
            schedule_flush_timer(timer_shell);
        });
    }
    schedule_flush_timer(shell.clone());
    schedule_sleep_timer(shell);
}

/// CEF starts its helper processes (renderer, GPU, ...) from this same program, so they run
/// `main` too. They must never touch the profile: the clear-on-close work would otherwise run
/// while the browser is in use (AUDIT-43).
fn is_helper_process(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|a| a.starts_with("--type="))
}

/// An address the program was asked to open (a command-line argument, a link in another program,
/// another start of the app). Only web pages and local files: nothing that could run script or
/// reach our own pages. A bare path to an existing file becomes a `file://` address.
fn external_address(argument: &str, directory: Option<&Path>) -> Option<String> {
    let argument = argument.trim();
    if argument.is_empty() || argument.len() > 8192 || argument.chars().any(char::is_control) {
        return None;
    }
    let lower = argument.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")
    {
        return Some(argument.to_string());
    }
    // `scheme:` of anything else (javascript:, data:, constellations://, chrome:, mailto:...) is refused;
    // `C:\file` on Windows is a path.
    let drive_path = cfg!(windows) && argument.as_bytes().get(1) == Some(&b':');
    if argument.starts_with('-') || (argument.contains(':') && !drive_path) {
        return None;
    }
    let mut path = PathBuf::from(argument);
    if path.is_relative() {
        path = directory?.join(path);
    }
    if !path.is_file() {
        return None;
    }
    file_address(&path.canonicalize().unwrap_or(path))
}

/// `file://` address for a path (letters, digits and `/._~-:` stay, every other byte is %XX).
fn file_address(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    // Windows paths: `\\?\C:\a b` is `file:///C:/a%20b`. On Linux a backslash is a file-name character.
    #[cfg(windows)]
    let text = text
        .strip_prefix(r"\\?\")
        .unwrap_or(text)
        .replace('\\', "/");
    #[cfg(windows)]
    let text = text.as_str();
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        out.push('/');
    }
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'.' | b'_' | b'~' | b'-' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    Some(out)
}

/// The addresses among the command-line arguments of this start.
fn start_addresses() -> Vec<String> {
    let directory = std::env::current_dir().ok();
    std::env::args()
        .skip(1)
        .filter_map(|a| external_address(&a, directory.as_deref()))
        .take(32)
        .collect()
}

/// What CEF's `bootstrap.exe` (named `constellations.exe` once packaged) calls, in the main process
/// and in every helper process. Its signature is `cef_sandbox_win.h`'s.
#[cfg(windows)]
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "C" fn RunWinMain(
    _instance: *mut std::ffi::c_void,
    _command_line: *mut u16,
    _show: i32,
    sandbox_info: *mut std::ffi::c_void,
    _version: *mut std::ffi::c_void,
) -> i32 {
    engine_cef::use_sandbox(sandbox_info.cast());
    main();
    0
}

pub fn main() {
    if let Some(folder) =
        std::env::args().find_map(|a| a.strip_prefix("--cleanup-private=").map(String::from))
    {
        cleanup_private_main(&folder);
    }
    // Linux: the integrated graphics chip unless `--gpu=dedicated` (L-16). Before anything else.
    #[cfg(target_os = "linux")]
    let gpu_note = gpu::apply(&std::env::args().collect::<Vec<_>>());
    let is_helper = is_helper_process(std::env::args());
    #[cfg(target_os = "linux")]
    if !is_helper {
        eprintln!("{gpu_note}");
    }
    let engine_selftest = std::env::args().any(|a| a == "--engine-selftest");
    let ipc_selftest = std::env::args().any(|a| a == "--ipc-selftest");
    let is_private =
        std::env::args().any(|a| a == "--private" || a == "-private" || a == "--incognito");
    let any_selftest = engine_selftest || ipc_selftest;
    let profile_arg =
        std::env::args().find_map(|a| a.strip_prefix("--profile-dir=").map(PathBuf::from));
    let urls_file_arg =
        std::env::args().find_map(|a| a.strip_prefix("--urls-file=").map(PathBuf::from));
    if let Some(p) = &profile_arg {
        dirs::set_override(p.clone());
    } else if any_selftest {
        // A fresh throwaway folder for the shell's own files as well as the engine's.
        let dir = std::env::temp_dir().join(format!("{}-selftest", brand::DATA_DIR));
        if !is_helper {
            let _ = std::fs::remove_dir_all(&dir);
        }
        dirs::set_override(dir);
    }
    let start_profile = profile_arg.clone();
    // The limit on processor cores has to be in place before the first thread or process (N-10).
    if !is_helper && !any_selftest {
        performance::remember_total_cores();
        let wanted = load_settings_or_default(&dirs::config())["cpuCores"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        if wanted > 0 && wanted < performance::total_cores() && !performance::limit_cores(wanted) {
            eprintln!("Couldn't keep to {wanted} processor cores.");
        }
    }
    // "Clear when Constellations closes" (AUDIT-40): the clearing runs once the engine has shut
    // down, and again here at the next start when the last run didn't end cleanly.
    let managed = !is_helper && !is_private && !any_selftest;
    // Linux: settings and caches used to sit with the data (L-11).
    if cfg!(target_os = "linux") && !is_helper && !any_selftest {
        dirs::migrate(&dirs::config(), &dirs::data(), &dirs::cache());
    }
    if managed {
        let profile = profile_dir();
        if privacy::mark_running(&profile) {
            let flags = privacy::Flags::from_settings(&load_settings_or_default(&dirs::config()));
            privacy::forget_sites(&profile, &dirs::cache(), &privacy::forgotten_in(&profile));
            privacy::forget_chromiums_downloads(&profile);
            let report = privacy::clear(&profile, &dirs::cache(), flags);
            if !report.failed.is_empty() {
                eprintln!("Couldn't clear everything: {:?}", report.failed);
            }
        }
    }
    engine_cef::set_translation_models(translate_models::folder());
    playing::start(is_private);
    let result = engine_cef::run(
        move || engine_cef::StartOptions {
            // Self-tests use a throwaway profile so they never touch real data.
            // Private windows use an in-memory profile: no cookies, cache or storage on disk (P3-02).
            profile_dir: if is_private {
                dirs::private_session()
            } else if let Some(p) = start_profile {
                p
            } else {
                profile_dir()
            },
            in_memory: is_private,
            #[cfg(target_os = "linux")]
            location: location::source_in(&load_settings_or_default(&dirs::config())),
            cache_dir: dirs::cache(),
            ui_dir: ui_dir(),
            ui_suffix: if ipc_selftest {
                "#ipc-selftest".into()
            } else {
                match (is_private, labelled_as_test()) {
                    (false, false) => String::new(),
                    (true, false) => "?private=1".into(),
                    (false, true) => "?test=1".into(),
                    (true, true) => "?private=1&test=1".into(),
                }
            },
            // The self-tests measure a window of a known size.
            maximized: !any_selftest
                && settings::opens_maximised(
                    std::env::args(),
                    &load_settings_or_default(&dirs::config()),
                ),
            place: (!any_selftest && !is_private)
                .then(|| read_place(&dirs::data()))
                .flatten(),
            // Not passed as `--load-extension`: Chromium cannot remove those while running.
            // They are started through the private DevTools pipe right after launch instead.
            extension_paths: Vec::new(),
            title: format!(
                "{}{}{}",
                if labelled_as_test() { "TEST - " } else { "" },
                brand::NAME,
                if is_private { " (Private)" } else { "" }
            ),
        },
        move |engine| {
            // Only here: a helper, or a start that hands over to an open copy, would delete what that one is
            // fetching.
            playing::clear_coming(&profile_dir().join(privacy::UNFINISHED));
            if engine_selftest {
                selftest::start(engine);
            } else {
                // Protected video needs Widevine, which Chromium only fetches when asked.
                widevine::ask_once(
                    profile_dir(),
                    is_private
                        || any_selftest
                        || std::env::args().any(|a| a == "--no-widevine-download"),
                );
                connect(
                    engine,
                    is_private,
                    any_selftest,
                    urls_file_arg,
                    start_addresses(),
                );
                #[cfg(target_os = "linux")]
                if !is_private && !any_selftest {
                    desktop_door::open();
                    // Now already, so that the look is there when the UI asks for it.
                    let settings = load_settings_or_default(&dirs::config());
                    system_look::follow(settings["matchSystem"] == true);
                }
                if ipc_selftest {
                    selftest::ipc_timeout(engine);
                }
            }
        },
        move || {
            if managed {
                privacy::mark_closing(&profile_dir());
            }
        },
    );
    match result {
        Ok(engine_cef::Role::Helper(code)) => std::process::exit(code),
        Ok(engine_cef::Role::BrowserFinished) => {
            #[cfg(target_os = "linux")]
            {
                desktop_door::close();
                system_look::close();
            }
            finish_vault_work();
            segdl::close();
            if is_private {
                remove_private_folder(&dirs::private_session());
            }
            if managed && privacy::holds(&profile_dir()) {
                let profile = profile_dir();
                let flags =
                    privacy::Flags::from_settings(&load_settings_or_default(&dirs::config()));
                privacy::forget_sites(&profile, &dirs::cache(), &privacy::to_forget());
                privacy::forget_chromiums_downloads(&profile);
                let report = privacy::on_clean_exit(&profile, &dirs::cache(), flags);
                if !report.failed.is_empty() {
                    eprintln!("Couldn't clear everything: {:?}", report.failed);
                }
            }
            if any_selftest {
                std::process::exit(if selftest::result() == Some(true) {
                    0
                } else {
                    1
                });
            }
        }
        Err(e) => {
            eprintln!("{e}");
            // "Another copy is open" is told on stderr only: a second private window asks for it
            // while one is open, and a dialog there would wait for a click (private_disk.py).
            if !matches!(e, engine_cef::StartError::InitializeFailed) {
                show_start_error(&e.to_string());
            }
            std::process::exit(2);
        }
    }
}

/// Linux: a program started from a menu has no terminal, so a start that fails would look like
/// nothing happened. Show the reason with whichever dialog tool the desktop has (each is given
/// the text as one argument, never through a shell). Other systems print it only.
#[cfg(target_os = "linux")]
fn show_start_error(text: &str) {
    let title = brand::NAME;
    let tools: [(&str, Vec<&str>); 4] = [
        ("kdialog", vec!["--title", title, "--error", text]),
        (
            "zenity",
            vec!["--error", "--no-markup", "--title", title, "--text", text],
        ),
        ("notify-send", vec!["--urgency=critical", title, text]),
        ("xmessage", vec!["-center", text]),
    ];
    for (tool, args) in tools {
        match std::process::Command::new(tool).args(args).status() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            _ => return,
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn show_start_error(_text: &str) {}

/// Default user settings (DESIGN.md §9).
pub fn default_settings() -> serde_json::Value {
    settings::defaults()
}

/// Atomically save settings to disk (EDGE_CASES §1: atomic writes via tmp + rename).
pub fn save_settings_atomic(dir: &Path, settings: &serde_json::Value) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join("settings.json");
    let tmp = dir.join("settings.json.tmp");
    // Always write a complete, valid object (settings.rs): nothing odd reaches the disk.
    let content = serde_json::to_string_pretty(&settings::normalize(settings))
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

/// Load settings from disk or return defaults if missing or corrupted (EDGE_CASES §1).
/// Where the window was when it was closed.
fn read_place(dir: &Path) -> Option<engine_api::Rect> {
    let text = std::fs::read_to_string(dir.join("window.json")).ok()?;
    let [x, y, width, height] = serde_json::from_str(&text).ok()?;
    Some(engine_api::Rect {
        x,
        y,
        width,
        height,
    })
}

fn write_place(dir: &Path, r: engine_api::Rect) {
    let text = serde_json::json!([r.x, r.y, r.width, r.height]).to_string();
    if let Err(e) = std::fs::write(dir.join("window.json"), text) {
        eprintln!("The window's place could not be kept: {e}");
    }
}

pub fn load_settings_or_default(dir: &Path) -> serde_json::Value {
    let target = dir.join("settings.json");
    if !target.exists() {
        return default_settings();
    }
    match std::fs::read_to_string(&target) {
        Ok(text) if text.len() > 256 * 1024 => {
            eprintln!("Warning: settings.json is far too large, using defaults");
            default_settings()
        }
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(val) => settings::normalize(&val),
            Err(e) => {
                eprintln!(
                    "Warning: settings.json corrupted ({e}), creating backup and restoring defaults"
                );
                let bak = dir.join("settings.json.bak");
                let _ = std::fs::rename(&target, &bak);
                default_settings()
            }
        },
        Err(_) => default_settings(),
    }
}

/// A tab saved in session restore (P4-05, P4-07).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub opener_index: Option<usize>,
    #[serde(default)]
    pub space: usize,
    #[serde(default)]
    pub pinned: bool,
    /// The shortcut it was opened from, and the place of a pinned one's star.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// A saved site icon is used only when it looks like one the engine made.
fn usable_icon(icon: &str) -> bool {
    icon.starts_with("data:image/png;base64,") && icon.len() <= 40 * 1024
}

/// The session state preserved across restarts or crashes (P4-05, P4-07).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionData {
    pub tabs: Vec<SavedTab>,
    pub active_tab_index: Option<usize>,
    pub rail_width: i32,
    #[serde(default)]
    pub active_space: usize,
    /// Tabs closed in the last 24 hours, so Ctrl+Shift+T still works after a restart.
    #[serde(default)]
    pub closed: Vec<SavedClosed>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedClosed {
    pub url: String,
    pub title: String,
    pub host: String,
    pub closed_at: i64,
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Default for SessionData {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active_tab_index: None,
            rail_width: RAIL_WIDTH,
            active_space: 0,
            closed: Vec::new(),
        }
    }
}

/// So long after it was opened again a page's going elsewhere counts as its own doing, not the user's.
const REOPENED: std::time::Duration = std::time::Duration::from_secs(20);

/// Brave Search adds the id of a conversation to a search, and forgets that after a day. Opened again,
/// the page then drops the search as well. The same search without the id, when that has just happened
/// on the way from `was` to `now`.
fn search_again(was: &str, now: &str) -> Option<String> {
    const SITE: &str = "https://search.brave.com/";
    if !was.starts_with(SITE) || !now.starts_with(SITE) {
        return None;
    }
    let parts = |url: &str| -> Vec<String> {
        let url = url.split('#').next().unwrap_or_default();
        let query = url.split_once('?').map_or("", |(_, q)| q);
        query.split('&').map(str::to_string).collect()
    };
    let id = |p: &String| p.starts_with("conversation=");
    let words = |p: &String| p.starts_with("q=") && p.len() > 2;
    let had = parts(was);
    if !had.iter().any(id) || !had.iter().any(words) || parts(now).iter().any(words) {
        return None;
    }
    let kept: Vec<String> = had.into_iter().filter(|p| !id(p)).collect();
    Some(format!("{}?{}", was.split('?').next()?, kept.join("&")))
}

/// The host of a web address, as history and Chromium's rules know it.
fn history_host(url: &str) -> Option<String> {
    let place = engine_cef::origin_of(url)?;
    let host = place.split("://").last()?;
    let host = match host.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => host,
    };
    Some(host.to_lowercase())
}

pub fn save_session_atomic(dir: &Path, session: &SessionData) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join("session.json");
    let tmp = dir.join("session.json.tmp");
    let content = serde_json::to_string_pretty(session)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

/// An extension's sign-in step: a page that sends the result back to an extension
/// (`redirect_uri=chrome-extension://...`), also inside a login page's `returnTo`. It belongs to
/// one attempt that the extension keeps only until it restarts, so after a restart it can never
/// be finished: the extension answers "this sign-in is no longer in progress".
fn is_extension_sign_in(url: &str) -> bool {
    fn decode_once(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten();
            match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    out.push(v);
                    i += 3;
                }
                None => {
                    out.push(b[i]);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).to_lowercase()
    }
    let raw = url.to_lowercase();
    let once = decode_once(url);
    [&raw, &once]
        .iter()
        .any(|u| u.contains("redirect_uri=chrome-extension"))
}

/// Takes the sign-in steps of extensions out of a saved session (open and closed tabs), and
/// keeps the other tabs' numbers right.
fn drop_extension_sign_ins(session: &mut SessionData) {
    let keep: Vec<bool> = session
        .tabs
        .iter()
        .map(|t| !is_extension_sign_in(&t.url))
        .collect();
    if keep.iter().all(|k| *k) {
        session.closed.retain(|c| !is_extension_sign_in(&c.url));
        return;
    }
    // Old number -> new number, for the tabs that stay.
    let mut new_index = vec![None; keep.len()];
    let mut next = 0;
    for (old, stays) in keep.iter().enumerate() {
        if *stays {
            new_index[old] = Some(next);
            next += 1;
        }
    }
    let mut old = 0;
    session.tabs.retain(|_| {
        old += 1;
        keep[old - 1]
    });
    for tab in &mut session.tabs {
        tab.opener_index = tab
            .opener_index
            .and_then(|o| new_index.get(o).copied().flatten());
    }
    session.active_tab_index = session
        .active_tab_index
        .and_then(|a| match new_index.get(a) {
            Some(Some(n)) => Some(*n),
            // The tab that was on screen is gone: the nearest one before it, or the first.
            _ => (0..a.min(new_index.len()))
                .rev()
                .find_map(|i| new_index[i])
                .or((next > 0).then_some(0)),
        });
    session.closed.retain(|c| !is_extension_sign_in(&c.url));
}

/// Load session data or fall back to defaults, creating a backup if corrupted (EDGE_CASES §1).
pub fn load_session_or_default(dir: &Path) -> SessionData {
    let target = dir.join("session.json");
    if !target.exists() {
        return SessionData::default();
    }
    match std::fs::read_to_string(&target) {
        Ok(text) => match serde_json::from_str::<SessionData>(&text) {
            Ok(mut session) => {
                for url in (session.tabs.iter_mut().map(|t| &mut t.url))
                    .chain(session.closed.iter_mut().map(|c| &mut c.url))
                {
                    *url = bridge::renamed_scheme(std::mem::take(url));
                }
                drop_extension_sign_ins(&mut session);
                session
            }
            Err(e) => {
                eprintln!("Warning: session.json corrupted ({e}), creating backup");
                let bak = dir.join("session.json.bak");
                let _ = std::fs::rename(&target, &bak);
                SessionData::default()
            }
        },
        Err(_) => SessionData::default(),
    }
}

/// Plasma Browser Integration: its Web Store id, and the file its desktop half installs.
const PLASMA_ID: &str = "cimiefiiaegbelhefglklhhakcgmhkai";
const PLASMA_HOST: &str =
    "/etc/chromium/native-messaging-hosts/org.kde.plasma.browser_integration.json";
/// Written once the default extension is in, so that removing it is final.
const DEFAULTS_DONE: &str = "default-extensions-added";

/// An extension package the user has not said yes to yet.
#[derive(Debug)]
enum CrxOffer {
    Address(String),
    File(String),
}

fn schedule_extension_check(after_secs: i64) {
    CefEngine.after(after_secs * 1000, || {
        SHELL_REF.with(|r| {
            if let Some(sh) = r.borrow().as_ref()
                && let Ok(mut s) = sh.try_borrow_mut()
            {
                s.check_extensions();
            }
        });
        schedule_extension_check(5 * 60 * 60);
    });
}

/// With the battery saver at work, background tabs sleep after this long at the latest.
const BATTERY_SLEEP_SECS: i64 = 5 * 60;

/// Whether the battery saver is at work: the `batterySaver` setting and, for "On battery", the plug.
fn battery_saver_on(settings: &serde_json::Value) -> bool {
    match settings["batterySaver"].as_str() {
        Some("Always") => true,
        Some("On battery") => performance::on_battery(),
        _ => false,
    }
}

/// Idle time before background tabs sleep, from the `sleepMinutes` setting (default 10; 0 means
/// never, also on battery).
fn sleep_after_secs(settings: &serde_json::Value, saving: bool) -> Option<i64> {
    let minutes = settings["sleepMinutes"].as_i64().unwrap_or(10);
    let secs = (minutes > 0).then_some(minutes * 60)?;
    Some(if saving {
        secs.min(BATTERY_SLEEP_SECS)
    } else {
        secs
    })
}

/// Tab title for an `constellations://<name>` page.
fn internal_page_title(name: &str) -> String {
    let name = name.trim_matches('/');
    if name == "chat" || name == "ai" {
        return "Assistant".to_string();
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => "New tab".to_string(),
    }
}

/// A private window is its own process with an in-memory profile, so nothing it does can reach
/// the normal profile on disk.
fn open_private_window() {
    match std::env::current_exe() {
        Ok(exe) => {
            if let Err(e) = std::process::Command::new(exe).arg("--private").spawn() {
                eprintln!("Couldn't open a private window: {e}");
            }
        }
        Err(e) => eprintln!("Couldn't find our own program: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_found_by_words_in_its_title_and_address() {
        let find = |q| tab_match(q, "Page B", "https://example.org/Notes");
        assert_eq!(find("page b"), Some(0));
        assert_eq!(find("example.org/no"), Some(0));
        assert_eq!(find("notes page"), Some(1));
        assert_eq!(find("page a"), Some(1)); // "a" is in "page": listed, but after "Page A"
        assert_eq!(find("https"), None);
        assert_eq!(find("page c0"), None);
        assert_eq!(find(""), None);
    }

    #[test]
    fn only_web_pages_and_files_are_opened_from_outside() {
        for ok in [
            "https://example.org/a?b=c#d",
            "HTTP://example.org",
            " http://x.test/ ",
            "file:///tmp/a.html",
        ] {
            assert_eq!(
                external_address(ok, None).as_deref(),
                Some(ok.trim()),
                "{ok}"
            );
        }
        for refused in [
            "",
            "javascript:alert(1)",
            "data:text/html,<b>x</b>",
            "constellations://settings",
            "odyssey-ui://app/index.html",
            "chrome://gpu",
            "about:blank",
            "mailto:a@b.test",
            "--private",
            "-x",
            "ftp://example.org/x",
            "https://a.test/\nb",
            "no-such-file.html",
        ] {
            assert_eq!(
                external_address(refused, Some(Path::new("/"))),
                None,
                "{refused}"
            );
        }
        assert_eq!(external_address(&"a".repeat(9000), None), None);
    }

    #[test]
    #[cfg(not(windows))]
    fn a_path_to_an_existing_file_becomes_a_file_address() {
        let dir = std::env::temp_dir().join(format!("cons-addr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a b&c#d%e.html");
        std::fs::write(&file, "x").unwrap();
        let want = format!(
            "file://{}/a%20b%26c%23d%25e.html",
            dir.canonicalize().unwrap().display()
        );
        // Absolute, and relative to the folder the program was started in.
        assert_eq!(
            external_address(file.to_str().unwrap(), None).as_deref(),
            Some(want.as_str())
        );
        assert_eq!(
            external_address("a b&c#d%e.html", Some(&dir)).as_deref(),
            Some(want.as_str())
        );
        // A folder is not a page; a relative path with nowhere to be relative to is refused.
        assert_eq!(external_address(dir.to_str().unwrap(), None), None);
        assert_eq!(external_address("a b&c#d%e.html", None), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tabs_with_downloads_do_not_sleep() {
        let mut shell = Shell::default();
        let mut shown = Tab::new(1, None);
        shown.last_active = 0;
        let mut dl = Tab::new(2, None);
        dl.last_active = 0;
        shell.tabs.push(shown);
        shell.tabs.push(dl);
        shell.shown = Some(1);
        shell.active_downloads.insert(7, Some(2));
        shell.check_tab_sleeping(&mut CefEngine, 600);
        assert!(
            !shell.tabs[1].sleeping,
            "tab with a download must stay awake"
        );
        shell.active_downloads.clear();
        shell.check_tab_sleeping(&mut CefEngine, 600);
        assert!(shell.tabs[1].sleeping);
    }

    #[test]
    fn both_tabs_side_by_side_stay_awake() {
        let mut shell = Shell::default();
        for id in 1..=3 {
            shell.tabs.push(Tab::new(id, None));
            shell.tabs.last_mut().unwrap().last_active = 0;
        }
        shell.split = Some((1, 2, 0.5));
        shell.shown = Some(2);
        assert_eq!(shell.partner(2), Some(1));
        assert!(shell.on_screen(1) && shell.on_screen(2) && !shell.on_screen(3));
        shell.check_tab_sleeping(&mut CefEngine, 600);
        assert!(!shell.tabs[0].sleeping && !shell.tabs[1].sleeping && shell.tabs[2].sleeping);
        // Another tab is shown: the pair is only remembered.
        shell.shown = Some(3);
        assert!(!shell.on_screen(1) && !shell.on_screen(2));
    }

    #[test]
    fn internal_pages_get_titles() {
        assert_eq!(internal_page_title("settings"), "Settings");
        assert_eq!(internal_page_title("history/"), "History");
    }

    #[test]
    fn relight_last_closed_reopens_the_most_recent() {
        let mut shell = Shell::default();
        for (v, url) in [(1, "https://one.example"), (2, "https://two.example")] {
            shell.tabs.push(Tab::new(v, None));
            shell.tab_urls.insert(v, url.into());
            shell.close_tab(v);
        }
        let (url, _) = shell.relight_last_closed().unwrap();
        assert_eq!(url, "https://two.example");
    }

    #[test]
    fn zoom_steps_through_chrome_levels() {
        let mut shell = Shell::default();
        assert_eq!(shell.zoom_step(1, 1), 1.1);
        assert_eq!(shell.zoom_step(1, 1), 1.25);
        assert_eq!(shell.zoom_step(1, -1), 1.1);
        assert_eq!(shell.zoom_step(1, 0), 1.0);
        assert_eq!(shell.zoom_step(2, -1), 0.9);
    }

    #[test]
    fn sleeping_tab_keeps_its_url() {
        let mut shell = Shell::default();
        let mut t = Tab::new(1, None);
        t.sleeping = true;
        shell.tabs.push(t);
        shell.tab_urls.insert(1, "https://real.example/page".into());
        shell.on_url_changed(1, "about:blank");
        shell.on_title_changed(1, "");
        assert_eq!(shell.tab_urls[&1], "https://real.example/page");
    }

    #[test]
    fn next_tab_stays_in_the_active_space() {
        let mut shell = Shell::default();
        shell.tabs.push(Tab::with_details(1, None, 0, false));
        shell.tabs.push(Tab::with_details(2, None, 1, false));
        shell.tabs.push(Tab::with_details(3, None, 0, false));
        shell.active_space = 0;
        assert_eq!(shell.space_tabs(), vec![1, 3]);
    }

    #[test]
    fn helper_processes_are_told_apart_and_tests_keep_off_the_real_profile() {
        let args = |a: &[&str]| {
            a.iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .into_iter()
        };
        assert!(is_helper_process(args(&["app", "--type=renderer"])));
        assert!(is_helper_process(args(&[
            "app",
            "--type=gpu-process",
            "--x"
        ])));
        assert!(!is_helper_process(args(&["app", "--private"])));
        assert!(profile_dir().starts_with(std::env::temp_dir()));
    }

    #[test]
    fn ai_save_without_key_keeps_the_existing_key() {
        let current = ai::AiConfig {
            api_key: Some("sk-existing".into()),
            ..ai::AiConfig::default()
        };
        let incoming = ai::AiConfig {
            model: "m".into(),
            api_key: None,
            ..ai::AiConfig::default()
        };
        let (merged, change) = apply_ai_config(&current, incoming);
        assert_eq!(change, KeyChange::Keep);
        assert_eq!(merged.api_key.as_deref(), Some("sk-existing"));
        assert_eq!(merged.model, "m");
    }

    #[test]
    fn ai_key_changes_and_lookups() {
        let current = ai::AiConfig {
            key_stored: Some(true),
            ..ai::AiConfig::default()
        };
        let with = |k: &str| ai::AiConfig {
            api_key: Some(k.into()),
            ..ai::AiConfig::default()
        };
        assert_eq!(apply_ai_config(&current, with("  ")).1, KeyChange::Clear);
        let (merged, change) = apply_ai_config(&current, with(" sk-new "));
        assert_eq!(change, KeyChange::Set("sk-new".into()));
        // The new key isn't called saved until the secure store says so.
        assert_eq!((merged.api_key, merged.key_stored), (None, Some(true)));
        // Providers that send no key never touch the secure store.
        for provider in [ai::ProviderKind::None, ai::ProviderKind::Local] {
            let config = ai::AiConfig {
                provider,
                ..ai::AiConfig::default()
            };
            assert_eq!(with_key(config).unwrap().api_key, None);
        }
        // The UI shows a stored key without it having been read.
        assert!(ai::AiSettingsUi::from(&current).has_key);
    }

    #[test]
    fn an_old_key_of_an_unknown_server_goes_to_none() {
        let cloud = |endpoint: &str| ai::AiConfig {
            provider: ai::ProviderKind::Cloud,
            endpoint: endpoint.into(),
            ..ai::AiConfig::default()
        };
        // From before it was noted whose it is, and last the models were on this computer.
        for key_stored in [Some(true), None] {
            let current = ai::AiConfig {
                key_stored,
                api_key: Some("sk-old".into()),
                provider: ai::ProviderKind::Local,
                ..ai::AiConfig::default()
            };
            let (moved, _) = apply_ai_config(&current, cloud("https://new.example/v1"));
            assert_eq!(moved.api_key, None);
            assert_eq!(moved.key_for.as_deref(), Some(""));
        }
        // Used with a server right now: it is that one's, and stays so.
        let current = ai::AiConfig {
            key_stored: Some(true),
            ..cloud("https://one.example/v1")
        };
        let (moved, _) = apply_ai_config(&current, cloud("https://new.example/v1"));
        assert_eq!(moved.key_for.as_deref(), Some("https://one.example"));
        // None at all: nothing to ask for.
        let none = ai::AiConfig {
            key_stored: Some(false),
            ..ai::AiConfig::default()
        };
        let (moved, _) = apply_ai_config(&none, cloud("https://new.example/v1"));
        assert_eq!(with_key(moved).unwrap().api_key, None);
    }

    #[test]
    fn an_ai_key_is_only_for_the_server_it_was_entered_for() {
        let at = |endpoint: &str| ai::AiConfig {
            provider: ai::ProviderKind::Cloud,
            endpoint: endpoint.into(),
            ..ai::AiConfig::default()
        };
        let current = ai::AiConfig {
            api_key: Some("sk-one".into()),
            key_stored: Some(true),
            key_for: Some("https://api.one.example".into()),
            ..at("https://api.one.example/v1")
        };
        // Another path of the same server keeps it, another server or an open line does not get it.
        let (same, _) = apply_ai_config(&current, at("https://api.one.example/v2"));
        assert_eq!(with_key(same).unwrap().api_key.as_deref(), Some("sk-one"));
        for other in [
            "https://evil.example/v1",
            "http://api.one.example/v1",
            "https://api.one.example:8443/v1",
            "",
        ] {
            let (moved, change) = apply_ai_config(&current, at(other));
            assert_eq!(
                (change, &moved.api_key),
                (KeyChange::Keep, &None),
                "{other}"
            );
            assert!(!ai::AiSettingsUi::from(&moved).has_key);
            assert!(with_key(moved.clone()).unwrap_err().contains("belongs to"));
            // Nothing is lost: back at the first server the key is its key again.
            let (back, _) = apply_ai_config(&moved, at("https://api.one.example/v1"));
            assert!(ai::AiSettingsUi::from(&back).has_key);
        }
        // One from before this was noted belongs to the server it is used with.
        let old = ai::AiConfig {
            key_for: None,
            ..current.clone()
        };
        let (old, _) = apply_ai_config(&old, at("https://api.one.example/v1"));
        assert_eq!(old.key_for.as_deref(), Some("https://api.one.example"));
    }

    #[test]
    fn save_and_load_settings_round_trip() {
        let tmp_dir =
            std::env::temp_dir().join(format!("ody_test_settings_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);

        let custom = serde_json::json!({
            "stars": "Drifting",
            "shootingStars": true,
            "accent": "Rose",
            "trail": "Wide",
            "connections": 16
        });

        assert!(save_settings_atomic(&tmp_dir, &custom).is_ok());
        let loaded = load_settings_or_default(&tmp_dir);
        assert_eq!(loaded["accent"], "Rose");
        assert_eq!(loaded["stars"], "Drifting");
        assert_eq!(loaded["shootingStars"], true);
        assert_eq!(loaded["trail"], "Wide");
        assert_eq!(loaded["connections"], 16);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn corrupted_settings_recovers_defaults_and_makes_backup() {
        let tmp_dir = std::env::temp_dir().join(format!("ody_test_corrupt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let target = tmp_dir.join("settings.json");
        std::fs::write(&target, "{ corrupted invalid json content ...").unwrap();

        let loaded = load_settings_or_default(&tmp_dir);
        assert_eq!(loaded, default_settings());

        let bak = tmp_dir.join("settings.json.bak");
        assert!(bak.exists(), "settings.json.bak should be created");
        assert_eq!(
            std::fs::read_to_string(&bak).unwrap(),
            "{ corrupted invalid json content ..."
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn closing_parent_reattaches_children_to_grandparent() {
        let mut shell = Shell::default();
        shell.tabs.push(Tab::new(1, None));
        shell.tabs.push(Tab::new(2, Some(1)));
        shell.tabs.push(Tab::new(3, Some(2)));
        shell.tabs.push(Tab::new(4, Some(1)));

        // Close tab 2 (child of 1): tab 3 should now have opener Some(1)
        shell.close_tab(2);
        assert_eq!(shell.tabs.len(), 3);
        assert_eq!(
            shell.tabs.iter().find(|t| t.view == 3).unwrap().opener,
            Some(1)
        );
        assert_eq!(
            shell.tabs.iter().find(|t| t.view == 4).unwrap().opener,
            Some(1)
        );

        // Close tab 1 (root): tabs 3 and 4 should now have opener None (root level)
        shell.close_tab(1);
        assert_eq!(shell.tabs.len(), 2);
        assert_eq!(
            shell.tabs.iter().find(|t| t.view == 3).unwrap().opener,
            None
        );
        assert_eq!(
            shell.tabs.iter().find(|t| t.view == 4).unwrap().opener,
            None
        );
    }

    #[test]
    fn private_mode_leaves_no_files_on_disk() {
        let tmp = std::env::temp_dir().join(format!("ody_priv_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        let mut shell = Shell {
            is_private: true,
            ..Shell::default()
        };

        let custom = serde_json::json!({
            "stars": "Drifting",
            "accent": "Lilac"
        });
        shell.handle(&mut CefEngine, FromUi::SaveSettings { settings: custom });

        assert!(
            !tmp.exists(),
            "Private mode must not create directories or save settings to disk"
        );
    }

    #[test]
    fn private_mode_never_writes_history() {
        let mut shell = Shell {
            is_private: true,
            history: None,
            ..Shell::default()
        };

        shell.on_url_changed(1, "https://private-example.com");
        shell.on_title_changed(1, "Private Page");
        assert!(shell.tab_visit_id.is_empty());
        assert!(shell.history.is_none());
    }

    #[test]
    fn closing_tab_records_closed_tab_and_relight_restores_it() {
        let mut shell = Shell::default();
        shell.tabs.push(Tab::new(1, None));
        shell
            .tab_urls
            .insert(1, "https://tides.example/tables".into());
        shell.tab_titles.insert(1, "Tide tables".into());

        // Close the tab
        let closed = shell.close_tab(1);
        assert!(closed.is_some());
        let rec = closed.unwrap();
        assert_eq!(rec.title, "Tide tables");
        assert_eq!(rec.url, "https://tides.example/tables");
        assert_eq!(rec.host, "tides.example");
        assert_eq!(shell.closed_tabs.len(), 1);

        let infos = shell.closed_tab_infos();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].title, "Tide tables");
        assert_eq!(infos[0].host, "tides.example");

        // Relight closed tab
        let closed_id = rec.id;
        let restored = shell.relight_closed_tab(closed_id);
        assert!(restored.is_some());
        let (url, opener) = restored.unwrap();
        assert_eq!(url, "https://tides.example/tables");
        assert_eq!(opener, None);

        // The closed tab should now be removed from closed_tabs
        assert_eq!(shell.closed_tabs.len(), 0);
    }

    #[test]
    fn closed_tabs_expire_after_24_hours() {
        let mut shell = Shell::default();
        shell.tabs.push(Tab::new(10, None));
        shell.tab_urls.insert(10, "https://old.example".into());
        shell.tab_titles.insert(10, "Old page".into());

        shell.close_tab(10);
        assert_eq!(shell.closed_tabs.len(), 1);

        // Manually age the closed tab beyond 24 hours (86,400s + 1s)
        shell.closed_tabs[0].closed_at -= 86401;

        // When another tab is closed, expired ones are evicted
        shell.tabs.push(Tab::new(11, None));
        shell.tab_urls.insert(11, "https://new.example".into());
        shell.close_tab(11);

        assert_eq!(shell.closed_tabs.len(), 1);
        assert_eq!(shell.closed_tabs[0].url, "https://new.example");
    }

    #[test]
    fn pages_closing_with_the_app_are_not_recorded_or_saved() {
        let mut shell = Shell::default();
        shell.tabs.push(Tab::new(30, None));
        shell.tab_urls.insert(30, "https://closing.example".into());
        shell.quitting = true;
        assert!(
            shell.close_tab(30).is_none(),
            "no closed-tab record while quitting"
        );
        assert!(shell.closed_tabs.is_empty());
        assert!(
            !shell.persist_dirty.get(),
            "nothing is queued for the session file"
        );
    }

    #[test]
    fn private_mode_never_records_closed_tabs() {
        let mut shell = Shell {
            is_private: true,
            ..Shell::default()
        };
        shell.tabs.push(Tab::new(20, None));
        shell.tab_urls.insert(20, "https://secret.example".into());
        shell.tab_titles.insert(20, "Secret".into());

        let closed = shell.close_tab(20);
        assert!(closed.is_none());
        assert!(shell.closed_tabs.is_empty());
    }

    #[test]
    fn save_and_load_session_round_trip() {
        let tmp_dir = std::env::temp_dir().join(format!("ody_test_session_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);

        let session = SessionData {
            tabs: vec![
                SavedTab {
                    app: String::new(),
                    place: None,
                    url: "https://example.com".into(),
                    title: "Example Domain".into(),
                    opener_index: None,
                    space: 0,
                    pinned: false,
                    icon: None,
                },
                SavedTab {
                    app: String::new(),
                    place: None,
                    url: "https://sub.example.com".into(),
                    title: "Sub Page".into(),
                    opener_index: Some(0),
                    space: 1,
                    pinned: true,
                    icon: None,
                },
            ],
            active_tab_index: Some(1),
            rail_width: 264,
            active_space: 1,
            closed: vec![SavedClosed {
                url: "https://closed.example".into(),
                title: "Closed".into(),
                host: "closed.example".into(),
                closed_at: 1,
            }],
        };

        assert!(save_session_atomic(&tmp_dir, &session).is_ok());
        let loaded = load_session_or_default(&tmp_dir);
        assert_eq!(loaded, session);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn corrupted_session_recovers_gracefully_and_makes_backup() {
        let tmp_dir =
            std::env::temp_dir().join(format!("ody_test_corrupt_sess_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let target = tmp_dir.join("session.json");
        std::fs::write(&target, "{ corrupted session content ...").unwrap();

        let loaded = load_session_or_default(&tmp_dir);
        assert_eq!(loaded, SessionData::default());

        let bak = tmp_dir.join("session.json.bak");
        assert!(bak.exists(), "session.json.bak should be created");
        assert_eq!(
            std::fs::read_to_string(&bak).unwrap(),
            "{ corrupted session content ..."
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn preserves_tab_tree_hierarchy_across_session_restore() {
        let mut shell = Shell::default();
        shell.tabs.push(Tab::new(100, None));
        shell.tab_urls.insert(100, "https://root.com".into());
        shell.tab_titles.insert(100, "Root".into());

        shell.tabs.push(Tab::new(101, Some(100)));
        shell.tab_urls.insert(101, "https://child.com".into());
        shell.tab_titles.insert(101, "Child".into());

        shell.shown = Some(101);
        shell.rail_width = 264;

        let session = shell.to_session_data();
        assert_eq!(session.tabs.len(), 2);
        assert_eq!(session.tabs[0].opener_index, None);
        assert_eq!(session.tabs[1].opener_index, Some(0));
        assert_eq!(session.active_tab_index, Some(1));
        assert_eq!(session.rail_width, 264);
        assert_eq!(session.active_space, 0);
    }

    fn sample_closed() -> SavedClosed {
        SavedClosed {
            url: String::new(),
            title: String::new(),
            host: String::new(),
            closed_at: 0,
        }
    }

    fn saved(url: &str, opener: Option<usize>) -> SavedTab {
        SavedTab {
            app: String::new(),
            place: None,
            url: url.into(),
            title: String::new(),
            opener_index: opener,
            space: 0,
            pinned: false,
            icon: None,
        }
    }

    const SIGN_IN: &str = "https://claude.ai/oauth/authorize?code=true&client_id=x&response_type=code&redirect_uri=chrome-extension%3A%2F%2Fabc%2Foauth_callback.html&state=s";
    const LOGIN_FIRST: &str = "https://claude.ai/login?selectAccount=true&from=logout&returnTo=%2Foauth%2Fauthorize%3Fclient_id%3Dx%26redirect_uri%3Dchrome-extension%253A%252F%252Fabc%252Foauth_callback.html";

    #[test]
    fn an_extensions_sign_in_step_is_recognised_and_other_pages_are_not() {
        assert!(is_extension_sign_in(SIGN_IN));
        assert!(is_extension_sign_in(LOGIN_FIRST));
        assert!(!is_extension_sign_in("https://claude.ai/new"));
        assert!(!is_extension_sign_in(
            "https://example.org/oauth/authorize?redirect_uri=https%3A%2F%2Fexample.org%2Fcb"
        ));
        assert!(!is_extension_sign_in("https://example.org/?q=redirect_uri"));
    }

    #[test]
    fn a_search_outlives_its_conversation() {
        let was = "https://search.brave.com/ask?q=how+far&conversation=09fd&source=web";
        let kept = Some("https://search.brave.com/ask?q=how+far&source=web".to_string());
        assert_eq!(search_again(was, "https://search.brave.com/ask"), kept);
        assert_eq!(search_again(was, "https://search.brave.com/"), kept);
        for (was, now) in [
            (was, "https://search.brave.com/search?q=else"),
            (was, "https://example.com/"),
            (
                "https://search.brave.com/ask?q=x",
                "https://search.brave.com/",
            ),
            (
                "https://search.brave.com/ask?conversation=1",
                "https://search.brave.com/",
            ),
        ] {
            assert_eq!(search_again(was, now), None, "{was} {now}");
        }
    }

    #[test]
    fn stale_sign_in_tabs_are_not_restored_and_the_others_keep_their_places() {
        let mut session = SessionData {
            tabs: vec![
                saved("https://a.example/", None),    // 0
                saved(SIGN_IN, Some(0)),              // 1 gone
                saved("https://b.example/", Some(1)), // 2 its opener is gone
                saved(LOGIN_FIRST, None),             // 3 gone
                saved("https://c.example/", Some(2)), // 4
            ],
            active_tab_index: Some(3),
            rail_width: 264,
            active_space: 0,
            closed: vec![
                SavedClosed {
                    url: SIGN_IN.into(),
                    title: String::new(),
                    ..sample_closed()
                },
                SavedClosed {
                    url: "https://old.example/".into(),
                    title: String::new(),
                    ..sample_closed()
                },
            ],
        };
        drop_extension_sign_ins(&mut session);
        let urls: Vec<&str> = session.tabs.iter().map(|t| t.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://a.example/",
                "https://b.example/",
                "https://c.example/"
            ]
        );
        assert_eq!(session.tabs[1].opener_index, None);
        assert_eq!(session.tabs[2].opener_index, Some(1));
        // The one on screen was removed: the nearest before it.
        assert_eq!(session.active_tab_index, Some(1));
        assert_eq!(session.closed.len(), 1);
        assert_eq!(session.closed[0].url, "https://old.example/");

        // Nothing to drop: nothing changes.
        let before = session.clone();
        drop_extension_sign_ins(&mut session);
        assert_eq!(session, before);

        // Only sign-ins: an empty session, no active tab.
        let mut only = SessionData {
            tabs: vec![saved(SIGN_IN, None)],
            active_tab_index: Some(0),
            ..before
        };
        only.closed.clear();
        drop_extension_sign_ins(&mut only);
        assert!(only.tabs.is_empty());
        assert_eq!(only.active_tab_index, None);
    }

    /// G5: a free star is joined only to what was really opened from it or what it was opened from;
    /// in the trail a branch goes on as before.
    #[test]
    fn closing_a_tab_joins_nothing_new_to_a_free_star() {
        let mut shell = Shell {
            is_private: true,
            ..Shell::default()
        };
        // 1 pinned > 2 > 3, and in the trail 4 > 5 > 6; 7 pinned was opened from 5; 8 is the
        // tab of a shortcut, and 9 was opened from it.
        let opened_by = |v: ViewId| match v {
            2 | 3 | 5 | 6 => Some(v - 1),
            7 => Some(5),
            9 => Some(8),
            _ => None,
        };
        for v in 1..=9 {
            let opener = opened_by(v);
            let mut tab = Tab::with_details(v, opener, 0, v == 1 || v == 7);
            if v == 8 {
                tab.app = "Mail".into();
            }
            shell.tabs.push(tab);
        }
        for closed in [2, 5, 8] {
            shell.close_tab(closed);
        }
        let openers: Vec<_> = shell.tabs.iter().map(|t| (t.view, t.opener)).collect();
        let none = [1, 3, 4, 7, 9].map(|v| (v, None));
        assert!(none.iter().all(|t| openers.contains(t)), "{openers:?}");
        assert!(openers.contains(&(6, Some(4))), "{openers:?}");
    }

    #[test]
    fn a_pinned_tab_gets_the_first_free_place_of_its_space() {
        let mut shell = Shell::default();
        for (view, space, place) in [(1, 0, Some(7)), (2, 0, Some(9)), (3, 1, None)] {
            let mut tab = Tab::with_details(view, None, space, true);
            tab.place = place;
            shell.tabs.push(tab);
        }
        assert_eq!([0, 1].map(|s| shell.free_place(s)), [8, 7]);
    }

    /// Q-46: closing a pinned tab lets its page go and keeps the tab.
    #[test]
    fn a_closed_pinned_tab_keeps_its_place() {
        let mut shell = Shell {
            is_private: true, // writes nothing down
            ..Shell::default()
        };
        for (view, pinned) in [(1, true), (2, true), (3, false)] {
            shell.tabs.push(Tab::with_details(view, None, 0, pinned));
            shell
                .tab_urls
                .insert(view, format!("https://example.com/{view}"));
        }
        shell.tabs[2].opener = Some(1);
        shell.tab_titles.insert(1, "One".into());
        shell.shown = Some(1);
        assert!(shell.keeps_its_place(1) && !shell.keeps_its_place(3));

        assert!(shell.put_pinned_away(1, 9).is_some());
        let order: Vec<_> = shell.tabs.iter().map(|t| (t.view, t.pinned)).collect();
        assert_eq!(order, [(9, true), (2, true), (3, false)]);
        assert!(shell.tabs[0].restore_pending && shell.tabs[0].sleeping);
        assert_eq!(shell.tabs[2].opener, Some(9));
        assert_eq!(shell.shown, None);
        assert_eq!(shell.tab_urls[&9], "https://example.com/1");
        assert_eq!(shell.tab_titles[&9], "One");
        assert!(!shell.tab_urls.contains_key(&1));
        assert!(shell.closed_tabs.is_empty(), "it was not closed");

        shell.tab_urls.remove(&2);
        assert!(!shell.keeps_its_place(2), "nothing to come back to");
        shell.quitting = true;
        assert!(!shell.keeps_its_place(9), "the whole browser is closing");
    }

    #[test]
    fn space_switching_and_pinned_tabs() {
        let mut shell = Shell::default();
        // Space 0: Tab 1
        shell.tabs.push(Tab::with_details(1, None, 0, false));
        // Space 1: Tab 2 (pinned), Tab 3
        shell.tabs.push(Tab::with_details(2, None, 1, true));
        shell.tabs.push(Tab::with_details(3, None, 1, false));
        shell.shown = Some(1);

        // Switch to space 1
        let target = shell.switch_space_state(1);
        assert_eq!(shell.active_space, 1);
        assert_eq!(target, Some(2));
        assert_eq!(shell.shown, Some(2));

        // Switch to space 2 (empty)
        let target2 = shell.switch_space_state(2);
        assert_eq!(shell.active_space, 2);
        assert_eq!(target2, None); // no tab in space 2 yet

        // Session data preserves space and pinned attributes
        let session = shell.to_session_data();
        assert_eq!(session.active_space, 2);
        assert_eq!(session.tabs.len(), 3);
        assert_eq!(session.tabs[1].space, 1);
        assert!(session.tabs[1].pinned);
        assert_eq!(session.tabs[2].space, 1);
        assert!(!session.tabs[2].pinned);
    }

    #[test]
    fn tab_sleeping_idle_and_exclusions() {
        let mut shell = Shell::default();
        // Tab 1: active shown tab
        let mut t1 = Tab::with_details(1, None, 0, false);
        t1.last_active = 0; // old
        shell.tabs.push(t1);
        shell.shown = Some(1);

        // Tab 2: background idle tab (should sleep)
        let mut t2 = Tab::with_details(2, None, 0, false);
        t2.last_active = 0; // old
        shell.tabs.push(t2);

        // Tab 3: pinned tab (never sleep)
        let mut t3 = Tab::with_details(3, None, 0, true);
        t3.last_active = 0;
        shell.tabs.push(t3);

        // Tab 4: audio playing tab (never sleep)
        let mut t4 = Tab::with_details(4, None, 0, false);
        t4.has_audio = true;
        t4.last_active = 0;
        shell.tabs.push(t4);

        // Tab 5: form input tab (never sleep)
        let mut t5 = Tab::with_details(5, None, 0, false);
        t5.has_form_input = true;
        t5.last_active = 0;
        shell.tabs.push(t5);

        // Tab 6: recent tab (not old enough to sleep)
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut t6 = Tab::with_details(6, None, 0, false);
        t6.last_active = now - 60; // only 1 min old
        shell.tabs.push(t6);

        // Run check with timeout of 600s
        shell.check_tab_sleeping(&mut CefEngine, 600);

        assert!(!shell.tabs[0].sleeping, "active tab should never sleep");
        assert!(shell.tabs[1].sleeping, "background idle tab should sleep");
        assert!(!shell.tabs[2].sleeping, "pinned tab should never sleep");
        assert!(!shell.tabs[3].sleeping, "audio tab should never sleep");
        assert!(!shell.tabs[4].sleeping, "form input tab should never sleep");
        assert!(!shell.tabs[5].sleeping, "recent tab should not sleep");

        // Now wake tab 2
        shell.show(&mut CefEngine, 2);
        assert!(!shell.tabs[1].sleeping, "showing sleeping tab wakes it");
        assert_eq!(shell.shown, Some(2));
    }
}
