//! Where the location comes from that a website gets (Linux, Phase G).
//!
//! Whether a site may know it at all stays Chromium's business: its question, what was allowed, pages
//! inside others. This decides what there is to know, and only ever tells Chromium, tab by tab:
//!
//! - [`Source::Off`]: nothing. Every site hears "denied" at once, also one that was allowed before.
//! - [`Source::System`]: what the shell got from the desktop (`give_location`). It is asked to get it
//!   (`Event::LocationWanted`) while a page that may have it wants it, and only then.
//! - [`Source::Fixed`]: the same place for everybody. No service is asked.
//!
//! **Chromium 156 must never look for a place itself on Linux.** Its own way to the desktop's portal
//! (`location_provider_linux_portal.cc`) uses a D-Bus connection that belongs to another thread, and
//! one check later the whole browser ends. (Newer Chromium has it repaired.) It does not look as long
//! as a page was given something, and "there is none" counts. So every page is given that when it is
//! made, it is never taken away again, and extensions, which have pages without a tab, get none at all.
//!
//! Off is a lock over all sites that Chromium keeps in memory (`Browser.setPermission` over the private
//! DevTools pipe), so it can be opened and closed while the browser runs, and a page that is being told
//! hears of it. A private window has a profile of its own that the pipe does not reach: there it is
//! Chromium's kill switch, for as long as the window is open.

use super::*;
use serde_json::json;

/// Degrees and metres; what is not known is `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    /// How far off it may be.
    pub accuracy: f64,
    pub altitude: Option<f64>,
    /// Degrees from north, and metres a second.
    pub heading: Option<f64>,
    pub speed: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Source {
    #[default]
    Off,
    System,
    Fixed(Place),
}

/// What the script in each page (`location_page.js`) says in the console, and the message back to it.
pub(crate) const SAYS: &str = "__ody_place__:";
pub(crate) const MESSAGE: &str = "constellations-location";
const PAGE: &str = include_str!("location_page.js");
/// DevTools' only way to the page is `DevToolsHost.sendMessageToEmbedder`, which its own scripts take
/// over when they start; before that, what goes through it is put right.
const DEVTOOLS: &str = include_str!("location_devtools.js");
/// Frames of one tab that are listened to.
const FRAMES: usize = 64;

static SOURCE: std::sync::Mutex<Source> = std::sync::Mutex::new(Source::Off);

/// What the pages of the tabs want just now, and what the shell got for them.
#[derive(Default)]
struct Wanted {
    /// Tab -> document (a name it gave itself) -> whether it asked for the exact place.
    tabs: HashMap<ViewId, HashMap<String, bool>>,
    place: Option<Place>,
    /// The desktop has none.
    lost: bool,
}

thread_local! {
    static WANTED: RefCell<Wanted> = RefCell::default();
    /// Private windows: the sites a tab's page asked about. The answer is forgotten with the page.
    static ASKED: RefCell<HashMap<ViewId, Vec<String>>> = RefCell::default();
    /// Page processes: the function `location_page.js` gave us, for each document.
    static PAGES: RefCell<Vec<(V8Context, V8Value)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn source() -> Source {
    *SOURCE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Before Chromium starts.
pub(crate) fn begin(source: Source) {
    *SOURCE.lock().unwrap_or_else(|e| e.into_inner()) = source;
}

/// Whether the lock has to last for the whole run, because the other one can not be reached.
pub(crate) fn shut() -> bool {
    source() == Source::Off
        && (PRIVATE_WINDOW.load(std::sync::atomic::Ordering::Relaxed)
            || DTPIPE_SWITCH.get().is_none())
}

/// What a page of this tab gets from now on: a place, or that there is none.
fn tell_page(browser: &Browser, place: Option<Place>) -> bool {
    let (Some(host), Some(params)) = (browser.host(), dictionary_value_create()) else {
        return false;
    };
    if let Some(p) = place {
        for (name, value) in [
            ("latitude", Some(p.latitude)),
            ("longitude", Some(p.longitude)),
            ("accuracy", Some(p.accuracy)),
            ("altitude", p.altitude),
            ("heading", p.heading),
            ("speed", p.speed),
        ] {
            if let Some(value) = value {
                params.set_double(Some(&CefString::from(name)), value);
            }
        }
    }
    host.execute_dev_tools_method(
        shields_page::next_id(),
        Some(&CefString::from("Emulation.setGeolocationOverride")),
        Some(&mut params.clone()),
    ) != 0
}

/// A tab was made. Before its page can run: see above. False: it could not be told.
pub(crate) fn new_page(browser: &Browser) -> bool {
    tell_page(
        browser,
        match source() {
            Source::Fixed(place) => Some(place),
            _ => None,
        },
    )
}

/// [`new_page`] for a tab that may have a place already: it keeps it.
pub(crate) fn again(view: ViewId) {
    let now = WANTED.with(|w| {
        let w = w.borrow();
        w.place.filter(|_| w.tabs.contains_key(&view))
    });
    with_browser(view, |b| {
        match now {
            Some(place) if source() == Source::System => tell_page(b, Some(place)),
            _ => new_page(b),
        };
    });
}

fn frames(browser: &Browser) -> Vec<Frame> {
    let mut ids = CefStringList::new();
    browser.frame_identifiers(Some(&mut ids));
    ids.into_iter()
        .filter_map(|id| browser.frame_by_identifier(Some(&CefString::from(id.as_str()))))
        .collect()
}

/// Whether Chromium lets any site in this tab have the location. A page can say what it likes in the
/// console; without this nobody asks the desktop.
fn someone_may(browser: &Browser) -> bool {
    let Some(context) = browser.host().and_then(|h| h.request_context()) else {
        return false;
    };
    let top = browser.main_frame().map(|f| CefString::from(&f.url()));
    let kind = sys::cef_content_setting_types_t::CEF_CONTENT_SETTING_TYPE_GEOLOCATION;
    let yes = sys::cef_content_setting_values_t::CEF_CONTENT_SETTING_VALUE_ALLOW;
    frames(browser).iter().any(|f| {
        let url = CefString::from(&f.url());
        // A window or frame without an address of its own belongs to the page that made it. Which one
        // that was, only Chromium knows: any allowed site will do here.
        if url.to_string().starts_with("about:") {
            let all = CefEngine.site_permissions();
            return all.iter().any(|p| p.allowed && p.kind == "location");
        }
        context.content_setting(Some(&url), top.as_ref(), kind.into()) == yes.into()
    })
}

/// To the documents of a tab: the desktop has no place, or has one again.
fn send_lost(browser: &Browser, lost: bool) {
    for frame in frames(browser) {
        if let Some(mut message) = process_message_create(Some(&CefString::from(MESSAGE))) {
            if let Some(args) = message.argument_list() {
                args.set_bool(0, i32::from(lost));
            }
            frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
        }
    }
}

/// `document:0` (not any more), `document:1` (roughly) or `document:2` (exactly).
fn read(text: &str) -> Option<(&str, Option<bool>)> {
    let (document, level) = text.split_once(':')?;
    let named =
        (1..=16).contains(&document.len()) && document.bytes().all(|b| b.is_ascii_alphanumeric());
    let level = match level {
        "0" => None,
        "1" => Some(false),
        "2" => Some(true),
        _ => return None,
    };
    named.then_some((document, level))
}

/// Browser process: a page said that it wants the location, or no longer.
pub(crate) fn heard(view: ViewId, text: &str) {
    let Some((document, level)) = read(text) else {
        return;
    };
    if level.is_some() {
        let mut may = false;
        with_browser(view, |b| may = someone_may(b));
        if source() == Source::Off || !may {
            // Chromium decides differently than we do: an answer, not silence.
            return with_browser(view, |b| send_lost(b, true));
        }
    }
    let (new, place, lost) = WANTED.with(|w| {
        let mut w = w.borrow_mut();
        let new = level.is_some() && !w.tabs.contains_key(&view);
        match level {
            Some(exact) => {
                let tab = w.tabs.entry(view).or_default();
                if tab.len() < FRAMES || tab.contains_key(document) {
                    tab.insert(document.to_string(), exact);
                }
            }
            None => {
                if let Some(tab) = w.tabs.get_mut(&view) {
                    tab.remove(document);
                }
            }
        }
        (new, w.place, w.lost)
    });
    if new && source() == Source::System {
        // Others are being told already.
        with_browser(view, |b| {
            if place.is_some() {
                tell_page(b, place);
            } else if lost {
                send_lost(b, true);
            }
        });
    }
    tidy(view);
}

/// A site asks the user. In a private window the answer is good for this page only.
pub(crate) fn asked(view: ViewId, site: &str, requested: u32) {
    let kind = sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_GEOLOCATION as u32;
    if requested & kind != 0 && PRIVATE_WINDOW.load(std::sync::atomic::Ordering::Relaxed) {
        ASKED.with(|a| {
            let mut a = a.borrow_mut();
            a.entry(view).or_default().push(site.to_string());
        });
    }
}

/// The tab shows another page now, or is gone.
pub(crate) fn left(view: ViewId) {
    // Answers of pages that are not using it just now are forgotten too: another tab of the same site
    // asks for itself.
    let idle: Vec<String> = ASKED.with(|a| {
        let mut a = a.borrow_mut();
        let using: Vec<ViewId> = WANTED.with(|w| w.borrow().tabs.keys().copied().collect());
        let done = a.extract_if(|v, _| *v == view || !using.contains(v));
        done.flat_map(|(_, sites)| sites).collect()
    });
    for site in idle {
        CefEngine.forget_permission(&site, "location");
    }
    let had = WANTED.with(|w| {
        w.borrow_mut()
            .tabs
            .get_mut(&view)
            .is_some_and(|t| !std::mem::take(t).is_empty())
    });
    if had {
        tidy(view);
    }
}

/// Takes the place back from a tab that no longer wants it, and tells the shell who still does.
fn tidy(view: ViewId) {
    let (done, views, exact) = WANTED.with(|w| {
        let mut w = w.borrow_mut();
        let done = w.tabs.get(&view).is_some_and(HashMap::is_empty);
        if done {
            w.tabs.remove(&view);
        }
        if w.tabs.is_empty() {
            (w.place, w.lost) = (None, false);
        }
        let mut views: Vec<ViewId> = w.tabs.keys().copied().collect();
        views.sort_unstable();
        let exact = w.tabs.values().flat_map(HashMap::values).any(|e| *e);
        (done, views, exact)
    });
    if done && source() == Source::System {
        with_browser(view, |b| {
            tell_page(b, None);
        });
    }
    emit(Event::LocationWanted { views, exact });
}

/// Page process: puts `location_page.js` into a new document.
pub(crate) fn guard(context: &mut V8Context) {
    let (mut result, mut exception) = (None, None);
    context.eval(
        Some(&CefString::from(PAGE)),
        Some(&CefString::from("constellations://location")),
        1,
        Some(&mut result),
        Some(&mut exception),
    );
    if let Some(function) = result.filter(|f| f.is_function() != 0) {
        PAGES.with(|p| p.borrow_mut().push((context.clone(), function)));
    }
}

/// Page process: a window of DevTools. "No override" under Sensors would take the page's place away, and
/// then Chromium looks for one itself and ends the whole browser (see above). It says "there is none"
/// instead, which is as good as what this browser gives a page that has no place.
pub(crate) fn guard_devtools(frame: &Frame, context: &mut V8Context) {
    if !CefString::from(&frame.url())
        .to_string()
        .starts_with("devtools://")
    {
        return;
    }
    let (mut result, mut exception) = (None, None);
    context.eval(
        Some(&CefString::from(DEVTOOLS)),
        Some(&CefString::from("constellations://location-devtools")),
        1,
        Some(&mut result),
        Some(&mut exception),
    );
}

/// Page process: the document is gone.
pub(crate) fn released(context: &mut V8Context) {
    PAGES.with(|p| {
        p.borrow_mut()
            .retain(|(c, _)| c.is_same(Some(&mut context.clone())) == 0);
    });
}

/// Page process: what the browser says ([`MESSAGE`]).
pub(crate) fn told(frame: &Frame, message: &ProcessMessage) {
    let lost = message.argument_list().is_some_and(|a| a.bool(0) != 0);
    let id = CefString::from(&frame.identifier()).to_string();
    let here: Vec<(V8Context, V8Value)> = PAGES.with(|p| {
        let of = |c: &V8Context| {
            c.frame()
                .map(|f| CefString::from(&f.identifier()).to_string())
        };
        p.borrow()
            .iter()
            .filter(|(c, _)| of(c).as_ref() == Some(&id))
            .cloned()
            .collect()
    });
    for (mut context, function) in here {
        if context.enter() == 0 {
            continue;
        }
        let value = v8_value_create_bool(i32::from(lost));
        function.execute_function_with_context(Some(&mut context), None, Some(&[value]));
        context.exit();
    }
}

// DevTools can give a page a place of its own ("Sensors"), and with them goes what we had given it.
wrap_client! {
    pub(crate) struct DevTools { view: ViewId }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(DevToolsLife::new(self.view))
        }
    }
}

wrap_life_span_handler! {
    struct DevToolsLife { view: ViewId }

    impl LifeSpanHandler {
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            let view = self.view;
            // The connection of DevTools to the page may end a little later than its window.
            again(view);
            CefEngine.after(300, move || again(view));
        }
    }
}

impl CefEngine {
    /// What the desktop said about where this computer is; `None`: it does not know, or can't be asked.
    /// Only for the tabs that want it now. Call on the UI thread.
    pub fn give_location(&self, place: Option<Place>) {
        if source() != Source::System {
            return;
        }
        let views: Vec<ViewId> = WANTED.with(|w| {
            let mut w = w.borrow_mut();
            (w.place, w.lost) = (place, place.is_none());
            w.tabs.keys().copied().collect()
        });
        for view in views {
            with_browser(view, |b| {
                tell_page(b, place);
                if place.is_none() {
                    send_lost(b, true);
                }
            });
        }
    }

    /// From now on the location comes from here. `extensions`: Chromium's ids of those that run; they
    /// get none (see above). `done` runs on another thread once no page can get anything else any more.
    /// Call on the UI thread.
    pub fn set_location(
        &self,
        source: Source,
        extensions: &[String],
        done: impl FnOnce(Result<(), String>) + Send + 'static,
    ) {
        begin(source);
        WANTED.with(|w| {
            let mut w = w.borrow_mut();
            (w.place, w.lost) = (None, false);
        });
        let tell_all = || {
            let pages: Vec<Browser> = STATE.with(|s| {
                let s = s.borrow();
                s.pages.values().filter_map(|p| p.browser.clone()).collect()
            });
            for page in &pages {
                new_page(page);
            }
        };
        if PRIVATE_WINDOW.load(std::sync::atomic::Ordering::Relaxed) {
            tell_all();
            return done(Ok(()));
        }
        if source == Source::Off {
            dtpipe::call("Browser.setPermission", denied(None), move |r| {
                CefEngine.post_ui(tell_all);
                done(r.map(|_| ()));
            });
            return;
        }
        // What the pages get first, then the lock opens.
        tell_all();
        dtpipe::call("Browser.resetPermissions", json!({}), move |r| {
            done(r.map(|_| ()));
        });
        for id in extensions {
            self.no_location_for(id);
        }
    }

    /// An extension started: its pages without a tab must not ask for the location.
    pub fn no_location_for(&self, extension: &str) {
        if source() == Source::Off {
            return;
        }
        let origin = format!("chrome-extension://{extension}");
        dtpipe::call("Browser.setPermission", denied(Some(origin)), |r| {
            if let Err(e) = r {
                eprintln!("Location: an extension could not be left out: {e}");
            }
        });
    }
}

fn denied(origin: Option<String>) -> serde_json::Value {
    let mut params = json!({ "permission": { "name": "geolocation" }, "setting": "denied" });
    if let Some(o) = origin {
        params["origin"] = json!(o);
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_page_says_is_read_strictly() {
        assert_eq!(read("k3x9:0"), Some(("k3x9", None)));
        assert_eq!(read("k3x9:1"), Some(("k3x9", Some(false))));
        assert_eq!(read("k3x9:2"), Some(("k3x9", Some(true))));
        for bad in [
            "",
            ":1",
            "k3x9",
            "k3x9:3",
            "k3x9:",
            "k 9:1",
            "a:b:1",
            "aaaaaaaaaaaaaaaaa:1",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }
}
