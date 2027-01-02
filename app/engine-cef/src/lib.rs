//! CEF behind `engine-api`. Everything that touches CEF lives in this crate.
//!
//! Facts from Phase 0 that shape this code (DECISIONS D-003, D-009):
//! - A CEF window hosts at most one Chrome style BrowserView, and refuses a new one once any
//!   BrowserView has been added (P0-04, P1-02). So **each page view lives in its own frameless
//!   Chrome style window**, owned by the main window and placed over the page area. Switching
//!   tabs shows one page window and hides the others.
//! - Our own UI is an Alloy style BrowserView in the main window (no extensions needed there).
//! - Windows needs the app manifest (`app/shell/app.manifest`) or the GPU process crashes.
//!
//! All CEF callbacks and all [`Engine`] calls run on the UI thread, so state is thread-local.

use cef::*;
use engine_api::{
    DownloadInfo, DownloadPhase, Engine, Event, NewWindowKind, PermissionKind, Rect as ViewRect,
    SitePermission, ViewId,
};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod corners;
mod danger;
#[cfg(any(windows, target_os = "linux"))]
mod dtpipe;
mod films;
#[cfg(any(target_os = "linux", test))]
mod ico;
pub use films::{Loaded, Saving};
mod live;
#[cfg(target_os = "linux")]
pub mod location;
mod logins;
mod page_guard;
mod page_script;
#[cfg(target_os = "linux")]
mod sandbox;
mod shape;
mod shields_page;
mod system_proxy;
#[cfg(target_os = "linux")]
mod x11;
/// Other systems have no private DevTools channel: every command says so.
#[cfg(not(any(windows, target_os = "linux")))]
mod dtpipe {
    use serde_json::Value;

    pub fn setup() -> Option<String> {
        None
    }

    pub fn call(_: &str, _: Value, cb: impl FnOnce(Result<Value, String>) + Send + 'static) {
        cb(Err("Not available on this system yet.".into()));
    }

    pub fn call_in(
        _: Option<&str>,
        _: &str,
        _: Value,
        cb: impl FnOnce(Result<Value, String>) + Send + 'static,
    ) {
        cb(Err("Not available on this system yet.".into()));
    }
}
pub mod ui_scheme;

/// What the shell asks the engine to start with.
pub struct StartOptions {
    /// Folder for the profile (cache, cookies, settings written by the engine).
    pub profile_dir: PathBuf,
    /// When true, use an in-memory profile: no cookies, cache or storage written to disk (P3-02).
    pub in_memory: bool,
    /// Where the location comes from that a website gets.
    #[cfg(target_os = "linux")]
    pub location: location::Source,
    /// Folder for what can be fetched again: the web cache and filter lists. The profile folder
    /// itself on Windows; `XDG_CACHE_HOME` on Linux (L-11).
    pub cache_dir: PathBuf,
    /// Folder with our UI (`ui/`). `None` when it's missing: the window then says so.
    pub ui_dir: Option<PathBuf>,
    /// Appended to the UI URL, e.g. `#ipc-selftest` or `?fixture=Main`.
    pub ui_suffix: String,
    /// Window title (the product name; one place, DESIGN.md §11).
    pub title: String,
    /// Whether the window opens maximised.
    pub maximized: bool,
    /// Where the window was and how large, the last time it was not maximised.
    pub place: Option<engine_api::Rect>,
    /// Unpacked extension folders to load at start (`--load-extension`, verified in P0-05).
    pub extension_paths: Vec<String>,
}

/// One keyboard shortcut for the key hook of page windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBinding {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Windows virtual-key code (CEF reports the same codes on every platform).
    pub vk: i32,
    pub command: String,
}

/// Send `Sec-GPC: 1` (Global Privacy Control) with web requests (Settings > Privacy).
/// Ad and tracker blocking. Global: CEF asks about requests on its network (IO) thread, where
/// the per-thread state is empty.
static SHIELDS: std::sync::OnceLock<Arc<shields::Shields>> = std::sync::OnceLock::new();
/// Pages whose blocked count is waiting to be told to the shell.
static COUNT_PENDING: std::sync::Mutex<Vec<ViewId>> = std::sync::Mutex::new(Vec::new());
static GPC_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Take tracking parts out of addresses as pages load (Q-01).
static CLEAN_LINKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The privacy options that Chromium enforces itself (Q-01).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivacyOptions {
    /// Try https first and warn before a page without it.
    pub https_only: bool,
    pub block_third_party_cookies: bool,
    /// Calls between browsers only use the address websites see anyway.
    pub hide_local_address: bool,
    /// The older "do not track" wish: a header, and `navigator.doNotTrack` for scripts.
    pub do_not_track: bool,
    /// Name look-ups: `Some("")` is off, `Some(template)` only through that service, `None` is
    /// Chromium's own choice (encrypted when the network's own service offers it).
    pub secure_dns: Option<String>,
}

/// Linux: the device films are decoded on, when Chromium would look at the wrong one (`gpu.rs`).
#[cfg(target_os = "linux")]
pub static FILM_CHIP: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// True in a private window (set before CEF starts).
static PRIVATE_WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static DTPIPE_SWITCH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
static EXTENSION_PATHS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
/// Where the web cache goes when that isn't inside the profile folder.
static DISK_CACHE_DIR: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Why the engine could not start, in words we can show the user.
#[derive(Debug)]
pub enum StartError {
    /// CEF refused to start, most often because another copy uses the same profile.
    InitializeFailed,
    /// The command line could not be read.
    BadCommandLine,
    /// Linux: there is no X11 or XWayland display to draw on.
    #[cfg(target_os = "linux")]
    NoXDisplay,
    /// Linux: the sandbox cannot start because the system forbids user namespaces (the text says
    /// why).
    #[cfg(target_os = "linux")]
    NoSandbox(String),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::InitializeFailed => write!(
                f,
                "The browser engine could not start. Another copy may already be open."
            ),
            StartError::BadCommandLine => write!(f, "The command line could not be read."),
            #[cfg(target_os = "linux")]
            StartError::NoXDisplay => write!(
                f,
                "No X display was found (DISPLAY is not set). On Wayland, Constellations needs XWayland."
            ),
            #[cfg(target_os = "linux")]
            StartError::NoSandbox(why) => write!(f, "{why}"),
        }
    }
}

/// What a process run turned out to be.
pub enum Role {
    /// A CEF helper process (renderer, GPU, ...) that has finished: exit with this code.
    Helper(i32),
    /// The main browser process: the UI ran and the user closed it.
    BrowserFinished,
}

struct Page {
    window: Option<Window>,
    browser: Option<Browser>,
    bounds: ViewRect,
    visible: bool,
    sleeping: bool,
    saved_url: Option<String>,
    /// Last scroll position the page reported (for restoring after sleep).
    scroll_y: f64,
    restore_scroll: Option<f64>,
    /// A popup (an extension's button popup): where it sits in the main window, in DIP.
    popup: Option<ViewRect>,
    /// We are closing this window (a tab is closed, or the app), not the window manager.
    closing: bool,
    /// When this tab began to load, None once it is done. A page that sends itself on meanwhile
    /// (YouTube does, on a first visit) goes on counting; an address from us starts anew.
    loading_since: Option<std::time::Instant>,
    /// Linux: on screen only so that it draws for a screenshot; unseen and click-through.
    ghost: bool,
    /// The document asked for a dark colour scheme: see `paint_backing` (Linux).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    dark: bool,
    logins: logins::Known,
}

#[derive(Default)]
struct State {
    options: Option<StartOptions>,
    /// Private windows: the off-the-record context their pages live in (AUDIT-45).
    private_context: Option<RequestContext>,
    main: Option<Window>,
    ui: Option<BrowserView>,
    ui_closed: bool,
    pages: HashMap<ViewId, Page>,
    next_id: ViewId,
    /// The page that asked for full screen (a video, a slideshow): it fills the whole window.
    full_page: Option<ViewId>,
    /// The extension side panel that is open, if any.
    side_panel: Option<ViewId>,
    /// Two pages side by side (Q-12): left, right, and where the gap between them is (0 to 1).
    split: Option<(ViewId, ViewId, f32)>,
    /// The window was already full screen when that page asked, so it stays so afterwards.
    was_full_screen: bool,
    cef_downloads: HashMap<u32, DownloadItemCallback>,
    /// Downloads our own downloader takes over: who wants to know that Chromium stopped.
    stopping: HashMap<u32, segdl::Stopped>,
    /// Those it has.
    own_downloads: std::collections::HashSet<u32>,
    /// Those Chromium is done with, one way or another.
    ended_downloads: std::collections::HashSet<u32>,
    /// Downloads whose place is being asked for.
    asked_where: HashMap<u32, Start>,
    /// Addresses the shell itself asked to download.
    own_addresses: HashMap<String, Own>,
    /// Downloads that go into the private folder, with their names.
    private_downloads: HashMap<u32, String>,
    /// URL prefix of our UI folder; only frames under it get the bridge (P1-03).
    ui_prefix: String,
    /// Our interface did not load, and the page that says so is up (`broken.html`). No page window
    /// is shown over it.
    ui_broken: bool,
    /// How often in a row the start page itself did not come.
    ui_failures: u32,
    /// Permission prompts waiting for the user's answer, by prompt id.
    perm_callbacks: HashMap<u64, PermissionPromptCallback>,
    /// Certificate errors waiting for the user's answer, by our own id.
    cert_callbacks: HashMap<u64, Callback>,
    next_cert_id: u64,
    /// Where our UI draws over the page area. Page windows cover the UI, so each of these is cut
    /// out of them (AUDIT-06).
    overlays: Overlays,
    /// How much of the notch is showing, in DIP from the top (0 = not reported yet, so full).
    /// The UI reports it every frame while the notch slides, so the hole in the page windows
    /// follows the animation and the page shows through as the notch moves away.
    notch_height: f32,
    /// Width of the notch in DIP as the UI reports it (0 = not reported yet).
    notch_width: f32,
    /// Keyboard shortcuts for page windows: modifiers + key code -> command id.
    key_bindings: Vec<KeyBinding>,
    /// Where the Helm lies over the pages, and the pages that were told so (`lift_page`).
    helm_over: Option<[f32; 4]>,
    lifted: std::collections::HashSet<ViewId>,
    /// Counts who got the keyboard: a page that is still to get it ([`CefEngine::focus_page_soon`])
    /// gives way to whatever you did since.
    focus_turn: u64,
    /// Screenshot requests in flight: DevTools message id -> its observer registration.
    /// Listeners for one DevTools answer (a screenshot, a page's name), by its message.
    shot_regs: HashMap<i32, Registration>,
}

/// The part of a page the Helm lies over: left, right and upper edge as shares of the page.
fn helm_share(page: &ViewRect, helm: [f32; 4]) -> Option<[f32; 3]> {
    let [left, top, right, bottom] = helm;
    let (x, y, w, h) = (
        page.x as f32,
        page.y as f32,
        page.width as f32,
        page.height as f32,
    );
    let (l, r, t) = ((left - x) / w, (right - x) / w, (top - y) / h);
    let over = w > 0.0 && h > 0.0 && l < 1.0 && r > 0.0 && t < 1.0 && bottom > y;
    // Only what lies at the lower edge: a page this small has no room to move anything up.
    (over && t > 0.5).then(|| [l.max(0.0), r.min(1.0), t])
}

/// What a page keeps at its lower edge stands above the Helm while that lies there. Only the page's
/// own style changes; it can't tell what for.
fn lift_page(id: ViewId) {
    let (room, was) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let helm = s.helm_over;
        let page = s.pages.get(&id).filter(|p| p.visible && p.popup.is_none());
        let room = page.and_then(|p| helm_share(&p.bounds, helm?));
        let was = if room.is_some() {
            !s.lifted.insert(id)
        } else {
            s.lifted.remove(&id)
        };
        (room, was)
    });
    if room.is_none() && !was {
        return;
    }
    let source = include_str!("page_lift.js").trim_end();
    let script = format!("{source}({});", serde_json::json!(room));
    with_browser(id, |b| {
        if let Some(f) = b.main_frame()
            && CefString::from(&f.url()).to_string().starts_with("http")
        {
            f.execute_java_script(Some(&CefString::from(script.as_str())), None, 0);
        }
    });
}

type Sink = Box<dyn FnMut(Event)>;
type UiSink = Box<dyn FnMut(String)>;
type Ready = Box<dyn FnOnce(CefEngine)>;

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
    static UI_SINK: RefCell<Option<UiSink>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static DISPATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ON_READY: RefCell<Option<Ready>> = const { RefCell::new(None) };
}

/// Deliver an event to the shell. Events raised while the shell is handling one (because it
/// called back into the engine) are queued and delivered right after, in order.
fn emit(event: Event) {
    QUEUE.with(|q| q.borrow_mut().push_back(event));
    if DISPATCHING.with(|d| d.replace(true)) {
        return;
    }
    while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
        let sink = SINK.with(|s| s.borrow_mut().take());
        if let Some(mut sink) = sink {
            sink(e);
            SINK.with(|s| {
                let mut s = s.borrow_mut();
                if s.is_none() {
                    *s = Some(sink);
                }
            });
        }
    }
    DISPATCHING.with(|d| d.set(false));
}

/// [`emit`] for the downloader's own threads: the sink lives on the UI thread, and calling `emit`
/// anywhere else drops the event.
fn emit_from_thread(event: Event) {
    let job: Box<dyn FnOnce() + Send> = Box::new(move || emit(event));
    let mut task = SendTask::new(std::sync::Arc::new(std::sync::Mutex::new(Some(job))));
    post_task(ThreadId::UI, Some(&mut task));
}

/// Tells every Chromium process that memory is short, if `view` is still asleep. This is what
/// drops a slept page from the back/forward cache.
fn release_memory(view: ViewId) {
    let asleep = STATE.with(|s| s.borrow().pages.get(&view).is_some_and(|p| p.sleeping));
    if !asleep {
        return;
    }
    with_browser(view, |b| {
        if let Some(host) = b.host()
            && let Some(params) = dictionary_value_create()
        {
            params.set_string(
                Some(&CefString::from("level")),
                Some(&CefString::from("critical")),
            );
            host.execute_dev_tools_method(
                shields_page::next_id(),
                Some(&CefString::from("Memory.simulatePressureNotification")),
                Some(&mut params.clone()),
            );
        }
    });
}

/// While workers are caught (`dtpipe::watch_workers`), Chromium also starts every window a page opens
/// held for a debugger, whatever the filter says (`TargetHandler::ShouldThrottlePopups`). Nobody lets
/// it go: the tab stayed blank and its opener, in the same process, froze under "Debugger paused in
/// another tab". The window waits from the moment it is shown, so one word before that is lost:
/// it is said again. Saying it to a page that does not wait does nothing.
fn let_popup_go(view: ViewId) {
    if !dtpipe::watching() {
        return;
    }
    #[cfg(target_os = "linux")]
    let placed = std::rc::Rc::new(std::cell::Cell::new(false));
    for delay_ms in [0, 50, 200, 600, 1500, 4000] {
        #[cfg(target_os = "linux")]
        let placed = placed.clone();
        let job: Job = Box::new(move || {
            with_browser(view, |b| {
                // Its place first, so that it is there when the page begins.
                #[cfg(target_os = "linux")]
                if !placed.get() {
                    placed.set(location::new_page(b));
                }
                if let Some(host) = b.host() {
                    host.execute_dev_tools_method(
                        shields_page::next_id(),
                        Some(&CefString::from("Runtime.runIfWaitingForDebugger")),
                        None,
                    );
                }
            });
        });
        let mut task = Later::new(std::rc::Rc::new(RefCell::new(Some(job))));
        post_delayed_task(ThreadId::UI, Some(&mut task), delay_ms);
    }
}

/// Width of the side panel, and where it starts below the top of the window (the notch and the
/// panel's own header, `.side-head` in the UI). DIP.
pub const SIDE_PANEL_WIDTH: i32 = 380;
pub const SIDE_PANEL_TOP: i32 = 76;

/// Once the panel's browser exists: the shim first, then the extension's page.
fn load_side_panel(view: ViewId, url: String, shim: String, attempt: u32) {
    let mut ready = false;
    with_browser(view, |b| {
        if let Some(host) = b.host()
            && let Some(params) = dictionary_value_create()
        {
            host.execute_dev_tools_method(
                shields_page::next_id(),
                Some(&CefString::from("Page.enable")),
                None,
            );
            params.set_string(
                Some(&CefString::from("source")),
                Some(&CefString::from(shim.as_str())),
            );
            host.execute_dev_tools_method(
                shields_page::next_id(),
                Some(&CefString::from("Page.addScriptToEvaluateOnNewDocument")),
                Some(&mut params.clone()),
            );
            ready = true;
        }
    });
    let open = STATE.with(|s| s.borrow().pages.get(&view).is_some_and(|p| !p.closing));
    if !open || attempt > 40 {
        return;
    }
    let engine = CefEngine;
    if ready {
        engine.after(150, move || {
            with_browser(view, |b| {
                if let Some(f) = b.main_frame() {
                    f.load_url(Some(&CefString::from(url.as_str())));
                }
            });
        });
    } else {
        engine.after(100, move || load_side_panel(view, url, shim, attempt + 1));
    }
}

/// The room pages leave on the right.
fn side_inset(s: &State) -> i32 {
    if s.side_panel.is_some_and(|id| s.pages.contains_key(&id)) {
        SIDE_PANEL_WIDTH
    } else {
        0
    }
}

/// The gap between two pages side by side; our own window shows there, with the handle.
const SPLIT_GAP: i32 = 8;

/// Where the page `id` starts and how wide it is, in a page area from `x` on, `width` wide.
fn page_span(s: &State, id: ViewId, x: i32, width: i32) -> (i32, i32) {
    let Some((left, right, at)) = s.split else {
        return (x, width.max(1));
    };
    let cut = (width as f32 * at).round() as i32;
    if id == left {
        (x, (cut - SPLIT_GAP / 2).max(1))
    } else if id == right {
        let from = cut + SPLIT_GAP / 2;
        (x + from, (width - from).max(1))
    } else {
        (x, width.max(1))
    }
}

fn maybe_quit() {
    let done = STATE.with(|s| {
        let s = s.borrow();
        s.ui_closed && s.pages.is_empty()
    });
    if done {
        quit_message_loop();
    }
}

#[cfg(windows)]
mod win32 {
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn SetWindowRgn(h: isize, rgn: isize, redraw: i32) -> i32;
        pub fn GetDpiForWindow(h: isize) -> u32;
        pub fn GetWindowLongPtrW(h: isize, index: i32) -> isize;
        pub fn SetWindowLongPtrW(h: isize, index: i32, value: isize) -> isize;
        pub fn SetLayeredWindowAttributes(h: isize, key: u32, alpha: u8, flags: u32) -> i32;
        pub fn GetCursorPos(p: *mut Point) -> i32;
        pub fn GetAncestor(h: isize, flags: u32) -> isize;
        pub fn ShowWindow(h: isize, cmd: i32) -> i32;
        pub fn SetWindowPos(
            h: isize,
            after: isize,
            x: i32,
            y: i32,
            w: i32,
            hh: i32,
            flags: u32,
        ) -> i32;
        pub fn ClientToScreen(h: isize, p: *mut Point) -> i32;
        pub fn GetClientRect(h: isize, r: *mut Rect) -> i32;
        pub fn WindowFromPoint(p: Point) -> isize;
        pub fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
        pub fn EnableWindow(h: isize, enable: i32) -> i32;
        pub fn GetForegroundWindow() -> isize;
        pub fn IsWindowVisible(h: isize) -> i32;
        pub fn SetForegroundWindow(h: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetCurrentProcessId() -> u32;
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        pub fn ExtCreateRegion(transform: *const u8, size: u32, data: *const u8) -> isize;
        pub fn DeleteObject(ho: isize) -> i32;
    }
    pub const GWL_EXSTYLE: i32 = -20;
    pub const WS_EX_LAYERED: isize = 0x0008_0000;
    pub const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    pub const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    pub const LWA_ALPHA: u32 = 2;
}

/// Somewhere our UI shows through the page windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    /// Its edges in the main window, in DIP: not whole ones when the screen is scaled.
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub radius: f32,
    /// Its colour at the edge (0xRRGGBB), if that is one plain colour: its corners are smooth then.
    pub colour: Option<u32>,
    /// Seen over a page in full screen too: that the camera or the microphone is in use.
    pub always: bool,
}

/// What our UI shows over the pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Overlays {
    pub holes: Vec<Hole>,
    /// The colour around the page, if it is one plain colour.
    pub around: Option<u32>,
    /// How large our UI is drawn (1.1 at 110%), the corners of the notch and of the page with it.
    pub size: f32,
    /// Something is sliding. The corners' pictures would trail behind the holes, so there are none.
    pub moving: bool,
}

impl Default for Overlays {
    fn default() -> Overlays {
        Overlays {
            holes: Vec::new(),
            around: None,
            size: 1.0,
            moving: false,
        }
    }
}

/// A page window's shape is set by rectangles, of which Windows makes a region.
#[cfg(windows)]
fn set_window_shape(win: &Window, bands: &[shape::Band], _pointer: &[shape::Band]) -> bool {
    let h = win.window_handle().0 as isize;
    if h == 0 {
        return true;
    }
    // RGNDATA: a header (its size, RDH_RECTANGLES, how many, their bytes, the bounds), then RECTs.
    let mut data: Vec<i32> = vec![32, 1, bands.len() as i32, bands.len() as i32 * 16];
    let right = bands.iter().map(|b| b.x + b.width).max().unwrap_or(0);
    let bottom = bands.iter().map(|b| b.y + b.height).max().unwrap_or(0);
    data.extend([0, 0, right, bottom]);
    for b in bands {
        data.extend([b.x, b.y, b.x + b.width, b.y + b.height]);
    }
    // SAFETY: `data` is a whole RGNDATA of the size given; the window takes over the region,
    // unless it refuses it.
    unsafe {
        let region = win32::ExtCreateRegion(
            std::ptr::null(),
            data.len() as u32 * 4,
            data.as_ptr().cast(),
        );
        if region == 0 {
            return false;
        }
        let set = win32::SetWindowRgn(h, region, 1) != 0;
        if !set {
            win32::DeleteObject(region);
        }
        set
    }
}

#[cfg(target_os = "linux")]
fn set_window_shape(win: &Window, bands: &[shape::Band], pointer: &[shape::Band]) -> bool {
    x11::set_shape(get_xdisplay().cast(), win.window_handle(), bands, pointer)
}

/// Pixels per DIP in this window.
#[cfg(windows)]
fn window_scale(win: &Window) -> f32 {
    let h = win.window_handle().0 as isize;
    // SAFETY: asks about a window; 0 for one that is gone.
    unsafe { win32::GetDpiForWindow(h) }.max(96) as f32 / 96.0
}

#[cfg(target_os = "linux")]
fn window_scale(win: &Window) -> f32 {
    win.display()
        .map_or(1.0, |d| d.device_scale_factor())
        .max(1.0)
}

/// Where a page window is in the main one, in DIP.
struct PageSpan {
    x: i32,
    width: i32,
    height: i32,
    /// How far the main window goes on to the right of this page: the notch is in its corner.
    beyond: i32,
    /// In full screen: only what must never be covered shows through.
    full: bool,
}

/// Cut everything of ours out of a page window. Returns the corners that are to be drawn on it
/// (see `corners.rs`), which has to wait until [`STATE`] is free again.
fn update_page_window_region(
    win: &Window,
    span: &PageSpan,
    s: &State,
    resizable: bool, // Windows resizes from a border outside the window
) -> (Vec<shape::Piece>, f32) {
    let scale = window_scale(win);
    let px = |dip: f32| (dip * scale).round();
    let (w, h) = (px(span.width as f32) as i32, px(span.height as f32) as i32);
    let smooth = |colour: Option<u32>| colour.filter(|_| !s.overlays.moving);
    let around = smooth(s.overlays.around);
    let mut cuts = Vec::with_capacity(s.overlays.holes.len() + 1);
    // The notch, in the top right corner: 224 DIP wide unless the UI says it grew (pinned
    // extensions), as tall as it currently shows (34 when it is all there; none at all when it
    // has slid away: the corner is reached by the pointer's position, see cursor_in_main). Only
    // its bottom left corner is rounded (--r-notch: 0 0 0 14px).
    let or = |n: f32, usual: f32| if n > 0.0 { n } else { usual };
    let shown = or(s.notch_height, 34.0);
    if shown > 0.05 && !span.full {
        cuts.push(shape::Cut {
            left: px((span.width + span.beyond) as f32 - or(s.notch_width, 224.0)),
            top: 0.0,
            right: w as f32 + px(span.beyond as f32),
            bottom: px(shown),
            radius: [0.0, 0.0, 14.0 * s.overlays.size * scale, 0.0],
            colour: around,
        });
    }
    // Our UI's open overlays (Helm, popovers, cards, find bar), reported as they slide.
    let seen = s.overlays.holes.iter().filter(|h| h.always || !span.full);
    cuts.extend(seen.map(|hole| shape::Cut {
        left: px(hole.left - span.x as f32),
        top: px(hole.top),
        right: px(hole.right - span.x as f32),
        bottom: px(hole.bottom),
        radius: [hole.radius * scale; 4],
        colour: smooth(hole.colour),
    }));
    // Rounded left corners (DESIGN.md §4: 16 0 0 16), unless the page starts at the window's edge
    // (floating trail).
    let corner = shape::Corner {
        radius: if span.x == 0 || span.full {
            0.0
        } else {
            16.0 * s.overlays.size * scale
        },
        colour: around,
    };
    let bands = shape::visible(w, h, corner, &cuts);
    // CEF resizes a frameless window from a border inside it, which the page window would cover
    // on three sides: let the pointer through there (4 DIP, `kResizeBorderThickness` in libcef).
    let edge = if resizable { px(4.0) as i32 } else { 0 };
    let pointer = shape::inside(&bands, 0, edge, w - edge, h - edge);
    if !set_window_shape(win, &bands, &pointer) {
        eprintln!("A page window could not be shaped; it may cover the toolbar.");
    }
    (shape::pieces(w, h, corner, &cuts), scale)
}

/// The whole page window: no rounded corners and nothing of ours showing through. A
/// `click_through` one (Linux) lets the pointer pass.
#[cfg(windows)]
fn shape_whole_page(win: &Window, _width: i32, _height: i32, _click_through: bool) {
    let h = win.window_handle().0 as isize;
    if h != 0 {
        unsafe {
            win32::SetWindowRgn(h, 0, 1);
        }
    }
}

#[cfg(target_os = "linux")]
fn shape_whole_page(win: &Window, width: i32, height: i32, click_through: bool) {
    let scale = win
        .display()
        .map_or(1.0, |d| d.device_scale_factor())
        .max(1.0);
    let w = (width as f32 * scale).round() as i32;
    let h = (height as f32 * scale).round() as i32;
    let square = shape::Corner {
        radius: 0.0,
        colour: None,
    };
    let bands = shape::visible(w, h, square, &[]);
    let pointer: &[shape::Band] = if click_through { &[] } else { &bands };
    if !x11::set_shape(get_xdisplay().cast(), win.window_handle(), &bands, pointer) {
        eprintln!("A page window could not be shaped.");
    }
}

/// A page asked for full screen, or gave it up: the window goes full screen and the page covers
/// all of it, our UI included (EDGE_CASES §4). Esc is Chromium's and ends it.
fn set_full_page(id: ViewId, on: bool) {
    let change = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let showing = s
            .pages
            .get(&id)
            .is_some_and(|p| p.visible && p.popup.is_none());
        let main = s.main.clone()?;
        if on && showing && s.full_page.is_none() {
            s.full_page = Some(id);
            s.was_full_screen = main.is_fullscreen() != 0;
            Some((main, true))
        } else if !on && s.full_page == Some(id) {
            s.full_page = None;
            let stay = s.was_full_screen;
            Some((main, stay))
        } else {
            None
        }
    });
    // Outside the borrow: the window reports its new size from inside these calls.
    if let Some((main, full)) = change {
        main.set_fullscreen(full as i32);
        // Linux: the window manager keeps an ordinary window out from under a desktop panel, so
        // the page window has to be full screen itself, or it starts below the panel and loses its
        // bottom edge (`linux_panel.py`). Windows places an owned window wherever it is asked.
        #[cfg(target_os = "linux")]
        let page = STATE.with(|s| s.borrow().pages.get(&id).and_then(|p| p.window.clone()));
        place(id);
        // The side panel hides for a page in full screen and comes back after.
        // So does the page beside it.
        let (panel, split) = STATE.with(|s| {
            let s = s.borrow();
            (s.side_panel, s.split)
        });
        if let Some(panel) = panel {
            place(panel);
        }
        if let Some((left, right, _)) = split {
            place(if left == id { right } else { left });
        }
        // After `place`: the window has its full-screen size by now (CEF pins it to that size).
        #[cfg(target_os = "linux")]
        if let Some(page) = page {
            x11::set_fullscreen(get_xdisplay().cast(), page.window_handle(), on);
            if !on {
                // The window manager puts the old (full-screen) size back when it gets to the
                // request, which is after `place` above: place it again once it has.
                for delay_ms in [100, 500] {
                    place_later(id, delay_ms);
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn place_later(id: ViewId, delay_ms: i64) {
    let job: Job = Box::new(move || place(id));
    let mut task = Later::new(std::rc::Rc::new(RefCell::new(Some(job))));
    post_delayed_task(ThreadId::UI, Some(&mut task), delay_ms);
}

/// The full-screen page is being hidden or closed: end it, in the page too.
fn leave_full_page(id: ViewId) {
    if STATE.with(|s| s.borrow().full_page) != Some(id) {
        return;
    }
    with_browser(id, |b| {
        if let Some(host) = b.host() {
            host.exit_fullscreen(1);
        }
    });
    set_full_page(id, false);
}

/// Whether the main window can be resized by its edges right now.
fn is_resizable(main: &Window) -> bool {
    main.is_maximized() == 0 && main.is_fullscreen() == 0
}

/// Re-cut the holes in every visible page window (overlays moved or appeared).
fn refresh_holes() {
    let mut corners = Vec::new();
    STATE.with(|s| {
        let s = s.borrow();
        let Some(main) = s.main.as_ref() else { return };
        let c = main.client_area_bounds_in_screen();
        // Popups are whole little windows of their own, with nothing of ours showing through.
        // A ghost is not seen at all: `place` shapes it.
        let plain = |(_, p): &(&ViewId, &Page)| p.visible && p.popup.is_none() && !p.ghost;
        for (id, page) in s.pages.iter().filter(plain) {
            let full = s.full_page == Some(*id);
            let Some(win) = page.window.as_ref() else {
                continue;
            };
            let b = page.bounds;
            let (x, width) = if full {
                (0, c.width.max(1))
            } else {
                page_span(&s, *id, b.x, c.width - b.x - side_inset(&s))
            };
            let span = PageSpan {
                x,
                width,
                height: c.height.max(1),
                beyond: c.width - x - width,
                full,
            };
            let found = update_page_window_region(win, &span, &s, !full && is_resizable(main));
            corners.push((*id, win.clone(), found));
        }
    });
    for (id, win, (pieces, scale)) in corners {
        corners::draw(id, &win, &pieces, scale);
    }
}

/// Show a page window (on Linux never animated: see `x11::make_utility_window`).
fn show_page_window(win: &Window) {
    #[cfg(target_os = "linux")]
    {
        // On X11 `show` also activates. Placing runs on every layout change, so showing a page
        // that is already up would take the keyboard away from our UI (typing in the Helm).
        if win.is_visible() != 0 {
            return;
        }
        if !x11::make_utility_window(get_xdisplay().cast(), win.window_handle()) {
            eprintln!("A page window could not be marked as a utility window; it may animate.");
        }
    }
    win.show();
}

thread_local! {
    /// The size each page window should have. Only filled on Linux: CEF pins a window that can't
    /// be resized to its preferred size there (libcef `window_view.cc`), so the new size has to be
    /// the preferred one before the window is moved.
    static PAGE_SIZES: RefCell<HashMap<ViewId, (i32, i32)>> = RefCell::default();
}

thread_local! {
    /// Windows that pages are opening and whose views CEF has not handed over yet, oldest first.
    static PENDING_POPUPS: RefCell<Vec<PendingPopup>> = const { RefCell::new(Vec::new()) };
}

struct PendingPopup {
    opener: ViewId,
    popup_id: i32,
    view: ViewId,
    url: String,
    kind: NewWindowKind,
}

/// Whether a page may have `url` as a window joined to it: web addresses and extension pages.
/// Never our own pages, and no other scheme.
fn may_stay_joined(url: &str) -> bool {
    url.is_empty()
        || [
            "about:",
            "http://",
            "https://",
            "blob:",
            "chrome-extension://",
        ]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

/// Our own pages and the files on this computer are not for web pages to open.
fn may_be_opened_by_a_page(url: &str, opener_url: &str) -> bool {
    !(url.starts_with("odyssey-ui:")
        || url.starts_with("constellations:")
        || (url.starts_with("file:") && !opener_url.starts_with("file:")))
}

/// Whether an unpacked extension's manifest asks for this permission.
fn manifest_asks_for(dir: &str, permission: &str) -> bool {
    std::fs::read_to_string(std::path::Path::new(dir).join("manifest.json"))
        .ok()
        .and_then(|t| {
            serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()
        })
        .and_then(|m| m.get("permissions").cloned())
        .and_then(|p| p.as_array().cloned())
        .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(permission)))
}

/// Makes room for one more page view and returns its id.
fn new_page() -> ViewId {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.next_id += 1;
        let id = s.next_id;
        s.pages.insert(
            id,
            Page {
                window: None,
                browser: None,
                bounds: ViewRect::default(),
                visible: false,
                sleeping: false,
                saved_url: None,
                scroll_y: 0.0,
                restore_scroll: None,
                popup: None,
                ghost: false,
                closing: false,
                loading_since: None,
                dark: false,
                logins: logins::Known::default(),
            },
        );
        id
    })
}

/// A page that has been loading for this long is stuck: reloading it takes new connections.
const STUCK: std::time::Duration = std::time::Duration::from_secs(5);

wrap_completion_callback! {
    struct ReloadAfter { view: ViewId }
    impl CompletionCallback {
        fn on_complete(&self) {
            with_browser(self.view, |b| b.reload());
        }
    }
}

/// A page window reports a new size, which it also does from inside [`place`], while the state is
/// borrowed: its corners are looked at right after.
fn corners_later(id: ViewId) {
    let job: Job = Box::new(move || corners::resized(id));
    let mut task = Later::new(std::rc::Rc::new(RefCell::new(Some(job))));
    post_task(ThreadId::UI, Some(&mut task));
}

/// Move and size a page window.
fn set_window_bounds(id: ViewId, win: &Window, rect: Rect) {
    #[cfg(target_os = "linux")]
    PAGE_SIZES.with(|m| m.borrow_mut().insert(id, (rect.width, rect.height)));
    #[cfg(not(target_os = "linux"))]
    let _ = id;
    win.set_bounds(Some(&rect));
}

/// Put a page window where the shell wants it: client-area DIP → screen DIP.
fn place(id: ViewId) {
    let mut corners = None;
    // Hiding a window can call back into this file at once, so only after the state is let go.
    let mut hide = None;
    STATE.with(|s| {
        let s = s.borrow();
        let (Some(main), Some(page)) = (s.main.as_ref(), s.pages.get(&id)) else {
            return;
        };
        let Some(win) = page.window.as_ref() else {
            return;
        };
        if s.ui_broken {
            hide = Some(win.clone());
            return;
        }
        let c = main.client_area_bounds_in_screen();
        if s.side_panel == Some(id) {
            set_window_bounds(
                id,
                win,
                Rect {
                    x: c.x + (c.width - SIDE_PANEL_WIDTH).max(0),
                    y: c.y + SIDE_PANEL_TOP,
                    width: SIDE_PANEL_WIDTH,
                    height: (c.height - SIDE_PANEL_TOP).max(1),
                },
            );
            // A page in full screen has the whole window to itself.
            if page.visible && s.full_page.is_none() {
                show_page_window(win);
            } else {
                hide = Some(win.clone());
            }
            return;
        }
        if let Some(r) = page.popup {
            // A popup is a small window of its own, not a page filling the area next to the rail.
            set_window_bounds(
                id,
                win,
                Rect {
                    x: c.x + r.x,
                    y: c.y + r.y,
                    width: r.width.max(1),
                    height: r.height.max(1),
                },
            );
            if page.visible {
                show_page_window(win);
            } else {
                hide = Some(win.clone());
            }
            return;
        }
        let full = s.full_page == Some(id);
        let b = if full {
            ViewRect {
                x: 0,
                y: 0,
                width: c.width,
                height: c.height,
            }
        } else {
            page.bounds
        };
        let (px, pw) = if full {
            (0, c.width.max(1))
        } else {
            page_span(&s, id, b.x, c.width - b.x - side_inset(&s))
        };
        let ph = c.height.max(1);
        set_window_bounds(
            id,
            win,
            Rect {
                x: c.x + px,
                y: c.y + b.y,
                width: pw,
                height: ph,
            },
        );
        // The page beside one in full screen makes way for it.
        if page.visible && (full || s.full_page.is_none()) {
            if page.ghost || (full && !s.overlays.holes.iter().any(|h| h.always)) {
                shape_whole_page(win, pw, ph, page.ghost);
                corners = Some((win.clone(), (Vec::new(), 1.0)));
            } else {
                let span = PageSpan {
                    x: px,
                    width: pw,
                    height: ph,
                    beyond: c.width - px - pw,
                    full,
                };
                let found = update_page_window_region(win, &span, &s, !full && is_resizable(main));
                corners = Some((win.clone(), found));
            }
            show_page_window(win);
        } else {
            hide = Some(win.clone());
        }
    });
    if let Some(win) = hide {
        win.hide();
    }
    if let Some((win, (pieces, scale))) = corners {
        corners::draw(id, &win, &pieces, scale);
    }
}

thread_local! {
    static IN_PLACE_ALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn place_all() {
    let reentered = IN_PLACE_ALL.with(|g| {
        if g.get() {
            true
        } else {
            g.set(true);
            false
        }
    });
    if reentered {
        return;
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            IN_PLACE_ALL.with(|g| g.set(false));
        }
    }
    let _guard = Guard;

    STATE.with(|s| {
        let s = s.borrow();
        if let (Some(main), Some(ui)) = (s.main.as_ref(), s.ui.as_ref()) {
            let c = main.client_area_bounds_in_screen();
            let v = View::from(ui);
            v.set_bounds(Some(&Rect {
                x: 0,
                y: 0,
                width: c.width,
                height: c.height,
            }));
            main.layout();
        }
    });
    let ids: Vec<ViewId> = STATE.with(|s| s.borrow().pages.keys().copied().collect());
    for id in ids {
        place(id);
    }
}

fn with_browser(id: ViewId, f: impl FnOnce(&Browser)) {
    let b = STATE.with(|s| s.borrow().pages.get(&id).and_then(|p| p.browser.clone()));
    if let Some(b) = b {
        f(&b);
    }
}

/// The pointer , over our window or not: DIP from the window's top left, and the window's size.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// How far down the screen the window starts.
    pub window_top: f32,
    /// Linux: it is over a page, not over our UI.
    pub on_page: bool,
    /// It is over one of our windows. If not, the position can lie outside the window (and under
    /// XWayland it is the last one seen before it left).
    pub over: bool,
}

/// Whether a close of this page window was started by neither us nor the page (`window.close()`
/// marks the browser ready to be closed first).
#[cfg(target_os = "linux")]
fn asked_by_window_manager(id: ViewId, host: &BrowserHost) -> bool {
    host.is_ready_to_be_closed() == 0
        && STATE.with(|s| {
            s.borrow()
                .pages
                .get(&id)
                .is_some_and(|p| !p.closing && p.popup.is_none())
        })
}

// ---- main window ----------------------------------------------------------------------------

/// What Linux desktops group our windows by (WM_CLASS, and the Wayland app id). The `.desktop`
/// file has to use the same name (L-21). Only Linux asks.
fn name_window(properties: Option<&mut LinuxWindowProperties>) -> i32 {
    let Some(properties) = properties else {
        return 0;
    };
    static NAME: [u16; 14] = wide(b"constellations");
    static CLASS: [u16; 14] = wide(b"Constellations");
    // The binding only hands a borrowed string back to CEF (an owned one arrives empty), so
    // these point at static text that nothing frees.
    let borrowed = |text: &'static [u16]| {
        CefString::from(sys::_cef_string_utf16_t {
            str_: text.as_ptr().cast_mut().cast(),
            length: text.len(),
            dtor: None,
        })
    };
    properties.wayland_app_id = borrowed(&NAME);
    properties.wm_class_name = borrowed(&NAME);
    properties.wm_class_class = borrowed(&CLASS);
    1
}

/// ASCII text as the UTF-16 CEF uses.
const fn wide<const N: usize>(text: &[u8; N]) -> [u16; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = text[i] as u16;
        i += 1;
    }
    out
}

/// Linux: the taskbar and task switcher icon (on Windows it is a resource in the exe).
#[cfg(target_os = "linux")]
fn set_window_icons(window: &Window) {
    const ICON: &[u8] = include_bytes!("../../shell/constellations.ico");
    // One picture per screen scale: (scale, pixels).
    let image = |pictures: &[(f32, u32)]| {
        let image = image_create()?;
        for &(scale, size) in pictures {
            if image.add_png(scale, Some(ico::png(ICON, size)?)) == 0 {
                return None;
            }
        }
        Some(image)
    };
    // CEF takes a window icon only if it is 16 DIP.
    window.set_window_icon(image(&[(1.0, 16), (2.0, 32)]).as_mut());
    window.set_window_app_icon(image(&[(1.0, 256)]).as_mut());
}

fn from_cef(r: &Rect) -> engine_api::Rect {
    engine_api::Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

/// The window's last place on the screens there are now: moved and made smaller until all of it is
/// on the screen that has most of it, or `None` when that screen is gone.
fn placed(p: engine_api::Rect, screens: &[engine_api::Rect]) -> Option<engine_api::Rect> {
    let shared = |s: &engine_api::Rect| {
        let w = (p.x.saturating_add(p.width)).min(s.x + s.width) - p.x.max(s.x);
        let h = (p.y.saturating_add(p.height)).min(s.y + s.height) - p.y.max(s.y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    };
    let s = screens
        .iter()
        .max_by_key(|s| shared(s))
        .filter(|s| shared(s) > 0)?;
    let (width, height) = (
        p.width.max(800).min(s.width),
        p.height.max(600).min(s.height),
    );
    Some(engine_api::Rect {
        x: p.x.clamp(s.x, s.x + s.width - width),
        y: p.y.clamp(s.y, s.y + s.height - height),
        width,
        height,
    })
}

/// Where the window is now, unless it is maximised, in full screen or minimised.
pub fn window_place() -> Option<engine_api::Rect> {
    let main = STATE.with(|s| s.borrow().main.clone())?;
    (is_resizable(&main) && main.is_minimized() == 0).then(|| from_cef(&main.bounds()))
}

wrap_window_delegate! {
    struct MainWindow {
        ui: RefCell<Option<BrowserView>>,
        title: String,
        maximized: bool,
        place: Option<engine_api::Rect>,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1280, height: 800 }
        }
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            // EDGE_CASES §1: smallest allowed window.
            Size { width: 800, height: 600 }
        }
        fn on_layout_changed(&self, _view: Option<&mut View>, _bounds: Option<&Rect>) {
            place_all();
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        // Empty: the preferred size, where the system puts it.
        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            let mut displays = vec![None; display_get_count()];
            display_get_alls(Some(&mut displays));
            let areas: Vec<_> = displays.iter().flatten().map(|d| from_cef(&d.work_area())).collect();
            match self.place.and_then(|p| placed(p, &areas)) {
                Some(r) => Rect { x: r.x, y: r.y, width: r.width, height: r.height },
                None => Rect::default(),
            }
        }

        fn initial_show_state(&self, _window: Option<&mut Window>) -> ShowState {
            if self.maximized { ShowState::MAXIMIZED } else { ShowState::NORMAL }
        }

        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            window.set_background_color(0xFF000000);
            window.set_title(Some(&CefString::from(self.title.as_str())));
            #[cfg(target_os = "linux")]
            set_window_icons(window);
            window.set_to_fill_layout();
            if let Some(ui) = self.ui.borrow().as_ref() {
                window.add_child_view(Some(&mut View::from(ui)));
            }
            window.layout();
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.main = Some(window.clone());
                s.ui = self.ui.borrow().clone();
            });
            window.show();
            place_all();
            if let Some(ready) = ON_READY.with(|r| r.borrow_mut().take()) {
                ready(CefEngine);
            }
        }

        fn on_window_bounds_changed(&self, window: Option<&mut Window>, _bounds: Option<&Rect>) {
            if let Some(w) = window {
                w.layout();
            }
            place_all();
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.ui.borrow_mut() = None;
            STATE.with(|s| s.borrow_mut().main = None);
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            // Tell the shell first (it saves the session), then close every page with the window.
            emit(Event::AppClosing);
            let windows: Vec<Window> = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.pages.values_mut().for_each(|p| p.closing = true);
                s.pages.values().filter_map(|p| p.window.clone()).collect()
            });
            for w in windows {
                w.close();
            }
            let ui = self.ui.borrow();
            match ui.as_ref().and_then(|v| v.browser()).and_then(|b| b.host()) {
                Some(host) => host.try_close_browser(),
                None => 1,
            }
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn linux_window_properties(
            &self,
            _window: Option<&mut Window>,
            properties: Option<&mut LinuxWindowProperties>,
        ) -> i32 {
            name_window(properties)
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
    }
}

wrap_browser_view_delegate! {
    struct UiView {}

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_life_span_handler! {
    struct UiLife {}

    impl LifeSpanHandler {
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            STATE.with(|s| s.borrow_mut().ui_closed = true);
            maybe_quit();
        }
    }
}

wrap_load_handler! {
    struct UiLoad {}

    impl LoadHandler {
        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            let Some(frame) = frame.filter(|f| f.is_main() != 0) else { return };
            if CefString::from(&frame.url()).to_string() != ui_scheme::broken_address() {
                return;
            }
            ui_is_broken(true);
            // A page had the keyboard until now, and its window is hidden.
            CefEngine.to_front();
            if let Some(host) = browser.and_then(|b| b.host()) {
                host.set_focus(1);
            }
        }

        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, http_status_code: i32) {
            let Some(frame) = frame.filter(|f| f.is_main() != 0) else { return };
            if http_status_code == 200 {
                STATE.with(|s| s.borrow_mut().ui_failures = 0);
            } else if CefString::from(&frame.url()).to_string().starts_with(&ui_scheme::prefix()) {
                // The start page is not there. (After an error Chromium's own page ends here too, with
                // another address or none.)
                show_broken();
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            // Never a silent failure (EDGE_CASES §1): log it for debugging.
            eprintln!(
                "UI failed to load: {:?} {} {}",
                sys::cef_errorcode_t::from(error_code),
                error_text.map(CefString::to_string).unwrap_or_default(),
                failed_url.map(CefString::to_string).unwrap_or_default()
            );
            // ERR_ABORTED (-3): another page of ours took its place.
            if frame.is_none_or(|f| f.is_main() == 0) || sys::cef_errorcode_t::from(error_code) as i32 == -3 {
                return;
            }
            // The engine can drop a request in the first moments: ask again, then say so.
            let failures = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.ui_failures += 1;
                s.ui_failures
            });
            if failures <= 20 {
                let start = failures <= 5;
                CefEngine.after(200, move || if start { load_ui("index.html") } else { show_broken() });
            }
        }
    }
}

/// Loads a page of our own in the main window.
fn load_ui(page: &str) {
    let ui = STATE.with(|s| s.borrow().ui.clone());
    if let Some(frame) = ui.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
        frame.load_url(Some(&CefString::from(
            format!("{}{page}", ui_scheme::prefix()).as_str(),
        )));
    }
}

/// Page windows make way for the page that says so, until our interface speaks again.
fn ui_is_broken(broken: bool) {
    if STATE.with(|s| std::mem::replace(&mut s.borrow_mut().ui_broken, broken)) != broken {
        place_all();
    }
}

/// Our interface did not load: say so, with a button to try again, and never leave a window in which
/// Chromium's own address bar could be reached.
fn show_broken() {
    load_ui("broken");
}

wrap_request_handler! {
    struct UiRequest {}

    impl RequestHandler {
        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            _status: TerminationStatus,
            error_code: ::std::os::raw::c_int,
            error_string: Option<&CefString>,
        ) {
            eprintln!(
                "The interface's process ended: {error_code} {}",
                error_string.map(CefString::to_string).unwrap_or_default()
            );
            // Not from inside this call: the process is still being taken down.
            CefEngine.after(100, show_broken);
        }
    }
}

/// Name of the process message our UI sends (renderer → browser).
const BRIDGE_MESSAGE: &str = "odyssey-ui-bridge";
/// Command-line switch that tells renderer processes where our UI lives.
const UI_PREFIX_SWITCH: &str = "odyssey-ui-prefix";
/// The JS function our UI calls; only defined in our UI's main frame.
const BRIDGE_FUNCTION: &str = "odysseyBridge";

fn deliver_ui_message(json: String) {
    let sink = UI_SINK.with(|s| s.borrow_mut().take());
    if let Some(mut sink) = sink {
        sink(json);
        UI_SINK.with(|s| {
            let mut s = s.borrow_mut();
            if s.is_none() {
                *s = Some(sink);
            }
        });
    }
}

wrap_drag_handler! {
    struct UiDrag {}

    impl DragHandler {
        fn on_draggable_regions_changed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            STATE.with(|s| {
                if let Some(main) = s.borrow().main.as_ref() {
                    main.set_draggable_regions(regions);
                }
            });
        }
    }
}

wrap_display_handler! {
    struct UiDisplay {}

    impl DisplayHandler {
        // The player on the Downloads page (`ui/media.js`): the window goes full screen with it.
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            let change = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let main = s.main.clone()?;
                if fullscreen != 0 {
                    s.was_full_screen = main.is_fullscreen() != 0;
                }
                Some((main, fullscreen != 0 || s.was_full_screen))
            });
            // Outside the borrow, as in `set_full_page`.
            if let Some((main, full)) = change {
                main.set_fullscreen(full as i32);
            }
        }
    }
}

wrap_client! {
    struct UiClient {}

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(UiDisplay::new())
        }
        fn drag_handler(&self) -> Option<DragHandler> {
            Some(UiDrag::new())
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(UiLife::new())
        }
        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(UiPermission::new())
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(UiLoad::new())
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(UiRequest::new())
        }
        // Only this client (our UI's browser) listens for bridge messages. Page views use
        // `PageClient`, which has no such handler, so a page can never reach Rust (P1-03).
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let Some(message) = message else { return 0 };
            if source_process != ProcessId::RENDERER
                || CefString::from(&message.name()).to_string() != BRIDGE_MESSAGE
            {
                return 0;
            }
            // Defence in depth: the sending frame must be our UI's main frame.
            let prefix = STATE.with(|s| s.borrow().ui_prefix.clone());
            let from = frame
                .filter(|f| f.is_main() != 0)
                .map(|f| CefString::from(&f.url()).to_string())
                .unwrap_or_default();
            let ok_frame = from.starts_with(&prefix);
            let on_broken_page = from == ui_scheme::broken_address();
            if !ok_frame || prefix.is_empty() {
                eprintln!("bridge: ignored a message from a frame that is not our UI");
                return 1;
            }
            if !on_broken_page {
                ui_is_broken(false);
            }
            if let Some(args) = message.argument_list() {
                deliver_ui_message(CefString::from(&args.string(0)).to_string());
            }
            1
        }
    }
}

// ---- renderer side of the bridge (runs in renderer processes) ------------------------------

wrap_v8_handler! {
    struct BridgeFunction {}

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            exception: Option<&mut CefString>,
        ) -> i32 {
            let text = arguments
                .and_then(|a| a.first().cloned().flatten())
                .filter(|v| v.is_string() != 0)
                .map(|v| CefString::from(&v.string_value()).to_string());
            let Some(text) = text else {
                if let Some(e) = exception {
                    *e = CefString::from("odysseyBridge expects one JSON string");
                }
                return 1;
            };
            let frame = v8_context_get_current_context().and_then(|c| c.frame());
            let msg = process_message_create(Some(&CefString::from(BRIDGE_MESSAGE)));
            if let (Some(frame), Some(mut msg)) = (frame, msg) {
                if let Some(args) = msg.argument_list() {
                    args.set_string(0, Some(&CefString::from(text.as_str())));
                }
                frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            }
            1
        }
    }
}

/// Writes what a netflix.com page asks for in protected video to the debug log (`eme_log.js`).
const EME_LOG: &str = include_str!("eme_log.js");

/// What the page's scripts are told about this computer, before any of them runs.
fn guard_page(context: &mut V8Context) {
    let run = |code: &str| {
        let (mut result, mut exception) = (None, None);
        context.eval(
            Some(&CefString::from(code)),
            Some(&CefString::from("constellations://page")),
            1,
            Some(&mut result),
            Some(&mut exception),
        );
        result
    };
    let Some(rules) = page_guard::received(|| {
        command_line_get_global()
            .map(|c| {
                CefString::from(&c.switch_value(Some(&CefString::from(page_guard::SWITCH))))
                    .to_string()
            })
            .unwrap_or_default()
    }) else {
        return;
    };
    // The website in the address bar decides, also for what other websites show inside it.
    let top = run("(() => { const a = location.ancestorOrigins; return a && a.length ? a[a.length - 1] : self.origin; })()")
        .filter(|v| v.is_string() != 0)
        .map(|v| CefString::from(&v.string_value()).to_string())
        .unwrap_or_default();
    if let Some(script) = rules.script_for(&top) {
        run(&script);
    }
}

/// Tell a frame's process the rules for pages it opens from now on.
fn send_page_rules(frame: &Frame) {
    if let Some(mut message) = process_message_create(Some(&CefString::from(page_guard::SWITCH))) {
        if let Some(args) = message.argument_list() {
            let rules = page_guard::current().to_text();
            args.set_string(0, Some(&CefString::from(rules.as_str())));
        }
        frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    }
}

/// The rules changed: tell every open page's process.
fn page_rules_changed() {
    let browsers: Vec<Browser> = STATE.with(|s| {
        let s = s.borrow();
        s.pages.values().filter_map(|p| p.browser.clone()).collect()
    });
    for frame in browsers.iter().filter_map(|b| b.main_frame()) {
        send_page_rules(&frame);
    }
}

wrap_render_process_handler! {
    struct BridgeRenderer {}

    impl RenderProcessHandler {
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let Some(message) = message else { return 0 };
            if source_process == ProcessId::BROWSER
                && CefString::from(&message.name()).to_string() == page_script::MESSAGE
            {
                if let Some(frame) = frame {
                    page_script::told(frame, message);
                }
                return 1;
            }
            if source_process != ProcessId::BROWSER
                || CefString::from(&message.name()).to_string() != page_guard::SWITCH
            {
                return 0;
            }
            if let Some(args) = message.argument_list() {
                let first = page_guard::receive(&CefString::from(&args.string(0)).to_string());
                // Chromium keeps a process ready for the next website. If the rules changed since it
                // started, the first page in it got the old ones: open that page again.
                if let (Some(old), Some(new), Some(frame)) = (first, page_guard::rules(), frame)
                    && frame.is_main() != 0
                {
                    let url = CefString::from(&frame.url()).to_string();
                    if old.script_for(&url) != new.script_for(&url) {
                        frame.execute_java_script(Some(&CefString::from("location.reload()")), None, 0);
                    }
                }
            }
            1
        }

        fn on_context_released(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            if let Some(context) = context {
                page_script::released(context);
            }
        }

        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            guard_page(context);
            live::guard(context);
            #[cfg(target_os = "linux")]
            {
                location::guard(context);
                location::guard_devtools(frame, context);
            }
            // Netflix diagnostics: the kinds of protected video a netflix.com page asks for.
            let mut result = None;
            let mut exception = None;
            context.eval(
                Some(&CefString::from(EME_LOG)),
                Some(&CefString::from("constellations://eme-log")),
                1,
                Some(&mut result),
                Some(&mut exception),
            );
            if frame.is_main() == 0 {
                return;
            }
            let prefix = command_line_get_global()
                .map(|c| {
                    CefString::from(&c.switch_value(Some(&CefString::from(UI_PREFIX_SWITCH))))
                        .to_string()
                })
                .unwrap_or_default();
            let url = CefString::from(&frame.url()).to_string();
            // Only our UI gets the bridge. Web pages, data: pages, extension pages: never.
            if prefix.is_empty() || !url.starts_with(&prefix) {
                return;
            }
            let Some(global) = context.global() else { return };
            let mut handler = BridgeFunction::new();
            let name = CefString::from(BRIDGE_FUNCTION);
            if let Some(mut f) = v8_value_create_function(Some(&name), Some(&mut handler)) {
                let attr = V8Propertyattribute::from(sys::cef_v8_propertyattribute_t(
                    sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_READONLY.0
                        | sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_DONTDELETE.0,
                ));
                global.set_value_bykey(Some(&name), Some(&mut f), attr);
            }
        }
    }
}

// ---- page views ---------------------------------------------------------------------------

wrap_window_delegate! {
    struct PageWindow {
        id: ViewId,
        view: RefCell<Option<BrowserView>>,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            PAGE_SIZES.with(|m| {
                m.borrow()
                    .get(&self.id)
                    .map(|&(width, height)| Size { width, height })
                    .unwrap_or_default()
            })
        }
        fn on_layout_changed(&self, _view: Option<&mut View>, _bounds: Option<&Rect>) {
            corners_later(self.id);
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            window.set_to_fill_layout();
            if let Some(v) = self.view.borrow().as_ref() {
                window.add_child_view(Some(&mut View::from(v)));
            }
            window.layout();
            STATE.with(|s| {
                if let Some(p) = s.borrow_mut().pages.get_mut(&self.id) {
                    p.window = Some(window.clone());
                }
            });
            #[cfg(target_os = "linux")]
            {
                paint_backing(window, false);
                window.theme_changed();
            }
            place(self.id);
        }
        #[cfg(target_os = "linux")]
        fn on_theme_colors_changed(&self, window: Option<&mut Window>, _chrome_theme: ::std::os::raw::c_int) {
            // A theme change puts the standard colours back.
            let dark = STATE.with(|s| s.borrow().pages.get(&self.id).is_some_and(|p| p.dark));
            if let Some(window) = window {
                paint_backing(window, dark);
            }
        }
        fn on_window_bounds_changed(&self, window: Option<&mut Window>, _bounds: Option<&Rect>) {
            if let (Some(w), Some(v)) = (window, self.view.borrow().as_ref()) {
                let c = w.client_area_bounds_in_screen();
                let view = View::from(v);
                view.set_bounds(Some(&Rect {
                    x: 0,
                    y: 0,
                    width: c.width,
                    height: c.height,
                }));
                w.layout();
                corners_later(self.id);
            }
        }
        fn on_window_activation_changed(&self, _window: Option<&mut Window>, active: ::std::os::raw::c_int) {
            if active == 0 && STATE.with(|s| s.borrow().pages.get(&self.id).is_some_and(|p| p.popup.is_some())) {
                emit(Event::PopupDeactivated { view: self.id });
            } else if active == 0 {
                emit(Event::PageDeactivated { view: self.id });
            }
            // Side by side, the page you click is the one the address bar is about.
            if active != 0
                && STATE.with(|s| s.borrow().split.is_some_and(|(l, r, _)| l == self.id || r == self.id))
            {
                emit(Event::PageActivated { view: self.id });
            }
        }
        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            corners::forget(self.id);
            PAGE_SIZES.with(|m| m.borrow_mut().remove(&self.id));
            *self.view.borrow_mut() = None;
        }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            let view = self.view.borrow();
            match view.as_ref().and_then(|v| v.browser()).and_then(|b| b.host()) {
                Some(host) => {
                    #[cfg(target_os = "linux")]
                    if asked_by_window_manager(self.id, &host) {
                        // Alt+F4 and the like act on the window in front, which is this page:
                        // the person means the browser. Posted: closing it closes this too.
                        CefEngine.after(0, || emit(Event::ShortcutQuit));
                        return 0;
                    }
                    host.try_close_browser()
                }
                None => 1,
            }
        }
        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            0
        }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            0
        }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            0
        }
        // Owned by the main window: above it, moves and minimises with it, no taskbar button.
        fn parent_window(&self, _window: Option<&mut Window>, is_menu: Option<&mut i32>, can_activate_menu: Option<&mut i32>) -> Option<Window> {
            if let Some(m) = is_menu {
                *m = 0;
            }
            if let Some(c) = can_activate_menu {
                *c = 1;
            }
            STATE.with(|s| s.borrow().main.clone())
        }
        fn linux_window_properties(
            &self,
            _window: Option<&mut Window>,
            properties: Option<&mut LinuxWindowProperties>,
        ) -> i32 {
            name_window(properties)
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
    }
}

wrap_browser_view_delegate! {
    struct PageView { id: ViewId }

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
        /// The delegate of a window this page is opening.
        fn delegate_for_popup_browser_view(
            &self,
            _browser_view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            is_devtools: ::std::os::raw::c_int,
        ) -> Option<BrowserViewDelegate> {
            if is_devtools != 0 {
                return None;
            }
            let id = PENDING_POPUPS.with(|p| p.borrow().iter().find(|p| p.opener == self.id).map(|p| p.view))?;
            Some(PageView::new(id))
        }
        /// The view of a window this page opened: put it in a page window like any tab's.
        fn on_popup_browser_view_created(
            &self,
            _browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            is_devtools: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if is_devtools != 0 {
                return 0;
            }
            let Some(view) = popup_browser_view else { return 0 };
            let pending = PENDING_POPUPS.with(|p| {
                let mut p = p.borrow_mut();
                let at = p.iter().position(|p| p.opener == self.id)?;
                Some(p.remove(at))
            });
            let Some(pending) = pending else { return 0 };
            let mut window = PageWindow::new(pending.view, RefCell::new(Some(view.clone())));
            window_create_top_level(Some(&mut window));
            let_popup_go(pending.view);
            emit(Event::PopupAdopted {
                opener: self.id,
                view: pending.view,
                url: pending.url,
                kind: pending.kind,
            });
            1
        }
    }
}

// A one-shot listener for the answer to a screenshot request (DevTools `Page.captureScreenshot`).
// For a full-page capture it first asks for the page size (`Page.getLayoutMetrics`), then captures
// that whole area. Each call has its own number: CEF replaces one that is not above all earlier ones,
// so a made-up high number for the second call broke every later call to that page.
/// Largest side of a full-page picture in pixels, and the tallest page that is captured.
const SHOT_MAX_SIDE: f64 = 2600.0;
const SHOT_MAX_PAGE_HEIGHT: f64 = 9000.0;

/// The tallest picture that keeps its size (Chromium draws no surface over 16384).
pub const SHARP_MAX_HEIGHT: f64 = 16_000.0;

fn send_capture(host: &BrowserHost, id: i32, clip: Option<(f64, f64, f64)>, sharp: bool) {
    let Some(mut params) = dictionary_value_create() else {
        return;
    };
    params.set_string(
        Some(&CefString::from("format")),
        Some(&CefString::from("jpeg")),
    );
    params.set_int(
        Some(&CefString::from("quality")),
        if sharp { 90 } else { 60 },
    );
    if let Some((w, h, scale)) = clip {
        params.set_bool(Some(&CefString::from("captureBeyondViewport")), 1);
        if let Some(mut c) = dictionary_value_create() {
            c.set_double(Some(&CefString::from("x")), 0.0);
            c.set_double(Some(&CefString::from("y")), 0.0);
            c.set_double(Some(&CefString::from("width")), w);
            c.set_double(Some(&CefString::from("height")), h);
            c.set_double(Some(&CefString::from("scale")), scale);
            params.set_dictionary(Some(&CefString::from("clip")), Some(&mut c));
        }
    }
    host.execute_dev_tools_method(
        id,
        Some(&CefString::from("Page.captureScreenshot")),
        Some(&mut params),
    );
}

wrap_dev_tools_message_observer! {
    struct ShotObserver {
        view: ViewId,
        full: bool,
        sharp: bool,
        base: i32,
        // The number of the second call, 0 before it is made.
        second: std::sync::Arc<std::sync::atomic::AtomicI32>,
        report: i32,
    }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            browser: Option<&mut Browser>,
            message_id: ::std::os::raw::c_int,
            success: ::std::os::raw::c_int,
            result: Option<&[u8]>,
        ) {
            // Every listener hears every answer for this page: only act on our own request.
            use std::sync::atomic::Ordering::Relaxed;
            let second = self.second.load(Relaxed);
            if message_id != if second == 0 { self.base } else { second } {
                return;
            }
            let text = result.map(|r| String::from_utf8_lossy(r).into_owned()).unwrap_or_default();
            let host = browser.and_then(|b| b.host());
            // Step 1 of a full-page capture: the page size is known, now capture all of it.
            if self.full && second == 0 {
                let next = shields_page::next_id();
                self.second.store(next, Relaxed);
                let size = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| {
                    let c = v.get("cssContentSize").or_else(|| v.get("contentSize"))?;
                    Some((c.get("width")?.as_f64()?, c.get("height")?.as_f64()?))
                });
                if success != 0
                    && let Some((w, h)) = size
                    && let Some(host) = &host
                {
                    let w = w.clamp(100.0, 4000.0);
                    let (h, scale) = if self.sharp {
                        (h.clamp(100.0, SHARP_MAX_HEIGHT), 1.0)
                    } else {
                        let h = h.clamp(100.0, SHOT_MAX_PAGE_HEIGHT);
                        (h, (SHOT_MAX_SIDE / w.max(h)).min(1.0))
                    };
                    send_capture(host, next, Some((w, h, scale)), self.sharp);
                    return;
                }
                // The size could not be read: fall back to what is on screen.
                if let Some(host) = &host {
                    send_capture(host, next, None, self.sharp);
                    return;
                }
            }
            let json = if success != 0 {
                text
            } else {
                "{\"error\":\"The page could not be captured.\"}".to_string()
            };
            // The listener is not needed any more.
            STATE.with(|s| {
                s.borrow_mut().shot_regs.remove(&self.base);
            });
            emit(Event::AgentResult { view: self.view, id: self.report as u64, json });
        }
    }
}

type AnswerJob = std::rc::Rc<RefCell<Option<Box<dyn FnOnce(serde_json::Value)>>>>;

wrap_dev_tools_message_observer! {
    struct AnswerObserver { message: i32, job: AnswerJob }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            message_id: ::std::os::raw::c_int,
            _success: ::std::os::raw::c_int,
            result: Option<&[u8]>,
        ) {
            if message_id != self.message {
                return;
            }
            STATE.with(|s| {
                s.borrow_mut().shot_regs.remove(&self.message);
            });
            let answer: Option<serde_json::Value> =
                result.and_then(|r| serde_json::from_slice(r).ok());
            let job = self.job.borrow_mut().take();
            if let Some(job) = job {
                job(answer.unwrap_or_default());
            }
        }
    }
}

/// Asks Chromium's own tools about a page. `then` gets `null` without an answer within `patience` ms.
fn ask_tools(
    patience: i64,
    view: Option<ViewId>,
    method: &'static str,
    params: &[(&str, &str)],
    then: impl FnOnce(serde_json::Value) + 'static,
) {
    let job: AnswerJob = std::rc::Rc::new(RefCell::new(Some(Box::new(then))));
    if let Some(view) = view {
        with_browser(view, |b| {
            let (Some(host), Some(mut values)) = (b.host(), dictionary_value_create()) else {
                return;
            };
            for (name, value) in params {
                values.set_string(
                    Some(&CefString::from(*name)),
                    Some(&CefString::from(*value)),
                );
            }
            let message = shields_page::next_id();
            let mut observer = AnswerObserver::new(message, job.clone());
            if let Some(reg) = host.add_dev_tools_message_observer(Some(&mut observer)) {
                STATE.with(|s| s.borrow_mut().shot_regs.insert(message, reg));
                host.execute_dev_tools_method(
                    message,
                    Some(&CefString::from(method)),
                    Some(&mut values),
                );
            }
        });
    }
    CefEngine.after(if view.is_some() { patience } else { 0 }, move || {
        let late = job.borrow_mut().take();
        if let Some(job) = late {
            job(serde_json::Value::Null);
        }
    });
}

/// Chromium's own name for a page (its DevTools target), which extensions with the `debugger`
/// permission see beside the tab's number. Empty when there is no page or no answer within a second.
fn target_name(view: Option<ViewId>, then: impl FnOnce(&str) + 'static) {
    ask_tools(1000, view, "Target.getTargetInfo", &[], |a| {
        then(
            a.pointer("/targetInfo/targetId")
                .and_then(|n| n.as_str())
                .unwrap_or_default(),
        );
    });
}

wrap_life_span_handler! {
    struct PageLife { id: ViewId }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(b) = browser else { return };
            STATE.with(|s| {
                if let Some(p) = s.borrow_mut().pages.get_mut(&self.id) {
                    p.browser = Some(b.clone());
                }
            });
            // Talking to a window that is held at its start would hold it for good: `let_popup_go`.
            #[cfg(target_os = "linux")]
            if !(b.is_popup() != 0 && dtpipe::watching()) {
                location::new_page(b);
            }
        }

        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            popup_id: i32,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let kind = if target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB {
                NewWindowKind::BackgroundTab
            } else if target_disposition == WindowOpenDisposition::NEW_POPUP {
                NewWindowKind::Popup
            } else if target_disposition == WindowOpenDisposition::NEW_WINDOW {
                NewWindowKind::Window
            } else {
                NewWindowKind::ForegroundTab
            };
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let opener_url = frame
                .map(|f| CefString::from(&f.url()).to_string())
                .unwrap_or_default();
            // Pop-ups nobody asked for are blocked (EDGE_CASES §2), and our own pages stay ours.
            if user_gesture == 0 || !may_be_opened_by_a_page(&url, &opener_url) {
                return 1;
            }
            // Never a native popup: the window Chromium makes is handed to the page's view
            // delegate, which puts it in a page window, and it becomes a tab in the Trail.
            if may_stay_joined(&url)
                && let Some(client) = client
            {
                let view = new_page();
                *client = Some(PageClient::new(view));
                if let Some(settings) = settings {
                    settings.background_color = 0xFFFFFFFF;
                }
                PENDING_POPUPS.with(|p| {
                    p.borrow_mut().push(PendingPopup { opener: self.id, popup_id, view, url, kind })
                });
                return 0;
            }
            emit(Event::NewWindowRequested {
                opener: self.id,
                url,
                kind,
                user_gesture: true,
            });
            1
        }

        fn on_before_popup_aborted(&self, _browser: Option<&mut Browser>, popup_id: i32) {
            let gone = PENDING_POPUPS.with(|p| {
                let mut p = p.borrow_mut();
                let at = p.iter().position(|p| p.opener == self.id && p.popup_id == popup_id)?;
                Some(p.remove(at).view)
            });
            if let Some(view) = gone {
                STATE.with(|s| s.borrow_mut().pages.remove(&view));
            }
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            set_full_page(self.id, false);
            shields_page::forget(self.id);
            danger::forget(self.id);
            films::forget(self.id);
            #[cfg(target_os = "linux")]
            location::left(self.id);
            let window = STATE.with(|s| s.borrow_mut().pages.remove(&self.id).and_then(|p| p.window));
            if let Some(w) = window {
                w.close();
            }
            emit(Event::Closed { view: self.id });
            maybe_quit();
        }
    }
}

/// The side of a site icon, and the largest picture kept (a 32 px PNG is a few KB).
const ICON_PIXELS: u32 = 32;
const ICON_MAX_BYTES: usize = 24 * 1024;
/// The picture of what plays.
const COVER_PIXELS: u32 = 160;
const COVER_MAX_BYTES: usize = 160 * 1024;

wrap_download_image_callback! {
    struct PageIcon { id: ViewId, cover: bool }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let (mut width, mut height) = (0, 0);
            let png = image.and_then(|i| i.as_png(1.0, 1, Some(&mut width), Some(&mut height)));
            let url = png.and_then(|png| {
                let mut bytes = vec![0; png.size()];
                if bytes.is_empty() || bytes.len() > (if self.cover { COVER_MAX_BYTES } else { ICON_MAX_BYTES }) || png.data(Some(&mut bytes), 0) != bytes.len() {
                    return None;
                }
                use base64::Engine as _;
                Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
            });
            emit(if self.cover { Event::CoverChanged { view: self.id, url } } else { Event::FaviconChanged { view: self.id, url } });
        }
    }
}

wrap_display_handler! {
    struct PageDisplay { id: ViewId }

    impl DisplayHandler {
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            set_full_page(self.id, fullscreen != 0);
        }

        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.map(|f| f.is_main() != 0) != Some(true) {
                return;
            }
            emit(Event::UrlChanged { view: self.id, url: url.map(CefString::to_string).unwrap_or_default() });
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            emit(Event::TitleChanged { view: self.id, title: title.map(CefString::to_string).unwrap_or_default() });
        }

        // The trail can show site icons (N-05). Our UI never loads anything from a website, so
        // the engine fetches the icon here and hands over a small picture.
        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let urls: Vec<String> = icon_urls.map(|l| std::mem::take(l).into_iter().collect()).unwrap_or_default();
            let web = urls.into_iter().find(|u| u.starts_with("http://") || u.starts_with("https://") || u.starts_with("data:image/"));
            let (Some(url), Some(host)) = (web, browser.and_then(|b| b.host())) else {
                emit(Event::FaviconChanged { view: self.id, url: None });
                return;
            };
            let mut callback = PageIcon::new(self.id, false);
            host.download_image(Some(&CefString::from(url.as_str())), 1, ICON_PIXELS, 0, Some(&mut callback));
        }

        // Pages have no bridge. The small script we inject (FORM_WATCH_JS) reports one boolean
        // through the console; a page could fake it, which would only stop its own tab sleeping.
        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let text = message.map(CefString::to_string).unwrap_or_default();
            if let Some(v) = text.strip_prefix("__ody_form__:") {
                emit(Event::FormInputChanged { view: self.id, has_input: v == "1" });
                return 1;
            }
            if let Some(v) = text.strip_prefix("__ody_login__:") {
                logins::heard(self.id, v);
                return 1;
            }
            #[cfg(target_os = "linux")]
            if let Some(v) = text.strip_prefix(location::SAYS) {
                location::heard(self.id, v);
                return 1;
            }
            if let Some(v) = text.strip_prefix("__ody_agent__:") {
                if v.len() < 200_000
                    && let Some((id, json)) = v.split_once(':')
                    && let Ok(id) = id.parse::<u64>()
                    // Else any frame could hand us a picture as the capture of a page.
                    && id & engine_api::SCRIPT_ANSWER != 0
                {
                    emit(Event::AgentResult { view: self.id, id, json: json.to_string() });
                }
                return 1;
            }
            #[cfg(target_os = "linux")]
            if let Some(v) = text.strip_prefix("__ody_dark__:") {
                set_page_dark(self.id, v == "1");
                return 1;
            }
            if let Some(v) = text.strip_prefix("__ody_scroll__:") {
                let y = v.parse::<f64>().unwrap_or(0.0).max(0.0);
                STATE.with(|s| {
                    if let Some(p) = s.borrow_mut().pages.get_mut(&self.id) {
                        p.scroll_y = y;
                    }
                });
                return 1;
            }
            if let Some(v) = text.strip_prefix(live::SAYS) {
                live::heard(self.id, v);
                return 1;
            }
            if let Some(v) = text.strip_prefix("__ody_audio__:") {
                emit(Event::AudioChanged { view: self.id, playing: v == "1" });
                return 1;
            }
            0
        }
    }
}

/// Reports two booleans through the console: unsubmitted text in a form field, and audio playing
/// (media elements or a running AudioContext created after load). Used to keep tabs awake.
const FORM_WATCH_JS: &str = "(function(){try{var f=false,au=false,ctxs=[];function r(k,v){console.debug('__ody_'+k+'__:'+(v?1:0));}document.addEventListener('input',function(e){var t=e.target;if(t&&(t.tagName==='INPUT'||t.tagName==='TEXTAREA'||t.isContentEditable)&&!f){f=true;r('form',true);}},true);document.addEventListener('submit',function(){if(f){f=false;r('form',false);}},true);var AC=window.AudioContext||window.webkitAudioContext;if(AC){var P=function(){var c=new (Function.prototype.bind.apply(AC,[null].concat([].slice.call(arguments))))();ctxs.push(c);return c;};P.prototype=AC.prototype;window.AudioContext=P;}setInterval(function(){var on=false;var m=document.querySelectorAll('audio,video');for(var i=0;i<m.length;i++){var e=m[i];if(!e.paused&&!e.ended&&!e.muted&&e.volume>0&&e.readyState>2){on=true;break;}}if(!on){for(var j=0;j<ctxs.length;j++){if(ctxs[j].state==='running'){on=true;break;}}}if(on!==au){au=on;r('audio',on);}},2000);var st;addEventListener('scroll',function(){clearTimeout(st);st=setTimeout(function(){console.debug('__ody_scroll__:'+Math.round(window.scrollY));},400);},{passive:true,capture:true});}catch(e){}})();";

/// Chrome hides the background of its content view when CEF hosts it, which leaves every page
/// transparent where it paints nothing itself. The page window's primary background is what shows
/// there: white, or Chrome's dark canvas for a document with a dark colour scheme.
#[cfg(target_os = "linux")]
fn paint_backing(window: &Window, dark: bool) {
    let color = if dark { 0xFF12_1212 } else { 0xFFFF_FFFF };
    window.set_theme_color(
        sys::cef_color_id_t::CEF_ColorPrimaryBackground as i32,
        color,
    );
}

#[cfg(target_os = "linux")]
fn set_page_dark(id: ViewId, dark: bool) {
    let window = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let page = s.pages.get_mut(&id)?;
        if page.dark == dark {
            return None;
        }
        page.dark = dark;
        page.window.clone()
    });
    if let Some(window) = window {
        paint_backing(&window, dark);
        window.theme_changed();
    }
}

/// Reports whether the document uses a dark colour scheme (`color-scheme` on the root element or
/// in a meta tag). A page could fake it, which would only change what shows behind that page.
#[cfg(target_os = "linux")]
const SCHEME_WATCH_JS: &str = "(function(){try{function r(){var e=document.documentElement;if(!e)return;var s=getComputedStyle(e).colorScheme;var m=document.querySelector('meta[name=\"color-scheme\" i]');if(s==='normal'&&m)s=m.content;var d=/\\bdark\\b/.test(s)&&(!/\\blight\\b/.test(s)||matchMedia('(prefers-color-scheme: dark)').matches);console.debug('__ody_dark__:'+(d?1:0));}if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',r);else r();}catch(e){}})();";

wrap_load_handler! {
    struct PageLoad { id: ViewId }

    impl LoadHandler {
        fn on_loading_state_change(&self, _browser: Option<&mut Browser>, is_loading: i32, can_go_back: i32, can_go_forward: i32) {
            STATE.with(|s| {
                if let Some(page) = s.borrow_mut().pages.get_mut(&self.id) {
                    if is_loading == 0 {
                        page.loading_since = None;
                    } else {
                        page.loading_since.get_or_insert_with(std::time::Instant::now);
                    }
                }
            });
            emit(Event::LoadingChanged {
                view: self.id,
                loading: is_loading != 0,
                can_go_back: can_go_back != 0,
                can_go_forward: can_go_forward != 0,
            });
        }

        fn on_load_start(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            // A process that Chromium kept ready may have started with older rules.
            if let Some(f) = &frame {
                send_page_rules(f);
                logins::at_start(self.id, f);
            }
            let Some(f) = frame.filter(|f| f.is_main() != 0) else { return };
            #[cfg(target_os = "linux")]
            location::left(self.id);
            lift_page(self.id);
            films::forget(self.id);
            emit(Event::PageLive { view: self.id, json: String::new() });
            shields_page::at_start(self.id, f);
            #[cfg(target_os = "linux")]
            {
                set_page_dark(self.id, false);
                // Early, so a dark page isn't white while it loads.
                f.execute_java_script(Some(&CefString::from(SCHEME_WATCH_JS)), None, 0);
            }
        }

        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: i32) {
            let Some(f) = frame else { return };
            if f.is_main() == 0 {
                return;
            }
            // Again with the whole document and its style sheets there.
            #[cfg(target_os = "linux")]
            f.execute_java_script(Some(&CefString::from(SCHEME_WATCH_JS)), None, 0);
            let url_str = CefString::from(&f.url()).to_string();
            // A new document starts with no typed input.
            emit(Event::FormInputChanged { view: self.id, has_input: false });
            emit(Event::AudioChanged { view: self.id, playing: false });
            // After a wake, put the page back where it was; otherwise a new document starts at 0.
            let restore = STATE.with(|s| {
                s.borrow_mut().pages.get_mut(&self.id).and_then(|p| {
                    if p.sleeping {
                        return None;
                    }
                    let r = p.restore_scroll.take();
                    p.scroll_y = r.unwrap_or(0.0);
                    r
                })
            });
            if let Some(y) = restore.filter(|y| *y > 0.0) {
                let js = format!("scrollTo(0,{y});setTimeout(function(){{scrollTo(0,{y});}},700);");
                f.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
            }
            f.execute_java_script(Some(&CefString::from(FORM_WATCH_JS)), None, 0);
            shields_page::after_load(self.id, &url_str);
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if frame.map(|f| f.is_main() != 0) != Some(true) {
                return;
            }
            let code = sys::cef_errorcode_t::from(error_code) as i32;
            // ERR_ABORTED (-3) is a navigation we replaced or a download, not a failure.
            if code == -3 {
                return;
            }
            emit(Event::LoadFailed {
                view: self.id,
                url: failed_url.map(CefString::to_string).unwrap_or_default(),
                code,
                text: error_text.map(CefString::to_string).unwrap_or_default(),
            });
        }
    }
}

// The file a person chose in the system's own window. Our UI only asks for the window: it never
// sees or sends a path (`choose_file`).
wrap_run_file_dialog_callback! {
    struct FileChosen { then: std::rc::Rc<dyn Fn(PathBuf)> }

    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, file_paths: Option<&mut CefStringList>) {
            let first = file_paths.and_then(|l| std::mem::take(l).into_iter().next());
            if let Some(path) = first.filter(|p| !p.is_empty()) {
                (self.then)(PathBuf::from(path));
            }
        }
    }
}

wrap_run_file_dialog_callback! {
    struct FilesChosen { then: std::rc::Rc<dyn Fn(Vec<PathBuf>)> }

    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, file_paths: Option<&mut CefStringList>) {
            let all = file_paths.map(|l| std::mem::take(l).into_iter().collect::<Vec<_>>());
            let all: Vec<PathBuf> = all.unwrap_or_default().into_iter().filter(|p| !p.is_empty()).map(PathBuf::from).collect();
            if !all.is_empty() {
                (self.then)(all);
            }
        }
    }
}

/// A download that was not begun by a page.
#[derive(Clone, Debug, Default)]
struct Own {
    /// The site of the page is told where it comes from, as if the link had been followed.
    from_page: bool,
    /// Its place inside the private folder.
    private: Option<PathBuf>,
}

fn begin_own(view: ViewId, url: &str, own: Own) {
    STATE.with(|s| s.borrow_mut().own_addresses.insert(url.to_string(), own));
    with_browser(view, |b| {
        if let Some(host) = b.host() {
            host.start_download(Some(&CefString::from(url)));
        }
    });
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// What stays the same about a download of ours.
struct Known {
    id: u32,
    view: Option<ViewId>,
    url: String,
    name: String,
    path: PathBuf,
    private: bool,
}

/// Passes what our own downloader says about one file on to the shell.
fn own_reports(known: Known) -> segdl::Emit {
    let known = DownloadInfo {
        id: known.id,
        view: known.view,
        url: known.url,
        file_name: known.name,
        path: known.path.to_string_lossy().into_owned(),
        private: known.private,
        ..Default::default()
    };
    Arc::new(move |report| {
        let info = known.clone();
        emit_from_thread(Event::Download(match report {
            segdl::Report::Progress {
                received,
                total,
                speed,
                connections,
                phase,
            } => DownloadInfo {
                received_bytes: received as i64,
                total_bytes: Some(total as i64),
                bytes_per_second: speed as i64,
                connections: connections as u32,
                phase: Some(match phase {
                    segdl::Phase::Running => DownloadPhase::Running,
                    segdl::Phase::Paused => DownloadPhase::Paused,
                    segdl::Phase::Waiting => DownloadPhase::Waiting,
                }),
                ..info
            },
            segdl::Report::Done => DownloadInfo {
                complete: true,
                ..info
            },
            segdl::Report::Cancelled => DownloadInfo {
                cancelled: true,
                ..info
            },
            segdl::Report::Failed { error, kept } => DownloadInfo {
                interrupted: true,
                kept,
                error,
                ..info
            },
        }));
    })
}

/// The Chromium this program is built with.
pub const CHROMIUM: i32 = sys::CHROME_VERSION_MAJOR;

/// "CEF 158.0.7, Chromium 158.0.8127.108".
pub fn version() -> String {
    format!(
        "CEF {}.{}.{}, Chromium {CHROMIUM}.{}.{}.{}",
        sys::CEF_VERSION_MAJOR,
        sys::CEF_VERSION_MINOR,
        sys::CEF_VERSION_PATCH,
        sys::CHROME_VERSION_MINOR,
        sys::CHROME_VERSION_BUILD,
        sys::CHROME_VERSION_PATCH
    )
}

/// What Chromium itself calls itself, for our own downloader: a site may tie a link to it.
fn user_agent() -> String {
    let system = if cfg!(windows) {
        "Windows NT 10.0; Win64; x64"
    } else {
        "X11; Linux x86_64"
    };
    let major = CHROMIUM;
    format!(
        "Mozilla/5.0 ({system}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
    )
}

/// The address a site may know you came from: all of it on the same site, else only the host, and
/// nothing on the way from a secure page to an open one (Chromium's own default).
fn referrer(page: &str, to: &str) -> Option<String> {
    let origin = origin_of(page)?;
    if page.starts_with("https:") && !to.starts_with("https:") {
        return None;
    }
    Some(if origin_of(to).as_deref() == Some(&origin) {
        page.split('#').next().unwrap_or_default().to_string()
    } else {
        format!("{origin}/")
    })
}

/// Calls `then` with the `Cookie` line the profile has for `url`; it may run on another thread.
fn with_cookies(url: &str, then: impl FnOnce(Option<String>) + Send + 'static) {
    let gathered = Arc::new(std::sync::Mutex::new(Gathered {
        found: Vec::new(),
        then: Some(Box::new(then)),
    }));
    let context = private_context().or_else(request_context_get_global_context);
    if let Some(cookies) = context.and_then(|c| c.cookie_manager(None)) {
        let mut visitor = GatherCookies::new(gathered);
        cookies.visit_url_cookies(Some(&url.into()), 1, Some(&mut visitor));
    }
}

type WithCookies = Box<dyn FnOnce(Option<String>) + Send>;

/// Chromium doesn't call the visitor at all when there are no cookies, but it always lets go of it.
struct Gathered {
    found: Vec<String>,
    then: Option<WithCookies>,
}

impl Drop for Gathered {
    fn drop(&mut self) {
        if let Some(then) = self.then.take() {
            then((!self.found.is_empty()).then(|| self.found.join("; ")));
        }
    }
}

/// Our own downloader takes this one over: Chromium stops, and `on_download_updated` says how.
fn stop_engine_download(id: u32, stopped: segdl::Stopped) {
    let running = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.ended_downloads.contains(&id) {
            let _ = stopped.send(false);
            return None;
        }
        s.stopping.insert(id, stopped);
        s.cef_downloads.get(&id).cloned()
    });
    // Without one yet, the next report stops it.
    if let Some(cb) = running {
        cb.cancel();
    }
}

/// Settings > Downloads: the system's window asks for the place of each file.
pub static ASK_WHERE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A download of the engine's that is about to begin.
struct Start {
    id: u32,
    view: ViewId,
    url: String,
    referer: Option<String>,
    total: i64,
    /// Its name, when it goes into the private folder: there the file has another.
    private: Option<String>,
}

impl Start {
    /// Tells the shell, and has our own downloader take a large file over.
    fn begin(self, target: PathBuf) {
        let Self {
            id,
            view,
            url,
            referer,
            total,
            private,
        } = self;
        // Chromium gives its own file this name only later, on this thread's word.
        let replaces = target.exists();
        let name = private.clone().unwrap_or_else(|| name_of(&target));
        if let Some(name) = &private {
            STATE.with(|s| s.borrow_mut().private_downloads.insert(id, name.clone()));
        }
        emit(Event::Download(DownloadInfo {
            id,
            view: Some(view),
            url: url.clone(),
            file_name: name.clone(),
            total_bytes: (total > 0).then_some(total),
            path: target.to_string_lossy().into_owned(),
            private: private.is_some(),
            ..Default::default()
        }));

        // Our own downloader connects by itself. Through a VPN extension Chromium has to fetch,
        // or the website would see the real address.
        let large = u64::try_from(total).is_ok_and(|n| n >= segdl::MIN_BYTES);
        let web = url.starts_with("http://") || url.starts_with("https://");
        if !large || !web || !segdl::enabled() || proxy_in_use() {
            return;
        }
        let reports = own_reports(Known {
            id,
            view: Some(view),
            url: url.clone(),
            name,
            path: target.clone(),
            private: private.is_some(),
        });
        let req = segdl::Request {
            referer,
            url: url.clone(),
            path: target,
            cookie: None,
            user_agent: user_agent(),
            expect: u64::try_from(total).ok(),
            replaces,
            private: private.is_some(),
        };
        with_cookies(&url, move |cookie| {
            let req = segdl::Request { cookie, ..req };
            segdl::spawn(reports, req, move |stopped| {
                if let Some(stopped) = stopped {
                    CefEngine.post_ui(move || stop_engine_download(id, stopped));
                }
            });
        });
    }
}

/// The download behind the Web Store's "Add to Chrome" button (the store marks it "on demand").
fn is_store_install(url: &str) -> bool {
    url.starts_with("https://clients2.google.com/service/update2/crx?")
        && url.contains("installsource%3Dondemand")
}

wrap_download_handler! {
    struct PageDownload { id: ViewId }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> i32 {
            1
        }

        fn on_before_download(
            &self,
            browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let Some(item) = download_item else { return 0 };
            let Some(callback) = callback else { return 0 };
            let id = item.id();
            let url = CefString::from(&item.url()).to_string();
            let name = suggested_name
                .map(CefString::to_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| CefString::from(&item.suggested_file_name()).to_string());
            // "Add to Chrome" on the Web Store: Chromium would install its own copy, next to the
            // one the shell fetches and manages, and both would run. Returning without using the
            // callback cancels Chromium's download; the shell gets the store's address.
            let original = CefString::from(&item.original_url()).to_string();
            if is_store_install(&original) {
                emit(Event::Download(DownloadInfo {
                    id,
                    view: Some(self.id),
                    url: original,
                    file_name: name,
                    complete: true,
                    ..Default::default()
                }));
                return 1;
            }
            // Chromium throws a downloaded .crx away after trying its own (unsupported) install.
            // Keep it: the shell unpacks "<name>.crx.zip" into Extensions.
            let name = if name.to_lowercase().ends_with(".crx") {
                format!("{name}.zip")
            } else {
                name
            };
            let own = STATE.with(|s| s.borrow_mut().own_addresses.remove(&original));
            let (ours, private) = own.map_or((false, None), |o| (!o.from_page, o.private));
            let named = private.is_some().then(|| segdl::sanitize_filename(&name));
            let asks = private.is_none();
            let target = private.unwrap_or_else(|| segdl::place_for(&name));
            let target_str = target.to_string_lossy().to_string();

            let page = browser
                .and_then(|b| b.main_frame())
                .map(|f| CefString::from(&f.url()).to_string())
                .unwrap_or_default();
            // `ours`: started by us (an address typed in, another try), no page leads to it.
            let start = Start {
                id,
                view: self.id,
                referer: referrer(&page, &url).filter(|_| !ours),
                url,
                total: item.total_bytes(),
                private: named,
            };
            let ask = asks && ASK_WHERE.load(std::sync::atomic::Ordering::Relaxed);
            callback.cont(Some(&CefString::from(target_str.as_str())), ask.into());
            if ask {
                // The rest once the place is chosen (`on_download_updated`).
                STATE.with(|s| s.borrow_mut().asked_where.insert(id, start));
            } else {
                start.begin(target);
            }

            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let id = item.id();
            let url = CefString::from(&item.url()).to_string();
            let full_path = CefString::from(&item.full_path()).to_string();

            if let Some(cb) = callback.as_ref() {
                STATE.with(|s| {
                    s.borrow_mut().cef_downloads.insert(id, (*cb).clone());
                });
            }

            let asked = STATE.with(|s| s.borrow_mut().asked_where.remove(&id));
            if let Some(start) = asked {
                if !full_path.is_empty() {
                    start.begin(PathBuf::from(&full_path));
                } else {
                    // Still choosing, or the window was closed without a choice: then it never was.
                    if item.is_canceled() == 0 && item.is_interrupted() == 0 {
                        STATE.with(|s| s.borrow_mut().asked_where.insert(id, start));
                    } else {
                        STATE.with(|s| s.borrow_mut().cef_downloads.remove(&id));
                    }
                    return;
                }
            }

            let complete = item.is_complete() != 0;
            let cancelled = item.is_canceled() != 0;
            let interrupted = item.is_interrupted() != 0;
            let over = complete || cancelled || interrupted;
            let (stopped, ours) = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let stopped = if over { s.stopping.remove(&id) } else { None };
                let ours = s.stopping.contains_key(&id) || s.own_downloads.contains(&id);
                if over {
                    s.cef_downloads.remove(&id);
                    s.ended_downloads.insert(id);
                }
                if stopped.is_some() && !complete {
                    s.own_downloads.insert(id);
                }
                (stopped, ours)
            });
            if let Some(stopped) = stopped {
                let _ = stopped.send(!complete);
                if !complete {
                    return;
                }
            } else if ours {
                // Not yet, or it tries again by itself.
                if let Some(cb) = callback.as_ref().filter(|_| !over) {
                    cb.cancel();
                }
                return;
            }

            let total = item.total_bytes();
            let private = STATE.with(|s| s.borrow().private_downloads.get(&id).cloned());
            let is_private = private.is_some();
            let file_name = private.unwrap_or_else(|| name_of(Path::new(&full_path)));

            emit(Event::Download(DownloadInfo {
                id,
                view: Some(self.id),
                url,
                file_name,
                received_bytes: item.received_bytes(),
                total_bytes: if total > 0 { Some(total) } else { None },
                bytes_per_second: item.current_speed(),
                complete,
                cancelled,
                interrupted,
                path: full_path.clone(),
                private: is_private,
                ..Default::default()
            }));
        }
    }
}

/// The kind of a "Forget on close" line in the list of site permissions.
pub const FORGET_ON_CLOSE: &str = "close";
const PERMISSIONS_PREF: &str = "profile.content_settings.exceptions";

/// The kinds shown in Settings: Chromium's name in its preferences, the name we show, its number.
const SITE_PERMISSIONS: &[(&[&str], &str, &[sys::cef_content_setting_types_t])] = {
    use sys::cef_content_setting_types_t as T;
    &[
        (
            &["media_stream_camera"],
            "camera",
            &[T::CEF_CONTENT_SETTING_TYPE_MEDIASTREAM_CAMERA],
        ),
        (
            &["media_stream_mic"],
            "microphone",
            &[T::CEF_CONTENT_SETTING_TYPE_MEDIASTREAM_MIC],
        ),
        (
            &["geolocation", "geolocation_with_options"],
            "location",
            &[
                T::CEF_CONTENT_SETTING_TYPE_GEOLOCATION,
                T::CEF_CONTENT_SETTING_TYPE_GEOLOCATION_WITH_OPTIONS,
            ],
        ),
        (
            &["notifications"],
            "notifications",
            &[T::CEF_CONTENT_SETTING_TYPE_NOTIFICATIONS],
        ),
        (
            &["clipboard"],
            "clipboard",
            &[T::CEF_CONTENT_SETTING_TYPE_CLIPBOARD_READ_WRITE],
        ),
        (
            &["local_network", "loopback_network", "local_network_access"],
            "network",
            &[
                T::CEF_CONTENT_SETTING_TYPE_LOCAL_NETWORK,
                T::CEF_CONTENT_SETTING_TYPE_LOOPBACK_NETWORK,
                T::CEF_CONTENT_SETTING_TYPE_LOCAL_NETWORK_ACCESS,
            ],
        ),
        (
            &["automatic_downloads"],
            "downloads",
            &[T::CEF_CONTENT_SETTING_TYPE_AUTOMATIC_DOWNLOADS],
        ),
        (
            &["midi_sysex", "midi"],
            "midi",
            &[
                T::CEF_CONTENT_SETTING_TYPE_MIDI_SYSEX,
                T::CEF_CONTENT_SETTING_TYPE_MIDI,
            ],
        ),
        (
            &["window_placement"],
            "windows",
            &[T::CEF_CONTENT_SETTING_TYPE_WINDOW_MANAGEMENT],
        ),
        (
            &["idle_detection"],
            "idle",
            &[T::CEF_CONTENT_SETTING_TYPE_IDLE_DETECTION],
        ),
    ]
};

/// Reads Chromium's own list: `{kind: {"https://site:443,*": {"setting": 1}}}` (1 allow, 2 block).
fn permissions_in(kept: &serde_json::Value) -> Vec<SitePermission> {
    let mut out: Vec<SitePermission> = Vec::new();
    for (names, kind, _) in SITE_PERMISSIONS {
        for name in *names {
            for (pattern, value) in kept[name].as_object().into_iter().flatten() {
                let site = pattern.split(',').next().unwrap_or_default();
                let site = match site.strip_prefix("https://") {
                    Some(s) => format!("https://{}", s.strip_suffix(":443").unwrap_or(s)),
                    None => site.strip_suffix(":80").unwrap_or(site).to_string(),
                };
                if !site.starts_with("http") {
                    continue; // our own interface, an extension, or everything
                }
                // Location keeps {"precise": 1, "approximate": 1}: allowed if either is.
                let allowed = match &value["setting"] {
                    serde_json::Value::Number(n) => n.as_i64(),
                    serde_json::Value::Object(o) => o
                        .values()
                        .filter_map(|v| v.as_i64())
                        .filter(|n| *n > 0)
                        .min(),
                    _ => None,
                };
                let Some(allowed) = allowed.filter(|n| *n == 1 || *n == 2) else {
                    continue;
                };
                let one = SitePermission {
                    site,
                    kind: kind.to_string(),
                    allowed: allowed == 1,
                };
                if !out.iter().any(|p| p.site == one.site && p.kind == one.kind) {
                    out.push(one);
                }
            }
        }
    }
    // Cookies kept only until the browser closes (4: session only): "Forget on close".
    for (pattern, value) in kept["cookies"].as_object().into_iter().flatten() {
        if value["setting"].as_i64() == Some(4) {
            let site = pattern.split(',').next().unwrap_or_default();
            let site = site.split("://").last().unwrap_or(site).replace("[*.]", "");
            let site = match site.rsplit_once(':') {
                Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host.to_string(),
                _ => site,
            };
            if !out
                .iter()
                .any(|p| p.kind == FORGET_ON_CLOSE && p.site == site)
            {
                out.push(SitePermission {
                    site,
                    kind: FORGET_ON_CLOSE.into(),
                    allowed: true,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        let bare = |s: &str| s.split("://").last().unwrap_or(s).to_string();
        bare(&a.site).cmp(&bare(&b.site))
    });
    out
}

/// The permission kind we show the user for CEF's permission bit mask.
fn permission_kind(mask: u32) -> PermissionKind {
    use sys::cef_permission_request_types_t as T;
    let camera_and_microphone =
        T::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32 | T::CEF_PERMISSION_TYPE_MIC_STREAM as u32;
    if mask & camera_and_microphone == camera_and_microphone {
        PermissionKind::CameraAndMicrophone
    } else if mask & T::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32 != 0 {
        PermissionKind::Camera
    } else if mask & T::CEF_PERMISSION_TYPE_MIC_STREAM as u32 != 0 {
        PermissionKind::Microphone
    } else if mask & T::CEF_PERMISSION_TYPE_GEOLOCATION as u32 != 0 {
        PermissionKind::Location
    } else if mask & T::CEF_PERMISSION_TYPE_NOTIFICATIONS as u32 != 0 {
        PermissionKind::Notifications
    } else if mask & T::CEF_PERMISSION_TYPE_CLIPBOARD as u32 != 0 {
        PermissionKind::Clipboard
    } else if mask
        & (T::CEF_PERMISSION_TYPE_STORAGE_ACCESS as u32
            | T::CEF_PERMISSION_TYPE_TOP_LEVEL_STORAGE_ACCESS as u32)
        != 0
    {
        PermissionKind::Storage
    } else if mask
        & (T::CEF_PERMISSION_TYPE_LOCAL_NETWORK as u32
            | T::CEF_PERMISSION_TYPE_LOOPBACK_NETWORK as u32
            | T::CEF_PERMISSION_TYPE_LOCAL_NETWORK_ACCESS_DEPRECATED as u32)
        != 0
    {
        PermissionKind::LocalNetwork
    } else if mask & T::CEF_PERMISSION_TYPE_FILE_SYSTEM_ACCESS as u32 != 0 {
        PermissionKind::Files
    } else if mask & T::CEF_PERMISSION_TYPE_MULTIPLE_DOWNLOADS as u32 != 0 {
        PermissionKind::Downloads
    } else {
        PermissionKind::Other
    }
}

/// Plain words for the common certificate errors.
fn certificate_error_text(code: i32) -> String {
    match code {
        -200 => "The certificate doesn't match the site's address.".to_string(),
        -201 => "The site's certificate has expired or isn't valid yet.".to_string(),
        -202 => "The certificate wasn't issued by an authority we trust.".to_string(),
        -203 => "The certificate contains errors.".to_string(),
        -207 => "The certificate type isn't allowed.".to_string(),
        -208 => "The certificate has been revoked.".to_string(),
        -210 => "The certificate is weak.".to_string(),
        other => format!("The site's certificate can't be trusted (error {other})."),
    }
}

// Our own window may use the microphone (voice input in the assistant chat) and nothing else: a
// request for anything other than the microphone is refused, with no question asked.
wrap_permission_handler! {
    struct UiPermission {}

    impl PermissionHandler {
        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            _prompt_id: u64,
            _requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            use sys::cef_permission_request_types_t as T;
            let mic = T::CEF_PERMISSION_TYPE_MIC_STREAM as u32;
            let result = if requested_permissions == mic {
                sys::cef_permission_request_result_t::CEF_PERMISSION_RESULT_ACCEPT
            } else {
                sys::cef_permission_request_result_t::CEF_PERMISSION_RESULT_DENY
            };
            cb.cont(result.into());
            1
        }

        // getUserMedia: our window may record audio (and only audio), for voice input.
        fn on_request_media_access_permission(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let audio = sys::cef_media_access_permission_types_t::CEF_MEDIA_PERMISSION_DEVICE_AUDIO_CAPTURE as u32;
            if requested_permissions == audio {
                cb.cont(audio);
            } else {
                cb.cancel();
            }
            1
        }
    }
}

wrap_permission_handler! {
    struct PagePermission { id: ViewId }

    impl PermissionHandler {
        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let cb = cb.clone();
            #[cfg(target_os = "linux")]
            if let Some(site) = &requesting_origin {
                location::asked(self.id, &site.to_string(), requested_permissions);
            }
            // Our card asks; a full-screen page would cover it.
            leave_full_page(self.id);
            STATE.with(|s| s.borrow_mut().perm_callbacks.insert(prompt_id, cb));
            emit(Event::PermissionRequested {
                view: self.id,
                request: prompt_id,
                origin: requesting_origin.map(CefString::to_string).unwrap_or_default(),
                kind: permission_kind(requested_permissions),
            });
            1
        }

        fn on_dismiss_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            _result: PermissionRequestResult,
        ) {
            STATE.with(|s| s.borrow_mut().perm_callbacks.remove(&prompt_id));
        }
    }
}

wrap_request_handler! {
    struct PageRequest { id: ViewId }

    impl RequestHandler {
        fn on_certificate_error(
            &self,
            _browser: Option<&mut Browser>,
            cert_error: Errorcode,
            request_url: Option<&CefString>,
            _ssl_info: Option<&mut Sslinfo>,
            callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let cb = cb.clone();
            let code = sys::cef_errorcode_t::from(cert_error) as i32;
            let request = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.next_cert_id += 1;
                let id = s.next_cert_id;
                s.cert_callbacks.insert(id, cb);
                id
            });
            emit(Event::CertificateError {
                view: self.id,
                request,
                url: request_url.map(CefString::to_string).unwrap_or_default(),
                error: certificate_error_text(code),
            });
            1
        }

        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            user_gesture: i32,
            is_redirect: i32,
        ) -> ::std::os::raw::c_int {
            if let (Some(browser), Some(frame), Some(request)) = (browser, frame, request)
                && frame.is_main() != 0
            {
                let url = CefString::from(&request.url()).to_string();
                if danger::proceed(self.id, frame, &url, user_gesture != 0) {
                    return 1;
                }
                // The count is the current page's.
                if is_redirect == 0
                    && let Some(sh) = SHIELDS.get()
                {
                    sh.reset_tab(self.id);
                }
                let url = CefString::from(&request.url()).to_string();
                shields_page::before_navigation(self.id, browser, &url);
            }
            0
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: i32,
            _is_download: i32,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut i32>,
        ) -> Option<ResourceRequestHandler> {
            Some(PageResourceRequest::new(self.id))
        }
    }
}

wrap_task! {
    struct CountTask { view: ViewId }

    impl Task {
        fn execute(&self) {
            COUNT_PENDING.lock().unwrap().retain(|v| *v != self.view);
            if let Some(sh) = SHIELDS.get() {
                emit(Event::ShieldsCountChanged {
                    view: self.view,
                    count: sh.blocked_count_for_tab(self.view),
                });
            }
        }
    }
}

/// From the network thread: tell the shell the new count, a few times a second at most.
fn count_changed(view: ViewId) {
    {
        let mut pending = COUNT_PENDING.lock().unwrap();
        if pending.contains(&view) {
            return;
        }
        pending.push(view);
    }
    let mut task = CountTask::new(view);
    post_delayed_task(ThreadId::UI, Some(&mut task), 150);
}

wrap_resource_request_handler! {
    struct PageResourceRequest { id: ViewId }

    impl ResourceRequestHandler {
        fn on_resource_redirect(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _response: Option<&mut Response>,
            _new_url: Option<&mut CefString>,
        ) {
            if let Some(r) = request {
                films::sent_on(r);
            }
        }

        fn on_resource_response(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            response: Option<&mut Response>,
        ) -> ::std::os::raw::c_int {
            if let (Some(q), Some(a)) = (request, response) {
                films::answered(self.id, frame.map(|f| &*f), q, a);
            }
            0
        }

        fn resource_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            if request.resource_type() != ResourceType::MAIN_FRAME {
                return None;
            }
            let url = CefString::from(&request.url()).to_string();
            danger::check(&url).map(|found| danger::warning(self.id, &url, found))
        }

        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(req) = request else {
                return ReturnValue::CONTINUE;
            };
            let url_str = CefString::from(&req.url()).to_string();
            if url_str.is_empty() || url_str.starts_with("odyssey-ui://") || url_str.starts_with("data:") {
                return ReturnValue::CONTINUE;
            }

            if GPC_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
                && (url_str.starts_with("https://") || url_str.starts_with("http://"))
            {
                req.set_header_by_name(
                    Some(&CefString::from("Sec-GPC")),
                    Some(&CefString::from("1")),
                    1,
                );
            }

            if CLEAN_LINKS.load(std::sync::atomic::Ordering::Relaxed)
                && req.resource_type() == ResourceType::MAIN_FRAME
                && CefString::from(&req.method()).to_string() == "GET"
            {
                let from = CefString::from(&req.referrer_url()).to_string();
                if let Some(clean) = SHIELDS.get().and_then(|s| s.better_link(&url_str, &from)) {
                    // CEF answers a changed address with a redirect to it.
                    req.set_url(Some(&CefString::from(clean.as_str())));
                    return ReturnValue::CONTINUE;
                }
            }

            let source_url = if req.resource_type() == ResourceType::MAIN_FRAME {
                url_str.clone()
            } else {
                frame
                    .map(|f| CefString::from(&f.url()).to_string())
                    .unwrap_or_default()
            };

            let res_type = match req.resource_type() {
                ResourceType::MAIN_FRAME => "main_frame",
                ResourceType::SUB_FRAME => "subdocument",
                ResourceType::STYLESHEET => "stylesheet",
                ResourceType::SCRIPT => "script",
                ResourceType::IMAGE => "image",
                ResourceType::FONT_RESOURCE => "font",
                ResourceType::SUB_RESOURCE => "sub_resource",
                ResourceType::OBJECT => "object",
                ResourceType::MEDIA => "media",
                ResourceType::XHR => "xmlhttprequest",
                ResourceType::PING => "ping",
                ResourceType::CSP_REPORT => "csp_report",
                _ => "other",
            };
            let method = CefString::from(&req.method()).to_string();

            // The page a person goes to is never cancelled by the blocker (it would be a blank tab):
            // only the danger warning stops one, in `resource_handler`.
            if req.resource_type() != ResourceType::MAIN_FRAME
                && let Some(sh) = SHIELDS.get()
                && sh.check_network_request(&url_str, &source_url, res_type, &method, self.id)
            {
                count_changed(self.id);
                return ReturnValue::CANCEL;
            }

            if req.resource_type() == ResourceType::MAIN_FRAME
                && let Some(callback) = callback
                && shields_page::hold_request(self.id, callback)
            {
                return ReturnValue::CONTINUE_ASYNC;
            }

            ReturnValue::CONTINUE
        }
    }
}

#[cfg(windows)]
type OsEvent = sys::MSG;
#[cfg(not(windows))]
type OsEvent = sys::XEvent;

wrap_keyboard_handler! {
    struct PageKeyboard { id: ViewId }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut OsEvent>,
            is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(ev) = event else { return 0 };
            if ev.type_ != KeyEventType::RAWKEYDOWN && ev.type_ != KeyEventType::KEYDOWN {
                return 0;
            }

            // SHIFT = 2, CONTROL = 4, ALT = 8, COMMAND = 128
            // COMMAND is the Super (Windows) key: the desktop's, never one of ours.
            if (ev.modifiers & 128) != 0 {
                return 0;
            }
            let ctrl = (ev.modifiers & 4) != 0;
            let shift = (ev.modifiers & 2) != 0;
            let alt = (ev.modifiers & 8) != 0;
            let key = ev.windows_key_code;

            // Alt+F4 closes the whole browser, not just this page's window (not rebindable).
            if alt && !ctrl && key == 0x73 {
                emit(Event::ShortcutQuit);
                if let Some(s) = is_keyboard_shortcut { *s = 1; }
                return 1;
            }
            // Everything else comes from the shell's table of commands (user-changeable).
            let command = STATE.with(|s| {
                s.borrow()
                    .key_bindings
                    .iter()
                    .find(|b| b.ctrl == ctrl && b.shift == shift && b.alt == alt && b.vk == key)
                    .map(|b| b.command.clone())
            });
            if let Some(id) = command {
                if !id.is_empty() {
                    // These work on the page itself; the others bring up our UI, which a
                    // full-screen page would cover.
                    const ON_PAGE: [&str; 8] = [
                        "reload", "back", "forward", "zoomIn", "zoomOut", "zoomReset", "print",
                        "devtools",
                    ];
                    if !ON_PAGE.contains(&id.as_str()) {
                        leave_full_page(self.id);
                    }
                    emit(Event::Command { view: self.id, id });
                }
                if let Some(s) = is_keyboard_shortcut { *s = 1; }
                return 1;
            }
            0
        }
    }
}

// A window Chromium opens by itself (an extension's welcome page, chrome.tabs.create, Ctrl+N from
// an extension...) is not one of ours: it would appear as a separate Chrome-looking window. Its
// address is taken over as a tab in our Trail and that window is closed.
wrap_display_handler! {
    struct StrayDisplay {}

    impl DisplayHandler {
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.map(|f| f.is_main() != 0) != Some(true) {
                return;
            }
            let url = url.map(CefString::to_string).unwrap_or_default();
            if url.is_empty() || url.starts_with("about:") || url.starts_with("chrome://newtab") {
                return;
            }
            // The shell's own background requests (`widevine.rs`, `extensions_keep.rs`, over the
            // private DevTools pipe): they stay, invisible, until the shell closes them.
            if url.starts_with("chrome://components") || url.starts_with("chrome://extensions") {
                return;
            }
            let Some(b) = browser else { return };
            let blank = url.starts_with("chrome://new-tab-page");
            emit(Event::ExtensionTab {
                url: if blank { String::new() } else { url },
            });
            if let Some(host) = b.host() {
                host.try_close_browser();
            }
        }
    }
}

/// Chromium brings a window it has just made to the front, also one that can't be used. If `stray`
/// gets there, the window that was in front before is put there again.
#[cfg(windows)]
fn give_keyboard_back(stray: isize, before: isize) {
    if before == 0 || before == stray {
        return;
    }
    for delay_ms in [0, 20, 60, 150, 400, 1000, 2500] {
        // SAFETY: plain calls; a handle that is no longer valid only makes them fail.
        CefEngine.after(delay_ms, move || unsafe {
            if win32::GetForegroundWindow() != stray {
                return;
            }
            // The page that was in front may have made way for a new tab meanwhile.
            if win32::IsWindowVisible(before) != 0 {
                win32::SetForegroundWindow(before);
            } else {
                CefEngine.focus_ui();
            }
        });
    }
}

wrap_life_span_handler! {
    struct StrayLife {}

    impl LifeSpanHandler {
        // Hide the window the moment it exists (invisible, not in the taskbar) so it never shows,
        // not even for a frame, before the address is taken over and it is closed.
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            #[cfg(windows)]
            if let Some(h) = browser.and_then(|b| b.host()).map(|h| h.window_handle().0 as isize)
                && h != 0
            {
                unsafe {
                    let root = win32::GetAncestor(h, 2).max(h);
                    let style = win32::GetWindowLongPtrW(root, win32::GWL_EXSTYLE);
                    win32::SetWindowLongPtrW(
                        root,
                        win32::GWL_EXSTYLE,
                        style | win32::WS_EX_LAYERED | win32::WS_EX_NOACTIVATE | 0x0000_0080,
                    );
                    win32::SetLayeredWindowAttributes(root, 0, 0, win32::LWA_ALPHA);
                    // Far off screen as well: even if Chromium shows it again, nobody sees it.
                    win32::SetWindowPos(root, 0, -32000, -32000, 0, 0, 0x0001 | 0x0004 | 0x0010);
                    win32::ShowWindow(root, 0);
                    // Nor may it get the keyboard: it has Chromium's own address bar (Q-70).
                    win32::EnableWindow(root, 0);
                    give_keyboard_back(root, win32::GetForegroundWindow());
                }
            }
            #[cfg(target_os = "linux")]
            if let Some(host) = browser.and_then(|b| b.host()) {
                x11::make_invisible(get_xdisplay().cast(), host.window_handle());
            }
            #[cfg(not(any(windows, target_os = "linux")))]
            let _ = browser;
        }
    }
}

/// How a navigation came about, with its flags. Not `transition_type()`: that is a Rust enum, and
/// Chromium joins several of its values in one number, which such an enum must never hold.
fn transition(request: &Request) -> u32 {
    let raw = request.get_raw();
    // SAFETY: `raw` is a live request for as long as `request` is. The function returns a C enum,
    // which is a 32 bit number on both systems; only the type it is read as is changed.
    unsafe {
        let Some(get) = (*raw).get_transition_type else {
            return 0;
        };
        let get: unsafe extern "C" fn(*mut sys::_cef_request_t) -> u32 = std::mem::transmute(get);
        get(raw)
    }
}

/// Typed into Chromium's own address bar: an address, or words for its search engine. (`cef_types.h`:
/// 5, 9 and 10 are searches; the flag is shared with addresses that the program loads itself, which
/// it never does in such a window.)
fn from_address_bar(transition: u32) -> bool {
    const FROM_ADDRESS_BAR: u32 = 0x0200_0000;
    matches!(transition & 0xFF, 5 | 9 | 10) || transition & FROM_ADDRESS_BAR != 0
}

// Such a window has Chromium's own address bar, invisible but with the keyboard until the window is
// closed: what was typed there went to its search engine (Q-69). Nothing is opened from it.
wrap_request_handler! {
    struct StrayRequest {}

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> ::std::os::raw::c_int {
            request.is_some_and(|r| {
                // Its own new tab page comes this way too, and is taken over as an empty tab.
                from_address_bar(transition(r)) && !CefString::from(&r.url()).to_string().starts_with("chrome:")
            }) as i32
        }
    }
}

wrap_client! {
    struct StrayClient {}

    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(StrayRequest::new())
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(StrayLife::new())
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(StrayDisplay::new())
        }
    }
}

wrap_client! {
    struct PageClient { id: ViewId }

    impl Client {
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(PageKeyboard::new(self.id))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PageLife::new(self.id))
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(PageDisplay::new(self.id))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(PageLoad::new(self.id))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(PageDownload::new(self.id))
        }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(films::PageMenu::new(self.id))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(PageRequest::new(self.id))
        }
        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(PagePermission::new(self.id))
        }
    }
}

// ---- the Engine ---------------------------------------------------------------------------

/// Handle to the CEF engine. Cheap to copy; all state lives on the UI thread.
#[derive(Clone, Copy, Debug)]
pub struct CefEngine;

impl CefEngine {
    /// Where events go. Replaces any earlier sink.
    pub fn set_event_sink(&self, sink: impl FnMut(Event) + 'static) {
        SINK.with(|s| *s.borrow_mut() = Some(Box::new(sink)));
    }

    /// Where messages from our UI go (one JSON string each, sent by `odysseyBridge(json)`).
    pub fn set_ui_message_sink(&self, sink: impl FnMut(String) + 'static) {
        UI_SINK.with(|s| *s.borrow_mut() = Some(Box::new(sink)));
    }

    /// Send one JSON message to our UI (`window.odysseyReceive(message)`).
    pub fn send_to_ui(&self, json: &str) {
        // U+2028/2029 are valid in JSON but end a line in older JS parsers: escape them.
        let json = json
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let script = format!("window.odysseyReceive && window.odysseyReceive({json});");
        CefEngine.run_ui_script(&script);
    }

    /// Where the pointer is inside our main window, or None when it is elsewhere (another
    /// program's window on top, outside, no window yet). Used to bring the hidden notch and Helm
    /// back from the window edge without a visible strip over the page.
    pub fn cursor_in_main(&self) -> Option<Pointer> {
        #[cfg(windows)]
        {
            let win = STATE.with(|s| s.borrow().main.clone())?;
            let h = win.window_handle().0 as isize;
            if h == 0 {
                return None;
            }
            unsafe {
                let mut p = win32::Point::default();
                if win32::GetCursorPos(&mut p) == 0 {
                    return None;
                }
                // Something of ours must be under the pointer (the page windows are ours too).
                let under = win32::WindowFromPoint(p);
                let mut pid = 0u32;
                if under != 0 {
                    win32::GetWindowThreadProcessId(under, &mut pid);
                }
                let over = pid == win32::GetCurrentProcessId();
                let mut origin = win32::Point::default();
                let mut r = win32::Rect::default();
                win32::ClientToScreen(h, &mut origin);
                win32::GetClientRect(h, &mut r);
                let dpi = win32::GetDpiForWindow(h).max(96) as f32 / 96.0;
                Some(Pointer {
                    x: (p.x - origin.x) as f32 / dpi,
                    y: (p.y - origin.y) as f32 / dpi,
                    width: r.right as f32 / dpi,
                    height: r.bottom as f32 / dpi,
                    window_top: origin.y as f32 / dpi,
                    on_page: false, // Windows tells our UI itself when the pointer leaves it
                    over,
                })
            }
        }
        #[cfg(target_os = "linux")]
        {
            let (main, pages) = STATE.with(|s| {
                let s = s.borrow();
                let pages: Vec<Window> =
                    s.pages.values().filter_map(|p| p.window.clone()).collect();
                (s.main.clone(), pages)
            });
            let main = main?;
            let main_window = main.window_handle();
            let ours: Vec<_> = pages
                .iter()
                .map(|w| w.window_handle())
                .chain([main_window])
                .collect();
            let (under, x, y) = x11::pointer_over(get_xdisplay().cast(), &ours)?;
            let scale = main
                .display()
                .map_or(1.0, |d| d.device_scale_factor())
                .max(1.0);
            let client = main.client_area_bounds_in_screen();
            Some(Pointer {
                x: x as f32 / scale - client.x as f32,
                y: y as f32 / scale - client.y as f32,
                width: client.width as f32,
                height: client.height as f32,
                window_top: client.y as f32,
                on_page: under.is_some_and(|w| w != main_window),
                over: under.is_some(),
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            None
        }
    }

    /// Runs `then` on the UI thread when the pointer next moves; a second call takes the place of the
    /// first. False where that can't be had (Windows, for one): look again yourself.
    pub fn when_pointer_moves(&self, then: impl FnOnce() + Send + 'static) -> bool {
        #[cfg(target_os = "linux")]
        {
            x11::when_pointer_moves(Box::new(move || CefEngine.post_ui(then)))
        }
        #[cfg(not(target_os = "linux"))]
        {
            drop(then);
            false
        }
    }

    /// Whether our window is minimised: nothing of it is on the screen.
    /// Brings the main window to the front, also from the taskbar.
    pub fn to_front(&self) {
        if let Some(window) = STATE.with(|s| s.borrow().main.clone()) {
            if window.is_minimized() != 0 {
                window.restore();
            }
            window.show();
            window.activate();
        }
    }

    pub fn is_minimised(&self) -> bool {
        STATE
            .with(|s| s.borrow().main.clone())
            .is_some_and(|w| w.is_minimized() != 0)
    }

    /// The main window's client area size in DIP (0×0 before it exists).
    pub fn client_size(&self) -> (i32, i32) {
        STATE.with(|s| {
            s.borrow()
                .main
                .as_ref()
                .map(|m| {
                    let c = m.client_area_bounds_in_screen();
                    (c.width, c.height)
                })
                .unwrap_or((0, 0))
        })
    }

    /// Tell the engine where our UI is drawing over the page area, so those places are cut out of
    /// the page windows (AUDIT-06).
    pub fn set_overlays(&self, overlays: Overlays) {
        let changed = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let changed = s.overlays != overlays;
            s.overlays = overlays;
            changed
        });
        if changed {
            // Only the hole shapes change: don't re-place the page windows for this.
            refresh_holes();
        }
    }

    /// Run a script in a web page for the assistant (page control). The answer comes back as
    /// [`Event::AgentResult`] through the console, so nothing in the page gets a way to call us.
    pub fn run_page_script(&self, view: ViewId, script: &str) {
        with_browser(view, |b| {
            if let Some(f) = b.main_frame() {
                f.execute_java_script(Some(&CefString::from(script)), None, 0);
            }
        });
    }

    /// A script of ours that reads or touches a page for the person. It runs in a world of its own: it
    /// sees the same page, but the page's scripts cannot change what it calls nor see what it says.
    /// A page that is busy for longer than `patience` ms never gets it. What acts on a page must not
    /// wait long: by then it could be another page.
    pub fn run_page_script_apart(&self, view: ViewId, script: String, patience: i64) {
        ask_tools(
            patience,
            Some(view),
            "Page.getFrameTree",
            &[],
            move |tree| {
                let Some(frame) = tree.pointer("/frameTree/frame/id").and_then(|f| f.as_str())
                else {
                    return;
                };
                let which = [("frameId", frame), ("worldName", "constellations")];
                ask_tools(
                    patience,
                    Some(view),
                    "Page.createIsolatedWorld",
                    &which,
                    move |world| {
                        let Some(world) = world["executionContextId"].as_i64() else {
                            return;
                        };
                        with_browser(view, |b| {
                            let (Some(host), Some(mut params)) =
                                (b.host(), dictionary_value_create())
                            else {
                                return;
                            };
                            params.set_string(
                                Some(&"expression".into()),
                                Some(&script.as_str().into()),
                            );
                            params.set_int(Some(&"contextId".into()), world as i32);
                            host.execute_dev_tools_method(
                                shields_page::next_id(),
                                Some(&"Runtime.evaluate".into()),
                                Some(&mut params),
                            );
                        });
                    },
                );
            },
        );
    }

    /// A script of ours that needs a person's click behind it (picture in picture): the person
    /// chose it in our own menu, so Chromium is told so.
    pub fn run_page_script_for_user(&self, view: ViewId, script: &str) {
        with_browser(view, |b| {
            let (Some(host), Some(mut params)) = (b.host(), dictionary_value_create()) else {
                return;
            };
            params.set_string(Some(&"expression".into()), Some(&script.into()));
            params.set_bool(Some(&"userGesture".into()), 1);
            host.execute_dev_tools_method(
                shields_page::next_id(),
                Some(&"Runtime.evaluate".into()),
                Some(&mut params),
            );
        });
    }

    /// Chromium's own list of one kind of exception. It has a preference for each kind, and none
    /// for all of them.
    fn exceptions(name: &str) -> Option<serde_json::Value> {
        let context = private_context().or_else(request_context_get_global_context)?;
        let pref = format!("{PERMISSIONS_PREF}.{name}");
        let mut value = context.preference(Some(&pref.as_str().into()))?;
        let json = CefString::from(&write_json(Some(&mut value), JsonWriterOptions::default()));
        serde_json::from_str(&json.to_string()).ok()
    }

    /// What sites were allowed or refused (camera, location and so on), by site.
    pub fn site_permissions(&self) -> Vec<SitePermission> {
        let names = SITE_PERMISSIONS.iter().flat_map(|(names, ..)| *names);
        let kept: serde_json::Map<_, _> = names
            .chain(&["cookies"])
            .filter_map(|name| Some((name.to_string(), Self::exceptions(name)?)))
            .collect();
        permissions_in(&kept.into())
    }

    /// Chromium's own rule for a whole site: what it keeps here (cookies, storage) lasts until the
    /// browser closes. `site` is an address or a host of it.
    pub fn set_forget_on_close(&self, site: &str, on: bool) {
        use sys::{cef_content_setting_types_t as T, cef_content_setting_values_t as V};
        // Sign-ins mostly belong to the whole domain, and cookies know no port: without both of
        // these the storage went and the cookie stayed.
        let origin = origin_of(site).unwrap_or_else(|| format!("https://{site}"));
        let host = origin.split("://").last().unwrap_or_default();
        let (host, port) = match host.rsplit_once(':') {
            Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) => (h, Some(p)),
            _ => (host, None),
        };
        let site = shields::site_of(host);
        let context = private_context().or_else(request_context_get_global_context);
        let Some(context) = context else { return };
        let value = if on {
            V::CEF_CONTENT_SETTING_VALUE_SESSION_ONLY
        } else {
            V::CEF_CONTENT_SETTING_VALUE_DEFAULT
        };
        let mut places = vec![format!("https://{site}"), format!("http://{site}")];
        // A server on a port of its own (as on a home network): its storage goes by the port.
        places.extend(port.map(|p| format!("http://{site}:{p}")));
        if !on && let Some(serde_json::Value::Object(kept)) = Self::exceptions("cookies") {
            let ports = kept.keys().filter_map(|k| {
                let place = k.split(',').next()?.split("://").last()?;
                let port = place.trim_start_matches("[*.]").strip_prefix(&site)?;
                port.starts_with(':')
                    .then(|| format!("http://{site}{port}"))
            });
            places.extend(ports);
        }
        for place in places {
            context.set_content_setting(
                Some(&place.as_str().into()),
                None,
                T::CEF_CONTENT_SETTING_TYPE_COOKIES.into(),
                value.into(),
            );
        }
    }

    /// Takes one back: the site has to ask again.
    pub fn forget_permission(&self, site: &str, kind: &str) {
        if kind == FORGET_ON_CLOSE {
            return self.set_forget_on_close(site, false);
        }
        let Some((_, _, types)) = SITE_PERMISSIONS.iter().find(|(_, k, _)| *k == kind) else {
            return;
        };
        let context = private_context().or_else(request_context_get_global_context);
        let Some(context) = context else { return };
        for t in *types {
            // No value: the exception is removed (the plain "default" one does not take the kinds
            // that keep more than yes or no).
            context.set_website_setting(
                Some(&site.into()),
                Some(&site.into()),
                ContentSettingTypes::from(*t),
                None,
            );
        }
    }

    /// The sites with "Forget on close" (the whole site: `example.org`).
    pub fn forgotten_sites(&self) -> Vec<String> {
        let kept = Self::exceptions("cookies").map(|c| serde_json::json!({ "cookies": c }));
        permissions_in(&kept.unwrap_or_default())
            .into_iter()
            .map(|p| p.site)
            .collect()
    }

    /// Removes everything a whole site keeps here: the cookies of its domain and of every host
    /// below it, and the storage of `origins`. No page of it is needed.
    pub fn forget_data(&self, site: &str, origins: &[String]) {
        let context = private_context().or_else(request_context_get_global_context);
        if let Some(cookies) = context.and_then(|c| c.cookie_manager(None)) {
            let mut visitor = CookiesOfSite::new(site.to_string());
            cookies.visit_all_cookies(Some(&mut visitor));
        }
        // Storage goes by the profile, so any page can be asked; ours is always there.
        let ours = STATE.with(|s| s.borrow().ui.as_ref().and_then(|v| v.browser()));
        let Some(host) = ours.and_then(|b| b.host()) else {
            return;
        };
        for origin in origins {
            let Some(mut params) = dictionary_value_create() else {
                return;
            };
            params.set_string(Some(&"origin".into()), Some(&origin.as_str().into()));
            params.set_string(Some(&"storageTypes".into()), Some(&"all".into()));
            host.execute_dev_tools_method(
                shields_page::next_id(),
                Some(&"Storage.clearDataForOrigin".into()),
                Some(&mut params),
            );
        }
    }

    /// Removes what the site shown in `view` keeps on this computer: its cookies (also the ones
    /// it shares with its parent domain) and its storage. Then loads the page anew.
    pub fn forget_site(&self, view: ViewId, url: &str) {
        let Some(origin) = origin_of(url) else { return };
        let context = private_context().or_else(request_context_get_global_context);
        if let Some(cookies) = context.and_then(|c| c.cookie_manager(None)) {
            let mut all = EveryCookie::new();
            cookies.visit_url_cookies(Some(&url.into()), 1, Some(&mut all));
        }
        with_browser(view, |b| {
            let (Some(host), Some(mut params)) = (b.host(), dictionary_value_create()) else {
                return;
            };
            params.set_string(Some(&"origin".into()), Some(&origin.as_str().into()));
            params.set_string(Some(&"storageTypes".into()), Some(&"all".into()));
            host.execute_dev_tools_method(
                shields_page::next_id(),
                Some(&"Storage.clearDataForOrigin".into()),
                Some(&mut params),
            );
        });
        // The page may write again as it leaves; it is loaded once the old data is gone.
        self.after(600, move || {
            with_browser(view, |b| b.reload_ignore_cache());
        });
    }

    /// Take a screenshot of a page (what its renderer draws, even under our overlays) as a JPEG:
    /// the visible part, or with `full_page` the whole page (up to 9000 px tall).
    /// The answer, `{"data": "<base64>"}`, arrives as [`Event::AgentResult`] with `id` = `message_id`.
    /// With `sharp` it is not made smaller (for a file, not for the assistant).
    pub fn capture_screenshot(&self, view: ViewId, message_id: i32, full_page: bool, sharp: bool) {
        with_browser(view, |b| {
            let Some(host) = b.host() else { return };
            // DevTools wants message ids that only go up, for all of us who talk to this page.
            let report = message_id;
            let message_id = shields_page::next_id();
            let mut observer = ShotObserver::new(
                view,
                full_page,
                sharp,
                message_id,
                Default::default(),
                report,
            );
            let reg = host.add_dev_tools_message_observer(Some(&mut observer));
            if let Some(reg) = reg {
                STATE.with(|s| {
                    s.borrow_mut().shot_regs.insert(message_id, reg);
                });
            }
            if full_page {
                host.execute_dev_tools_method(
                    message_id,
                    Some(&CefString::from("Page.getLayoutMetrics")),
                    None,
                );
            } else {
                send_capture(&host, message_id, None, sharp);
            }
        });
    }

    /// Make a page window effectively invisible (1/255 opaque), click-through and never focused, so a
    /// page that is not being shown can be put on screen for a moment to draw a frame for a
    /// screenshot without the user seeing or touching it.
    pub fn set_ghost(&self, view: ViewId, on: bool) {
        #[cfg(windows)]
        {
            let win = STATE.with(|s| s.borrow().pages.get(&view).and_then(|p| p.window.clone()));
            if let Some(win) = win {
                let h = win.window_handle().0 as isize;
                if h == 0 {
                    return;
                }
                unsafe {
                    let style = win32::GetWindowLongPtrW(h, win32::GWL_EXSTYLE);
                    // Once layered a window stays layered; only opacity and input flags change.
                    let click_through = win32::WS_EX_TRANSPARENT | win32::WS_EX_NOACTIVATE;
                    if on {
                        win32::SetWindowLongPtrW(
                            h,
                            win32::GWL_EXSTYLE,
                            style | win32::WS_EX_LAYERED | click_through,
                        );
                        win32::SetLayeredWindowAttributes(h, 0, 1, win32::LWA_ALPHA);
                    } else {
                        win32::SetLayeredWindowAttributes(h, 0, 255, win32::LWA_ALPHA);
                        win32::SetWindowLongPtrW(h, win32::GWL_EXSTYLE, style & !click_through);
                    }
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            // Set before the window is shown (`set_visible` follows), so it is never seen.
            let win = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let page = s.pages.get_mut(&view)?;
                page.ghost = on;
                page.window.clone()
            });
            if let Some(win) = win {
                x11::set_ghost(get_xdisplay().cast(), win.window_handle(), on);
            }
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        let _ = (view, on);
    }

    /// An extension's side panel: a window docked at the right edge, below the header our UI draws.
    /// Hidden until `show_side_panel`. `shim` makes the script that runs before the panel's own;
    /// it is given Chromium's name for the page `about` (empty without one), so that a panel that
    /// belongs to a tab finds exactly that tab.
    pub fn create_side_panel(
        &mut self,
        url: &str,
        about: Option<ViewId>,
        shim: impl Fn(&str) -> String + 'static,
    ) -> ViewId {
        let id = self.create_view("about:blank");
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(p) = s.pages.get_mut(&id) {
                p.popup = Some(ViewRect {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                });
            }
        });
        let url = url.to_string();
        target_name(about, move |name| load_side_panel(id, url, shim(name), 0));
        id
    }

    /// The side panel on screen from now on; the pages make room for it, or take it back.
    pub fn show_side_panel(&mut self, panel: Option<ViewId>) {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let old = std::mem::replace(&mut s.side_panel, panel);
            for (id, visible) in [(old, false), (panel, true)] {
                if let Some(p) = id.and_then(|id| s.pages.get_mut(&id)) {
                    p.visible = visible;
                }
            }
        });
        place_all();
    }

    /// Open a small popup window (an extension's toolbar popup) at `rect` inside the main window.
    pub fn create_popup(&mut self, url: &str, rect: ViewRect) -> ViewId {
        let id = self.create_view(url);
        STATE.with(|s| {
            if let Some(p) = s.borrow_mut().pages.get_mut(&id) {
                p.popup = Some(rect);
                p.visible = true;
            }
        });
        place(id);
        id
    }

    /// Fills in the sign-in form of `page` (autofill), if that is still there. An empty password:
    /// only the name.
    pub fn fill_login(
        &self,
        view: ViewId,
        page: &engine_api::LoginPage,
        username: &str,
        password: &str,
    ) {
        with_browser(view, |b| logins::fill(b, page, username, password));
    }

    /// Tell the engine how much of the notch is showing (DIP from the top). While it slides the UI
    /// reports every frame, and the hole in the page windows follows.
    pub fn set_notch_height(&self, height: f32, width: f32) {
        let changed = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let changed = (s.notch_height - height).abs() > 0.005
                || (width > 0.0 && (s.notch_width - width).abs() > 0.005);
            if changed {
                s.notch_height = height;
                if width > 0.0 {
                    s.notch_width = width;
                }
            }
            changed
        });
        if changed {
            refresh_holes();
        }
    }

    /// Replace the keyboard shortcuts handled in page windows.
    pub fn set_key_bindings(&self, bindings: Vec<KeyBinding>) {
        STATE.with(|s| s.borrow_mut().key_bindings = bindings);
    }

    /// The switch in Settings > Shields: blocking, scripts and hiding, for every site.
    pub fn set_shields_enabled(&self, on: bool) {
        if let Some(sh) = SHIELDS.get()
            && sh.is_enabled() != on
        {
            sh.set_enabled(on);
            shields_page::reset_all();
        }
    }

    /// Settings > Shields: hide what asks about cookies.
    pub fn set_hide_cookie_notices(&self, on: bool) {
        if let Some(shields) = SHIELDS.get() {
            shields.set_cookie_notices(on);
        }
    }

    /// The system's window for choosing a file with one of these endings (`.pdf`). `then` is not
    /// called when nothing is chosen.
    pub fn choose_file(&self, title: &str, endings: &[&str], then: impl Fn(PathBuf) + 'static) {
        let host = STATE.with(|s| s.borrow().ui.as_ref()?.browser()?.host());
        let Some(host) = host else { return };
        let mut filters = CefStringList::new();
        for e in endings {
            filters.append(e);
        }
        let mut callback = FileChosen::new(std::rc::Rc::new(then));
        host.run_file_dialog(
            FileDialogMode::OPEN,
            Some(&title.into()),
            None,
            Some(&mut filters),
            Some(&mut callback),
        );
    }

    /// The same for any files, one or several.
    pub fn choose_files(&self, title: &str, then: impl Fn(Vec<PathBuf>) + 'static) {
        // Debug builds only: a live check can't click in the system's window. One path a line.
        #[cfg(debug_assertions)]
        if let Some(list) = std::env::var_os("CONSTELLATIONS_TEST_FILES") {
            let text = std::fs::read_to_string(list).unwrap_or_default();
            return then(text.lines().map(PathBuf::from).collect());
        }
        let host = STATE.with(|s| s.borrow().ui.as_ref()?.browser()?.host());
        let Some(host) = host else { return };
        let mut any = CefStringList::new();
        let mut callback = FilesChosen::new(std::rc::Rc::new(then));
        host.run_file_dialog(
            FileDialogMode::OPEN_MULTIPLE,
            Some(&title.into()),
            None,
            Some(&mut any),
            Some(&mut callback),
        );
    }

    /// Asks for a folder in the system's window.
    pub fn choose_folder(&self, title: &str, now: &Path, then: impl Fn(PathBuf) + 'static) {
        let host = STATE.with(|s| s.borrow().ui.as_ref()?.browser()?.host());
        let Some(host) = host else { return };
        let mut callback = FileChosen::new(std::rc::Rc::new(then));
        // CEF reads the list of endings without looking whether there is one.
        let mut any = CefStringList::new();
        host.run_file_dialog(
            FileDialogMode::OPEN_FOLDER,
            Some(&title.into()),
            Some(&CefString::from(now.to_string_lossy().as_ref())),
            Some(&mut any),
            Some(&mut callback),
        );
    }

    /// Goes on with a download that stopped or was left when the browser closed, as number `id`.
    pub fn resume_download(&self, id: u32, state: segdl::Unfinished) {
        let reports = own_reports(Known {
            id,
            view: None,
            url: state.url.clone(),
            name: name_of(&state.path),
            path: state.path.clone(),
            private: false,
        });
        if proxy_in_use() {
            return reports(segdl::Report::Failed {
                error: "It can only go on without the VPN extension. Download it again, or turn that off first.".into(),
                kept: true,
            });
        }
        reports(segdl::Report::Progress {
            received: state.received(),
            total: state.total,
            speed: 0,
            connections: 0,
            phase: segdl::Phase::Running,
        });
        let req = segdl::Request {
            url: state.url.clone(),
            path: state.path.clone(),
            referer: state.referer.clone(),
            cookie: None,
            user_agent: user_agent(),
            expect: Some(state.total),
            replaces: false,
            private: false,
        };
        with_cookies(&state.url.clone(), move |cookie| {
            segdl::spawn_resume(reports, segdl::Request { cookie, ..req }, state);
        });
    }

    /// The names of the danger lists an address is on, for a finished download.
    pub fn dangerous_address(&self, url: &str) -> bool {
        SHIELDS.get().is_some_and(|s| s.danger(url).is_some())
    }

    /// Settings > Shields: a warning before sites on the danger lists.
    pub fn set_danger_warnings(&self, on: bool) {
        danger::WARN.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Turn the Global Privacy Control header on or off.
    pub fn set_global_privacy_control(&self, on: bool) {
        if page_guard::change(|r| r.gpc = on) {
            page_rules_changed();
        }
        GPC_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Settings > Privacy: what pages read back about this computer (`page_guard.rs`). For pages
    /// opened from now on.
    pub fn set_fingerprint_protection(&self, on: bool) {
        if page_guard::change(|r| r.fingerprint = on) {
            page_rules_changed();
        }
    }

    /// Tracking parts of addresses go as a page loads.
    pub fn set_clean_links(&self, on: bool) {
        CLEAN_LINKS.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Hands the privacy options to Chromium. Returns the ones it refused, with its reason.
    pub fn apply_privacy(&self, o: &PrivacyOptions) -> Vec<String> {
        let mut refused = Vec::new();
        // Chromium isn't running (the shell's unit tests): nobody to tell.
        if STATE.with(|s| s.borrow().options.is_none()) {
            return refused;
        }
        let boolean = |on: bool| {
            let v = value_create();
            if let Some(v) = &v {
                v.set_bool(on.into());
            }
            v
        };
        let number = |n: i32| {
            let v = value_create();
            if let Some(v) = &v {
                v.set_int(n);
            }
            v
        };
        let text = |s: &str| {
            let v = value_create();
            if let Some(v) = &v {
                v.set_string(Some(&s.into()));
            }
            v
        };
        // A private window's pages have a context of their own.
        if let Some(pages) = private_context().or_else(request_context_get_global_context) {
            set_preference(
                &pages,
                &mut refused,
                "https_only_mode_enabled",
                boolean(o.https_only),
            );
            // Chromium's address bar is not ours, and nobody should type in it (Q-70). If it happens,
            // the letters do not go to its search engine one by one.
            set_preference(
                &pages,
                &mut refused,
                "search.suggest_enabled",
                boolean(false),
            );
            // 1 blocks them everywhere, 0 leaves them (`CookieControlsMode`).
            set_preference(
                &pages,
                &mut refused,
                "profile.cookie_controls_mode",
                number(o.block_third_party_cookies.into()),
            );
            set_preference(
                &pages,
                &mut refused,
                "enable_do_not_track",
                boolean(o.do_not_track),
            );
            set_preference(
                &pages,
                &mut refused,
                "webrtc.ip_handling_policy",
                text(if o.hide_local_address {
                    "default_public_interface_only"
                } else {
                    "default"
                }),
            );
        }
        if let Some(program) = preference_manager_get_global() {
            let (mode, service) = match o.secure_dns.as_deref() {
                None => ("automatic", ""),
                Some("") => ("off", ""),
                Some(t) => ("secure", t),
            };
            set_preference(
                &program,
                &mut refused,
                "dns_over_https.templates",
                text(service),
            );
            set_preference(&program, &mut refused, "dns_over_https.mode", text(mode));
        }
        refused
    }

    /// The main window's native handle (0 when not known), for dialogs shown over it.
    pub fn main_window_handle(&self) -> isize {
        #[cfg(windows)]
        {
            STATE.with(|s| {
                s.borrow()
                    .main
                    .as_ref()
                    .map(|m| m.window_handle().0 as isize)
                    .unwrap_or(0)
            })
        }
        #[cfg(not(windows))]
        {
            0
        }
    }

    /// Move keyboard focus from a page window to our UI (Ctrl+L, F6). Pages are separate
    /// top-level windows, so the UI's own `focus()` can't take OS focus by itself (AUDIT-08).
    pub fn focus_ui(&self) {
        let (main, ui) = STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.focus_turn += 1;
            (st.main.clone(), st.ui.clone())
        });
        if let Some(main) = main {
            main.activate();
        }
        if let Some(ui) = ui {
            ui.request_focus();
        }
    }

    /// Two pages side by side, or one again. Which of them are seen is up to `set_visible`.
    pub fn set_split(&self, split: Option<(ViewId, ViewId, f32)>) {
        let before = STATE.with(|s| std::mem::replace(&mut s.borrow_mut().split, split));
        let mut views: Vec<ViewId> = before
            .into_iter()
            .chain(split)
            .flat_map(|(l, r, _)| [l, r])
            .collect();
        views.sort_unstable();
        views.dedup();
        for view in views {
            place(view);
        }
    }

    /// Whether this page's window is the one you are in.
    pub fn page_is_active(&self, view: ViewId) -> bool {
        let window = STATE.with(|s| s.borrow().pages.get(&view).and_then(|p| p.window.clone()));
        window.is_some_and(|w| w.is_active() != 0)
    }

    /// Give a page the keyboard. Switching tabs shows another window, which does not by itself
    /// take the keys, so the next shortcut would go nowhere.
    pub fn focus_page(&self, view: ViewId) {
        let (window, browser) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.focus_turn += 1;
            let page = s.pages.get(&view).filter(|p| p.visible);
            (
                page.and_then(|p| p.window.clone()),
                page.and_then(|p| p.browser.clone()),
            )
        });
        let (Some(window), Some(mut browser)) = (window, browser) else {
            // Our own page (new tab, settings): the keys belong to the UI.
            return self.focus_ui();
        };
        window.activate();
        if let Some(browser_view) = browser_view_get_for_browser(Some(&mut browser)) {
            browser_view.request_focus();
        }
    }

    /// Give a page the keyboard that has only just been brought up with a click in our UI. While the
    /// desktop is still putting its window up, the page would get it, but a window of the page
    /// (printing) would not: the first key you press there would be lost.
    pub fn focus_page_soon(&self, view: ViewId) {
        fn step(view: ViewId, turn: u64, tries: u32) {
            CefEngine.after(80, move || {
                if STATE.with(|s| s.borrow().focus_turn) != turn {
                    return;
                }
                CefEngine.focus_page(view);
                let turn = STATE.with(|s| s.borrow().focus_turn);
                // A busy desktop may not have been ready yet.
                CefEngine.after(80, move || {
                    let missed = STATE.with(|s| {
                        let s = s.borrow();
                        s.focus_turn == turn && s.pages.get(&view).is_some_and(|p| p.visible)
                    }) && !CefEngine.page_is_active(view);
                    if missed && tries > 0 {
                        step(view, turn, tries - 1);
                    }
                });
            });
        }
        let turn = STATE.with(|s| s.borrow().focus_turn);
        step(view, turn, 3);
    }

    /// Close the main window (and with it every page), ending [`run`].
    pub fn quit(&self) {
        if let Some(main) = STATE.with(|s| s.borrow().main.clone()) {
            main.close();
        }
    }

    /// Run `f` on the UI thread after `delay_ms` (timers for the shell and tests).
    pub fn after(&self, delay_ms: i64, f: impl FnOnce() + 'static) {
        let mut task = Later::new(std::rc::Rc::new(RefCell::new(Some(Box::new(f)))));
        post_delayed_task(ThreadId::UI, Some(&mut task), delay_ms);
    }

    /// The Helm lies over the pages (left, top, right, bottom in the window, in DIP), or no longer.
    pub fn set_helm_over(&self, room: Option<[f32; 4]>) {
        let pages: Vec<ViewId> = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.helm_over = room;
            let s = &*s;
            let concerned = |(id, p): &(&ViewId, &Page)| s.lifted.contains(id) || p.visible;
            s.pages
                .iter()
                .filter(concerned)
                .map(|(id, _)| *id)
                .collect()
        });
        pages.into_iter().for_each(lift_page);
    }

    /// A command to Chromium over the private DevTools pipe (browser-level, e.g. loading an
    /// extension while running). `cb` is called on a helper thread with the result.
    pub fn devtools_call(
        &self,
        method: &str,
        params: serde_json::Value,
        cb: impl FnOnce(Result<serde_json::Value, String>) + Send + 'static,
    ) {
        dtpipe::call(method, params, cb);
    }

    /// Call this before starting an extension that has a side panel in the running browser, so its
    /// background worker is helped from its first start (see `dtpipe::watch_workers`).
    pub fn watch_extension_workers(&self) {
        dtpipe::watch_workers();
    }

    /// Call this too: which version of it ran last, `None` for a new one (see `dtpipe`).
    pub fn extension_had_before(&self, chrome_id: &str, version: Option<&str>) {
        dtpipe::extension_had_before(chrome_id, version);
    }

    /// The same inside one target's session (see `dtpipe::call_in`).
    pub fn devtools_call_in(
        &self,
        session: &str,
        method: &str,
        params: serde_json::Value,
        cb: impl FnOnce(Result<serde_json::Value, String>) + Send + 'static,
    ) {
        dtpipe::call_in(Some(session), method, params, cb);
    }

    /// Post a closure from any thread to execute on the UI thread.
    pub fn post_ui(&self, f: impl FnOnce() + Send + 'static) {
        let mut task = SendTask::new(std::sync::Arc::new(std::sync::Mutex::new(Some(Box::new(
            f,
        )))));
        post_task(ThreadId::UI, Some(&mut task));
    }
}

type Job = Box<dyn FnOnce()>;

wrap_task! {
    struct Later { job: std::rc::Rc<RefCell<Option<Job>>> }

    impl Task {
        fn execute(&self) {
            if let Some(job) = self.job.borrow_mut().take() {
                job();
            }
        }
    }
}

type SendJob = std::sync::Arc<std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>>;

wrap_task! {
    struct SendTask { job: SendJob }

    impl Task {
        fn execute(&self) {
            if let Ok(mut lock) = self.job.lock()
                && let Some(job) = lock.take()
            {
                job();
            }
        }
    }
}

/// `https://host:port` of a web address.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (matches!(scheme, "http" | "https") && !authority.is_empty())
        .then(|| format!("{scheme}://{authority}"))
}

wrap_cookie_visitor! {
    struct GatherCookies { all: Arc<std::sync::Mutex<Gathered>> }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            _count: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
            _delete_cookie: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if let Some(c) = cookie {
                self.all.lock().unwrap().found.push(format!("{}={}", c.name, c.value));
            }
            1
        }
    }
}

wrap_cookie_visitor! {
    struct EveryCookie {}

    impl CookieVisitor {
        fn visit(
            &self,
            _cookie: Option<&Cookie>,
            _count: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
            delete_cookie: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if let Some(delete) = delete_cookie {
                *delete = 1;
            }
            1
        }
    }
}

wrap_cookie_visitor! {
    struct CookiesOfSite { site: String }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            _count: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
            delete_cookie: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let domain = cookie.map(|c| c.domain.to_string()).unwrap_or_default();
            let rest = domain.trim_start_matches('.').strip_suffix(self.site.as_str());
            if let Some(delete) = delete_cookie
                && rest.is_some_and(|r| r.is_empty() || r.ends_with('.'))
            {
                *delete = 1;
            }
            1
        }
    }
}

/// Sets one Chromium preference; a refusal and its reason go to `refused`.
fn set_preference(
    manager: &impl ImplPreferenceManager,
    refused: &mut Vec<String>,
    name: &str,
    mut value: Option<Value>,
) {
    // Not `default()`: that is a null pointer, and CEF refuses the call without a word.
    let mut error = CefString::from("");
    if manager.set_preference(Some(&name.into()), value.as_mut(), Some(&mut error)) == 0 {
        refused.push(format!("{name}: {error}"));
    }
}

/// True while pages go through another server that an extension, a setting or the computer chose.
fn proxy_in_use() -> bool {
    let mode = private_context()
        .or_else(request_context_get_global_context)
        .and_then(|c| c.preference(Some(&"proxy".into())))
        .and_then(|v| v.dictionary())
        .map(|d| CefString::from(&d.string(Some(&"mode".into()))).to_string());
    match mode.as_deref() {
        Some("fixed_servers" | "pac_script") => true,
        Some("direct") => false,
        _ => system_proxy::is_set(),
    }
}

/// For private windows, the one context all their pages share: a context with no cache path is
/// off the record, so history, cookies, site storage and the web cache stay in memory. CEF's global
/// context is not, even with an empty `cache_path` (AUDIT-45). `None` in a normal window.
fn private_context() -> Option<RequestContext> {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if !s.options.as_ref().is_some_and(|o| o.in_memory) {
            return None;
        }
        if s.private_context.is_none() {
            s.private_context =
                request_context_create_context(Some(&RequestContextSettings::default()), None);
        }
        s.private_context.clone()
    })
}

impl Engine for CefEngine {
    fn create_view(&mut self, url: &str) -> ViewId {
        let id = new_page();
        let mut client = PageClient::new(id);
        let mut delegate = PageView::new(id);
        let mut context = private_context();
        let view = browser_view_create(
            Some(&mut client),
            Some(&CefString::from(url)),
            Some(&BrowserSettings {
                background_color: 0xFFFFFFFF,
                ..Default::default()
            }),
            None,
            context.as_mut(),
            Some(&mut delegate),
        );
        let mut window = PageWindow::new(id, RefCell::new(view));
        window_create_top_level(Some(&mut window));
        id
    }

    fn close_view(&mut self, view: ViewId) {
        leave_full_page(view);
        let was_panel = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let is = s.side_panel == Some(view);
            if is {
                s.side_panel = None;
            }
            is
        });
        if was_panel {
            // The pages take their room back.
            place_all();
        }
        let window = STATE.with(|s| {
            s.borrow_mut().pages.get_mut(&view).and_then(|p| {
                p.closing = true;
                p.window.clone()
            })
        });
        if let Some(w) = window {
            w.close();
        }
    }

    fn set_bounds(&mut self, view: ViewId, bounds: ViewRect) {
        STATE.with(|s| {
            if let Some(p) = s.borrow_mut().pages.get_mut(&view) {
                p.bounds = bounds;
            }
        });
        place(view);
    }

    fn set_visible(&mut self, view: ViewId, visible: bool) {
        if visible {
            self.wake(view);
        } else {
            leave_full_page(view);
        }
        STATE.with(|s| {
            if let Some(p) = s.borrow_mut().pages.get_mut(&view) {
                p.visible = visible;
            }
        });
        place(view);
    }

    fn navigate(&mut self, view: ViewId, url: &str) {
        STATE.with(|s| {
            if let Some(page) = s.borrow_mut().pages.get_mut(&view)
                && page.loading_since.is_some()
            {
                page.loading_since = Some(std::time::Instant::now());
            }
        });
        with_browser(view, |b| {
            if let Some(f) = b.main_frame() {
                f.load_url(Some(&CefString::from(url)));
            }
        });
    }

    fn go_back(&mut self, view: ViewId) {
        with_browser(view, |b| b.go_back());
    }

    fn go_forward(&mut self, view: ViewId) {
        with_browser(view, |b| b.go_forward());
    }

    fn reload(&mut self, view: ViewId) {
        // Chromium asks again over the connection it has, so a page stuck on a bad one stays stuck
        // however often it is reloaded. It can only close all of them: also those of other tabs, so
        // never while a download runs over them (ours have their own).
        let stuck = STATE.with(|s| {
            let s = s.borrow();
            let page = s.pages.get(&view);
            s.cef_downloads.is_empty()
                && page
                    .and_then(|p| p.loading_since)
                    .is_some_and(|since| since.elapsed() >= STUCK)
        });
        with_browser(view, |b| {
            let context = b.host().and_then(|h| h.request_context());
            if let Some(context) = context.filter(|_| stuck) {
                eprintln!("reload: stuck, so over new connections");
                b.stop_load();
                let mut then = ReloadAfter::new(view);
                context.close_all_connections(Some(&mut then));
            } else {
                b.reload();
            }
        });
    }

    fn stop(&mut self, view: ViewId) {
        with_browser(view, |b| b.stop_load());
    }

    fn set_zoom(&mut self, view: ViewId, factor: f64) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                let level = if factor > 0.0 {
                    factor.ln() / 1.2_f64.ln()
                } else {
                    0.0
                };
                host.set_zoom_level(level);
            }
        });
    }

    fn find(&mut self, view: ViewId, text: &str, forward: bool, match_case: bool, next: bool) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                let s = CefString::from(text);
                host.find(Some(&s), forward as i32, match_case as i32, next as i32);
            }
        });
    }

    fn stop_finding(&mut self, view: ViewId, clear_selection: bool) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                host.stop_finding(clear_selection as i32);
            }
        });
    }

    fn run_ui_script(&mut self, script: &str) {
        let frame = STATE.with(|s| {
            s.borrow()
                .ui
                .as_ref()
                .and_then(|v| v.browser())
                .and_then(|b| b.main_frame())
        });
        if let Some(f) = frame {
            f.execute_java_script(Some(&CefString::from(script)), None, 0);
        }
    }

    fn open_devtools(&mut self, view: ViewId) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                if host.has_dev_tools() != 0 {
                    host.close_dev_tools();
                } else {
                    #[cfg(target_os = "linux")]
                    let mut client = Some(location::DevTools::new(view));
                    #[cfg(not(target_os = "linux"))]
                    let mut client: Option<Client> = None;
                    host.show_dev_tools(None, client.as_mut(), None, None);
                }
            }
        });
    }

    fn print(&mut self, view: ViewId) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                host.print();
            }
        });
    }

    fn answer_permission(&mut self, request: u64, allow: bool) {
        let cb = STATE.with(|s| s.borrow_mut().perm_callbacks.remove(&request));
        if let Some(cb) = cb {
            let result = if allow {
                sys::cef_permission_request_result_t::CEF_PERMISSION_RESULT_ACCEPT
            } else {
                sys::cef_permission_request_result_t::CEF_PERMISSION_RESULT_DENY
            };
            cb.cont(result.into());
        }
    }

    fn answer_certificate_error(&mut self, request: u64, proceed: bool) {
        let cb = STATE.with(|s| s.borrow_mut().cert_callbacks.remove(&request));
        if let Some(cb) = cb {
            if proceed {
                cb.cont();
            } else {
                cb.cancel();
            }
        }
    }

    fn download_control(&mut self, id: u32, action: &str) {
        STATE.with(|s| {
            let guard = s.borrow();
            if let Some(cb) = guard.cef_downloads.get(&id) {
                match action {
                    "pause" => cb.pause(),
                    "resume" => cb.resume(),
                    "cancel" => cb.cancel(),
                    _ => {}
                }
            }
        });
    }

    fn set_muted(&mut self, view: ViewId, muted: bool) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                host.set_audio_muted(muted.into());
            }
        });
    }

    fn start_download(&mut self, view: ViewId, url: &str) {
        begin_own(view, url, Own::default());
    }

    fn minimize_window(&mut self) {
        STATE.with(|s| {
            if let Some(w) = s.borrow().main.as_ref() {
                w.minimize();
            }
        });
    }

    fn toggle_maximize_window(&mut self) {
        STATE.with(|s| {
            if let Some(w) = s.borrow().main.as_ref() {
                if w.is_maximized() != 0 {
                    w.restore();
                } else {
                    w.maximize();
                }
            }
        });
    }

    fn close_window(&mut self) {
        self.quit();
    }

    fn toggle_shields_exception(&mut self, host: &str) -> bool {
        let active = SHIELDS.get().is_none_or(|sh| sh.toggle_exception(host));
        if let Some(sh) = SHIELDS.get()
            && page_guard::set_exempt(&sh.exempt_hosts())
        {
            page_rules_changed();
        }
        shields_page::reset_all();
        active
    }

    fn is_shields_active_for(&self, host: &str) -> bool {
        SHIELDS.get().is_none_or(|sh| !sh.is_host_exempt(host))
    }

    fn shields_count(&self, view: ViewId) -> u64 {
        SHIELDS.get().map_or(0, |sh| sh.blocked_count_for_tab(view))
    }

    fn sleep(&mut self, view: ViewId) {
        // Don't call into CEF while STATE is borrowed: load_url fires callbacks that borrow it
        // again, which froze the whole app.
        let frame = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let page = s.pages.get_mut(&view)?;
            if page.visible || page.sleeping {
                return None;
            }
            let frame = page.browser.as_ref().and_then(|b| b.main_frame());
            if let Some(frame) = &frame {
                let url = CefString::from(&frame.url()).to_string();
                if !url.is_empty() && url != "about:blank" {
                    page.saved_url = Some(url);
                }
            }
            page.sleeping = true;
            frame
        });
        if let Some(frame) = frame {
            frame.load_url(Some(&CefString::from("about:blank")));
            // The old page stays in the back/forward cache, memory and all (1.2 GB stayed 1.2 GB):
            // once the blank page is in, ask Chromium to let go of what it can.
            self.after(2_000, move || release_memory(view));
        }
    }

    fn wake(&mut self, view: ViewId) {
        let saved_url = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let page = s.pages.get_mut(&view)?;
            if page.sleeping {
                page.sleeping = false;
                page.restore_scroll = Some(page.scroll_y);
                page.saved_url.take()
            } else {
                None
            }
        });
        if let Some(url) = saved_url {
            with_browser(view, |b| {
                let Some(f) = b.main_frame() else {
                    return;
                };
                // Going back keeps the tab's history: loading the address again would leave the
                // blank page behind, and Back would land on it.
                if CefString::from(&f.url()).to_string() == "about:blank" && b.can_go_back() != 0 {
                    b.go_back();
                } else {
                    f.load_url(Some(&CefString::from(url.as_str())));
                }
            });
        }
    }

    fn is_sleeping(&self, view: ViewId) -> bool {
        STATE.with(|s| {
            s.borrow()
                .pages
                .get(&view)
                .map(|p| p.sleeping)
                .unwrap_or(false)
        })
    }
}

// ---- start-up -----------------------------------------------------------------------------

/// The words of a command line that are not switches (what the program was asked to open).
fn non_switch_arguments(command_line: &mut CommandLine) -> Vec<String> {
    let mut list = CefStringList::new();
    command_line.arguments(Some(&mut list));
    let raw: *mut sys::_cef_string_list_t = (&mut list).into();
    let mut out = Vec::new();
    // SAFETY: `raw` is the live list just filled by CEF and kept until `list` drops. Each value is
    // copied into a string CEF allocated, read within its length, and cleared again.
    unsafe {
        for i in 0..sys::cef_string_list_size(raw).min(64) {
            let mut value: sys::cef_string_utf16_t = std::mem::zeroed();
            if sys::cef_string_list_value(raw, i, &mut value) != 0 && !value.str_.is_null() {
                let units = std::slice::from_raw_parts(value.str_, value.length);
                out.push(String::from_utf16_lossy(units));
            }
            sys::cef_string_utf16_clear(&mut value);
        }
    }
    out
}

wrap_browser_process_handler! {
    struct Process {}

    impl BrowserProcessHandler {
        fn default_client(&self) -> Option<Client> {
            Some(StrayClient::new())
        }

        /// The app was started again while it is running. CEF's default is to open a plain
        /// Chrome window; bring ours forward instead.
        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            current_directory: Option<&CefString>,
        ) -> i32 {
            let arguments = command_line.map(non_switch_arguments).unwrap_or_default();
            if !arguments.is_empty() {
                emit(Event::OpenRequested {
                    arguments,
                    directory: current_directory.map(CefString::to_string).unwrap_or_default(),
                });
            }
            CefEngine.to_front();
            1
        }

        fn on_before_child_process_launch(&self, command_line: Option<&mut CommandLine>) {
            let prefix = STATE.with(|s| s.borrow().ui_prefix.clone());
            if let Some(c) = command_line {
                c.append_switch_with_value(
                    Some(&CefString::from(UI_PREFIX_SWITCH)),
                    Some(&CefString::from(prefix.as_str())),
                );
                // Also for the graphics and network helpers, which don't look at it.
                c.append_switch_with_value(
                    Some(&CefString::from(page_guard::SWITCH)),
                    Some(&CefString::from(page_guard::current().to_text().as_str())),
                );
            }
        }

        fn on_context_initialized(&self) {
            let (dir, suffix, title, maximized, place) = STATE.with(|s| {
                let s = s.borrow();
                let o = s.options.as_ref().expect("start options are set before CEF starts");
                (o.ui_dir.clone(), o.ui_suffix.clone(), o.title.clone(), o.maximized, o.place)
            });
            // Without the files too: then the page that says so comes from the program itself, and its
            // button looks for them again.
            let root = dir.unwrap_or_else(|| {
                let program = std::env::current_exe().unwrap_or_default();
                program.with_file_name("ui")
            });
            register_scheme_handler_factory(
                Some(&CefString::from(ui_scheme::SCHEME)),
                Some(&CefString::from(ui_scheme::HOST)),
                Some(&mut ui_scheme::UiSchemeFactory::new(root)),
            );
            let url = format!("{}index.html{suffix}", ui_scheme::prefix());
            let mut client = UiClient::new();
            let mut delegate = UiView::new();
            let ui = browser_view_create(
                Some(&mut client),
                Some(&CefString::from(url.as_str())),
                Some(&BrowserSettings { background_color: 0xFF000000, ..Default::default() }),
                None,
                None,
                Some(&mut delegate),
            );
            let mut window = MainWindow::new(RefCell::new(ui), title, maximized, place);
            window_create_top_level(Some(&mut window));
        }
    }
}

wrap_app! {
    struct EngineApp;

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let is_browser = process_type.map(CefString::to_string).unwrap_or_default().is_empty();
            if let Some(cmd) = command_line {
                // Our design stacks owned page windows at screen positions, which Wayland does not
                // allow (D-030), and CEF crashes creating such a window on Wayland. So run on X11:
                // XWayland in a Wayland session. A switch given by hand wins (for experiments).
                #[cfg(target_os = "linux")]
                if is_browser && cmd.has_switch(Some(&CefString::from("ozone-platform"))) == 0 {
                    cmd.append_switch_with_value(
                        Some(&CefString::from("ozone-platform")),
                        Some(&CefString::from("x11")),
                    );
                }
                #[cfg(target_os = "linux")]
                if is_browser
                    && let Some(chip) = FILM_CHIP.get().and_then(|p| p.to_str())
                    && cmd.has_switch(Some(&"hardware-video-device-path".into())) == 0
                {
                    cmd.append_switch_with_value(
                        Some(&"hardware-video-device-path".into()),
                        Some(&chip.into()),
                    );
                }
                // A private window writes no log file: Chromium would put `chrome_debug.log` (console
                // messages, addresses) in its folder, and on Windows that open file blocked removing
                // the folder at exit (found by `private_disk.py` in CI).
                if is_browser && PRIVATE_WINDOW.load(std::sync::atomic::Ordering::Relaxed) {
                    cmd.append_switch(Some(&CefString::from("disable-logging")));
                }
                if is_browser
                    && let Some(paths) = EXTENSION_PATHS.get().filter(|p| !p.is_empty())
                {
                    cmd.append_switch_with_value(
                        Some(&CefString::from("load-extension")),
                        Some(&CefString::from(paths.join(",").as_str())),
                    );
                }
                // Reading aloud (Q-14): on Linux Chromium only asks the system for voices when told to.
                #[cfg(target_os = "linux")]
                if is_browser {
                    cmd.append_switch(Some(&CefString::from("enable-speech-dispatcher")));
                }
                // Never take in extensions that other programs register for Chrome (the Windows
                // registry, Linux's shared folders): Chromium would download and run them (L-13).
                if is_browser {
                    cmd.append_switch(Some(&CefString::from("disable-default-apps")));
                }
                // A private channel to Chromium for loading/removing extensions while running.
                if is_browser && let Some(pipes) = DTPIPE_SWITCH.get() {
                    cmd.append_switch(Some(&CefString::from("remote-debugging-pipe")));
                    cmd.append_switch_with_value(
                        Some(&CefString::from("remote-debugging-io-pipes")),
                        Some(&CefString::from(pipes.as_str())),
                    );
                    cmd.append_switch(Some(&CefString::from("enable-unsafe-extension-debugging")));
                }
                // Linux keeps the web cache in the cache folder, not with the profile (L-11).
                if is_browser && let Some(dir) = DISK_CACHE_DIR.get() {
                    cmd.append_switch_with_value(
                        Some(&CefString::from("disk-cache-dir")),
                        Some(&CefString::from(dir.as_str())),
                    );
                }
                // P5-03: Process and cache tuning (documented Chromium flags)
                // 1 GB: at 256 MB, big sites pushed each other's program files out (Q-40).
                cmd.append_switch_with_value(
                    Some(&CefString::from("disk-cache-size")),
                    Some(&CefString::from("1073741824")),
                );
                #[cfg(not(target_os = "linux"))]
                let features = "IntensiveWakeUpThrottling,WebContentsDiscard";
                // Linux: Chromium would find a place by sending the Wi-Fi networks around the computer
                // to Google (G-01). `PlatformOnly` leaves that part out for good, there is no way
                // back to it. What a page gets comes from us (`location.rs`).
                // Checked by `linux_location_leak.py`.
                #[cfg(target_os = "linux")]
                let features = "IntensiveWakeUpThrottling,WebContentsDiscard,\
                    LocationProviderManager:LocationProviderManagerMode/PlatformOnly";
                // No location for any site, also not one that was allowed before (that stays written
                // down). For a whole run; `set_location` does the same while the browser runs.
                #[cfg(target_os = "linux")]
                if is_browser && location::shut() {
                    cmd.append_switch_with_value(
                        Some(&CefString::from("force-fieldtrials")),
                        Some(&CefString::from("PermissionsKillSwitch/Location")),
                    );
                    cmd.append_switch_with_value(
                        Some(&CefString::from("force-fieldtrial-params")),
                        Some(&CefString::from(
                            "PermissionsKillSwitch.Location:Geolocation/blocked",
                        )),
                    );
                }
                cmd.append_switch_with_value(
                    Some(&CefString::from("enable-features")),
                    Some(&CefString::from(features)),
                );
                // AUDIT-01: page views are separate top-level windows that cover our UI window.
                // Chromium's native occlusion tracking would treat the UI as hidden and stop
                // painting it, leaving the Helm and notch blank. Keep it painting.
                // Merge into an existing `disable-features` instead of adding a second one.
                let name = CefString::from("disable-features");
                let existing = if cmd.has_switch(Some(&name)) != 0 {
                    CefString::from(&cmd.switch_value(Some(&name))).to_string()
                } else {
                    String::new()
                };
                let merged = if existing.is_empty() {
                    "CalculateNativeWinOcclusion".to_string()
                } else {
                    format!("{existing},CalculateNativeWinOcclusion")
                };
                cmd.append_switch_with_value(
                    Some(&name),
                    Some(&CefString::from(merged.as_str())),
                );
                // Our private DevTools pipe makes Chromium report `navigator.webdriver = true`, which
                // anti-bot checks (Cloudflare, captchas) read as "automated browser" and refuse.
                // Nothing automates the pages, so say so.
                if is_browser {
                    let blink = CefString::from("disable-blink-features");
                    let old = if cmd.has_switch(Some(&blink)) != 0 {
                        CefString::from(&cmd.switch_value(Some(&blink))).to_string()
                    } else {
                        String::new()
                    };
                    let all = if old.is_empty() {
                        "AutomationControlled".to_string()
                    } else {
                        format!("{old},AutomationControlled")
                    };
                    cmd.append_switch_with_value(Some(&blink), Some(&CefString::from(all.as_str())));
                }
                // AUDIT-01 (found with a real screen capture, 21 Nov 2026): with DirectComposition
                // on, Windows shows the UI window's content only where no page window sits on
                // top, ignoring the holes cut into the page windows, so the Helm and notch were
                // empty grey shapes. Without it the holes show the UI.
                // CONSTELLATIONS_DIRECT_COMPOSITION=1 turns the fix off (for comparing CPU use).
                if std::env::var_os("CONSTELLATIONS_DIRECT_COMPOSITION").is_none() {
                    cmd.append_switch(Some(&CefString::from("disable-direct-composition")));
                }
                cmd.append_switch(Some(&CefString::from("disable-backgrounding-occluded-windows")));
                cmd.append_switch(Some(&CefString::from("disable-renderer-backgrounding")));
                cmd.append_switch_with_value(
                    Some(&CefString::from("js-flags")),
                    Some(&CefString::from("--max_old_space_size=512")),
                );
            }
        }
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(Process::new())
        }
        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(BridgeRenderer::new())
        }
        // Runs in every process (browser and helpers).
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            if let Some(r) = registrar {
                r.add_custom_scheme(Some(&CefString::from(ui_scheme::SCHEME)), ui_scheme::options());
            }
        }
    }
}

/// What CEF's `bootstrap.exe` hands over for the sandbox on Windows; null without it.
static SANDBOX_INFO: std::sync::atomic::AtomicPtr<u8> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Windows: before [`run`], with the pointer `RunWinMain` got. Chromium's sandbox is on then.
pub fn use_sandbox(info: *mut u8) {
    SANDBOX_INFO.store(info, std::sync::atomic::Ordering::Relaxed);
}

/// Where our UI finds the translation models (Q-09b). Before [`run`].
pub fn set_translation_models(folder: std::path::PathBuf) {
    let _ = ui_scheme::MODELS.set(folder);
}

/// Run the engine. In a helper process this returns [`Role::Helper`] at once. In the main
/// process it opens the window, calls `on_ready` once the main window exists, and returns when
/// the user closes it.
pub fn run(
    options: impl FnOnce() -> StartOptions,
    on_ready: impl FnOnce(CefEngine) + 'static,
    // Another copy can start from the shutdown on, while this one still tidies up.
    on_closing: impl FnOnce(),
) -> Result<Role, StartError> {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let sandbox_info = SANDBOX_INFO.load(std::sync::atomic::Ordering::Relaxed);
    let args = args::Args::new();
    let cmd_line = args.as_cmd_line().ok_or(StartError::BadCommandLine)?;

    // CEF starts helper processes with the same executable and a `--type=` switch.
    let is_browser = cmd_line.has_switch(Some(&CefString::from("type"))) != 1;
    // Helper processes need the app too: the renderer side of the UI bridge lives in it.
    let mut helper_app = EngineApp::new();
    let code = execute_process(
        Some(args.as_main_args()),
        Some(&mut helper_app),
        sandbox_info,
    );
    if !is_browser {
        return Ok(Role::Helper(code.max(0)));
    }
    // First thing: on Linux the pipes need two particular file descriptors (3 and 4).
    if let Some(pipes) = dtpipe::setup() {
        let _ = DTPIPE_SWITCH.set(pipes);
    }

    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty())
        && cmd_line.has_switch(Some(&CefString::from("ozone-platform"))) != 1
    {
        return Err(StartError::NoXDisplay);
    }

    // The sandbox is on (see `no_sandbox` below): say so in words where it cannot work.
    #[cfg(target_os = "linux")]
    if let Some(why) = sandbox::blocked() {
        return Err(StartError::NoSandbox(why));
    }

    let options = options();
    let _ = EXTENSION_PATHS.set(options.extension_paths.clone());
    // An extension with a side panel needs its worker helped as it starts, so this is set up now,
    // before Chromium starts any (see `dtpipe::watch_workers`).
    if options
        .extension_paths
        .iter()
        .any(|dir| manifest_asks_for(dir, "sidePanel"))
    {
        dtpipe::watch_workers();
    }
    PRIVATE_WINDOW.store(options.in_memory, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "linux")]
    location::begin(options.location);
    if !options.in_memory && options.cache_dir != options.profile_dir {
        let _ = DISK_CACHE_DIR.set(options.cache_dir.to_string_lossy().into_owned());
    }
    if !options.profile_dir.as_os_str().is_empty() {
        let _ = std::fs::create_dir_all(&options.profile_dir);
        // History, chats and what devices told: not for other users of this computer.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mine = std::fs::Permissions::from_mode(0o700);
            let _ = std::fs::set_permissions(&options.profile_dir, mine);
        }
    }
    let settings = Settings {
        // Linux: Chromium's own sandbox (user namespaces; it refuses to start without one).
        // Windows: on when CEF's bootstrap program started us, which is how it is installed (Q-16).
        no_sandbox: i32::from(!cfg!(target_os = "linux") && sandbox_info.is_null()),
        // Also set for private windows: left empty, CEF uses a shared folder in the user's
        // settings. Their pages are off the record whatever this says (`private_context`).
        root_cache_path: if options.profile_dir.as_os_str().is_empty() {
            CefString::default()
        } else {
            CefString::from(options.profile_dir.to_string_lossy().as_ref())
        },
        ..Default::default()
    };
    // Never the shared temp folder: the lists folder holds scripts that run in pages, so it must
    // be one only this user can write. A private window reads the lists the normal one fetched.
    let shields_dir = if options.profile_dir.as_os_str().is_empty() {
        options.cache_dir.join("shields")
    } else {
        options.profile_dir.join("shields")
    };
    let lists_dir = if options.cache_dir == options.profile_dir {
        shields_dir.clone()
    } else {
        options.cache_dir.join("shields")
    };
    let shields = SHIELDS.get_or_init(|| Arc::new(shields::Shields::new(shields_dir, lists_dir)));
    page_guard::set_exempt(&shields.exempt_hosts());
    shields.clone().update_filters_background();

    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.ui_prefix = ui_scheme::prefix();
        s.options = Some(options);
    });
    ON_READY.with(|r| *r.borrow_mut() = Some(Box::new(on_ready)));

    let mut app = EngineApp::new();
    if initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        sandbox_info,
    ) != 1
    {
        return Err(StartError::InitializeFailed);
    }
    run_message_loop();
    #[cfg(target_os = "linux")]
    x11::forget_pointer();
    on_closing();
    shutdown();
    Ok(Role::BrowserFinished)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_comes_back_to_a_place_that_can_be_seen() {
        let r = |x, y, width, height| engine_api::Rect {
            x,
            y,
            width,
            height,
        };
        let screens = [r(0, 0, 1920, 1040), r(1920, 0, 2560, 1400)];
        let at = |p| super::placed(p, &screens);
        assert_eq!(
            at(r(100, 80, 1100, 700)),
            Some(r(100, 80, 1100, 700)),
            "as it was"
        );
        assert_eq!(
            at(r(2000, 50, 1300, 900)),
            Some(r(2000, 50, 1300, 900)),
            "on the second screen"
        );
        assert_eq!(
            at(r(-300, 900, 1000, 700)),
            Some(r(0, 340, 1000, 700)),
            "pushed back in"
        );
        assert_eq!(at(r(9000, 9000, 1100, 700)), None, "that screen is gone");
        assert_eq!(
            at(r(i32::MAX, i32::MIN, i32::MAX, i32::MAX)),
            None,
            "nonsense in the file"
        );
        assert_eq!(super::placed(r(0, 0, 1000, 700), &[]), None);
        let small = super::placed(r(50, 50, 1300, 900), &[r(0, 0, 1024, 728)]);
        assert_eq!(small, Some(r(0, 0, 1024, 728)), "a smaller screen now");
    }

    #[test]
    fn only_the_web_stores_install_download_is_taken_from_chromium() {
        let store = "https://clients2.google.com/service/update2/crx?response=redirect&x=id%3Dabc%26installsource%3Dondemand%26uc";
        assert!(super::is_store_install(store));
        for other in [
            "https://clients2.google.com/service/update2/crx?x=id%3Dabc%26uc",
            "https://example.com/service/update2/crx?installsource%3Dondemand",
            "https://example.com/tool.crx",
            "",
        ] {
            assert!(!super::is_store_install(other), "{other}");
        }
    }
}

#[cfg(test)]
mod permission_tests {
    use super::*;

    #[test]
    fn chromiums_list_is_read() {
        let kept = serde_json::json!({
            "media_stream_camera": {"https://b.example:443,*": {"setting": 1}},
            "geolocation_with_options": {"https://a.example:8443,*": {"setting": {"approximate": 1, "precise": 2}}},
            "notifications": {
                "https://a.example:8443,*": {"setting": 2},
                "chrome-extension://abc/,*": {"setting": 1},
                "*,*": {"setting": 1},
                "http://localhost:80,*": {"setting": 0}
            },
            "cookies": {
                "https://c.example:443,*": {"setting": 1},
                "https://[*.]shop.example:443,*": {"setting": 4},
                "[*.]shop.example,*": {"setting": 4},
                "[*.]shop.example:8080,*": {"setting": 4}
            }
        });
        let list = permissions_in(&kept);
        let short: Vec<_> = list
            .iter()
            .map(|p| (p.site.as_str(), p.kind.as_str(), p.allowed))
            .collect();
        assert_eq!(
            short,
            [
                ("https://a.example:8443", "location", true),
                ("https://a.example:8443", "notifications", false),
                ("https://b.example", "camera", true),
                ("shop.example", "close", true),
            ]
        );
        assert!(permissions_in(&serde_json::Value::Null).is_empty());
    }

    #[test]
    fn what_was_typed_in_chromiums_address_bar_is_told_apart() {
        // Numbers seen from Chromium 156 (31 Dec 2026): a search and an address from the bar, a window
        // of an extension, and a link that began a chain.
        for typed in [0x0200_0005, 0x0200_0001, 5, 9, 10, 0x1000_0009] {
            assert!(from_address_bar(typed), "{typed:x}");
        }
        for other in [0, 6, 7, 8, 0x3000_0000, 0x4000_0000, 0x0100_0008] {
            assert!(!from_address_bar(other), "{other:x}");
        }
    }

    #[test]
    fn camera_and_microphone_together_are_named_together() {
        use sys::cef_permission_request_types_t as T;
        let (camera, mic) = (
            T::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32,
            T::CEF_PERMISSION_TYPE_MIC_STREAM as u32,
        );
        assert_eq!(permission_kind(camera), PermissionKind::Camera);
        assert_eq!(permission_kind(mic), PermissionKind::Microphone);
        assert_eq!(
            permission_kind(camera | mic),
            PermissionKind::CameraAndMicrophone
        );
    }
}
