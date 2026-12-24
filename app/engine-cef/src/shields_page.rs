//! What Shields puts into a page (N-07): uBlock's scriptlets and hiding CSS before the page's own
//! scripts run, and the general hiding rules once its classes and ids are known.
//!
//! Both go through the DevTools protocol from this side. The page has no way to call us: we ask it
//! for its class names, and treat the answer as untrusted words to look up in the lists.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use cef::*;
use engine_api::ViewId;

use crate::{CefEngine, SHIELDS, with_browser};

/// DevTools message ids of ours start here, clear of the screenshot ones.
const FIRST_ID: i32 = 0x2000_0000;
/// Class names and ids of the page, capped so a huge page can't send megabytes.
const NAMES_JS: &str = "(()=>{const c=new Set(),i=new Set();for(const e of document.querySelectorAll('[class],[id]')){if(typeof e.id==='string'&&e.id)i.add(e.id);for(const k of e.classList)c.add(k);if(c.size>8000||i.size>8000)break}return [[...c],[...i]]})()";

#[derive(Default)]
struct PageState {
    /// Host names whose script is registered in this browser.
    hosts: HashSet<String>,
    enabled: bool,
    /// What Chromium calls the registered scripts: the only way to take one back. `Page.disable`
    /// leaves them, and they run again beside the new ones (Q-37).
    scripts: Vec<String>,
    /// The script registered for the navigation under way, with its host: run on the document
    /// itself too, should Chromium not have had it in time (Windows, a restored tab).
    fresh: Option<(String, String)>,
    /// Keeps the answer listener alive.
    observer: Option<Registration>,
}

#[derive(Default)]
struct All {
    pages: HashMap<ViewId, PageState>,
    /// Questions about class names still open: message id -> what the page's lists say.
    asked: HashMap<i32, shields::PageRules>,
    /// Scripts whose name Chromium has not told us yet: message id -> the page, still wanted.
    registering: HashMap<i32, (ViewId, bool)>,
    next_id: i32,
    /// Which set of lists the registered scripts came from.
    generation: u64,
}

/// A navigation waits this long at most for its script to be registered. From one website to another
/// the answer only comes once the page may go on (Chromium keeps our message for the new process,
/// which has it before the page's own scripts), so all of this is lost time there.
const HOLD_MS: i64 = 100;

/// A held request's "go on". CEF's callbacks may be called from any thread.
struct Held(Callback);
// SAFETY: a CEF reference-counted callback, used once, on whichever thread releases it.
unsafe impl Send for Held {}

/// Views whose script is not confirmed yet, with their held requests. Shared with the network
/// thread.
static HOLDS: Mutex<Vec<Hold>> = Mutex::new(Vec::new());

struct Hold {
    view: ViewId,
    /// The DevTools message that registers the script.
    message: i32,
    requests: Vec<Held>,
}

/// From the network thread, for a page's own request: true if it must wait, and `callback` will
/// let it go on.
pub(crate) fn hold_request(view: ViewId, callback: &Callback) -> bool {
    let mut holds = HOLDS.lock().unwrap();
    let Some(hold) = holds.iter_mut().find(|h| h.view == view) else {
        return false;
    };
    hold.requests.push(Held(callback.clone()));
    true
}

fn release(matches: impl Fn(&Hold) -> bool) {
    let mut free = Vec::new();
    {
        let mut holds = HOLDS.lock().unwrap();
        let mut i = 0;
        while i < holds.len() {
            if matches(&holds[i]) {
                free.append(&mut holds.swap_remove(i).requests);
            } else {
                i += 1;
            }
        }
    }
    for held in free {
        held.0.cont();
    }
}

thread_local! {
    static ALL: RefCell<All> = RefCell::new(All::default());
}

fn shields() -> Option<Arc<shields::Shields>> {
    SHIELDS.get().cloned()
}

/// The next DevTools message id for a page: ours and the screenshots' come from one counter.
pub(crate) fn next_id() -> i32 {
    ALL.with(|a| {
        let mut a = a.borrow_mut();
        a.next_id = (a.next_id + 1) % 0x0fff_ffff;
        FIRST_ID + a.next_id
    })
}

/// `location.hostname` of a web address.
fn hostname(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = match host.find(']') {
        Some(end) => &host[..=end],
        None => host.split(':').next().unwrap_or(""),
    };
    (!host.is_empty()).then(|| host.to_lowercase())
}

/// JavaScript that adds a style sheet, at any moment of the document's life.
fn style_js(css: &str) -> String {
    format!(
        "(()=>{{const t={};const add=()=>{{const r=document.documentElement;if(!r)return false;const s=document.createElement('style');s.setAttribute('data-constellations','shields');s.textContent=t;r.appendChild(s);return true}};if(!add())new MutationObserver((m,o)=>{{if(add())o.disconnect()}}).observe(document,{{childList:true}})}})();",
        serde_json::to_string(css).unwrap_or_else(|_| "''".into())
    )
}

fn command(host: &BrowserHost, method: &str, params: Option<&mut DictionaryValue>) {
    host.execute_dev_tools_method(next_id(), Some(&CefString::from(method)), params);
}

/// Before a main-frame navigation: have this address's script run at the start of its document.
pub(crate) fn before_navigation(view: ViewId, browser: &Browser, url: &str) {
    let (Some(sh), Some(name), Some(host)) = (shields(), hostname(url), browser.host()) else {
        return;
    };
    // New lists were loaded: what was registered came from the old ones.
    let generation = sh.generation();
    if ALL.with(|a| std::mem::replace(&mut a.borrow_mut().generation, generation)) != generation {
        reset_all();
    }
    let known = ALL.with(|a| {
        a.borrow()
            .pages
            .get(&view)
            .is_some_and(|p| p.hosts.contains(&name))
    });
    if known {
        return;
    }
    let rules = sh.page_rules(url);
    if rules.script.is_empty() && rules.css.is_empty() {
        return;
    }
    let mut source = format!(
        "(()=>{{if(location.hostname!=={})return;\
         const k=Symbol.for('{}{generation}');if(document[k])return;\
         Object.defineProperty(document,k,{{value:1}});\n",
        serde_json::to_string(&name).unwrap_or_default(),
        *MARK
    );
    if !rules.css.is_empty() {
        source.push_str(&style_js(&rules.css));
    }
    source.push_str(&rules.script);
    source.push_str("\n})();");

    let enable = ALL.with(|a| {
        let mut a = a.borrow_mut();
        let page = a.pages.entry(view).or_default();
        page.fresh = Some((name.clone(), source.clone()));
        page.hosts.insert(name);
        !std::mem::replace(&mut page.enabled, true)
    });
    if enable {
        command(&host, "Page.enable", None);
    }
    if let Some(mut params) = dictionary_value_create() {
        params.set_string(
            Some(&CefString::from("source")),
            Some(&CefString::from(source.as_str())),
        );
        // A tab restored from last time or woken from sleep has no page process yet, and our
        // message only arrives when the new document is already there. Without this the rules
        // counted from the next page on, and this one showed its ads (Q-37). The mark on the
        // document keeps it to one run where both ways apply.
        params.set_bool(Some(&CefString::from("runImmediately")), 1);
        // The page's process may be replaced for this navigation, and only what Chromium has
        // confirmed moves to the new one: the request waits for that answer.
        listen(view, &host);
        let id = next_id();
        ALL.with(|a| a.borrow_mut().registering.insert(id, (view, true)));
        HOLDS.lock().unwrap().push(Hold {
            view,
            message: id,
            requests: Vec::new(),
        });
        CefEngine.after(HOLD_MS, move || release(|h| h.message == id));
        host.execute_dev_tools_method(
            id,
            Some(&CefString::from("Page.addScriptToEvaluateOnNewDocument")),
            Some(&mut params),
        );
    }
}

/// The mark on a document whose rules have run (with the lists' generation: older rules must not
/// keep newer ones out). New at every start, so no page can set it first.
static MARK: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    use std::hash::{BuildHasher, Hasher};
    let hasher = std::collections::hash_map::RandomState::new().build_hasher();
    format!("{:016x}", hasher.finish())
});

/// Listens for this page's DevTools answers.
fn listen(view: ViewId, host: &BrowserHost) {
    let listening = ALL.with(|a| {
        a.borrow()
            .pages
            .get(&view)
            .is_some_and(|p| p.observer.is_some())
    });
    if !listening {
        let mut observer = AnswerObserver::new(view);
        let registration = host.add_dev_tools_message_observer(Some(&mut observer));
        ALL.with(|a| a.borrow_mut().pages.entry(view).or_default().observer = registration);
    }
}

/// A new document is there. If its rules were registered only for this navigation, they are run on it
/// here as well; the mark on the document keeps that to one run.
pub(crate) fn at_start(view: ViewId, frame: &Frame) {
    let Some((_, source)) = ALL.with(|a| {
        let mut a = a.borrow_mut();
        let page = a.pages.get_mut(&view)?;
        let here = hostname(&CefString::from(&frame.url()).to_string());
        // `about:blank` and the like come before it.
        if page.fresh.as_ref().map(|(name, _)| name) == here.as_ref() {
            page.fresh.take()
        } else {
            None
        }
    }) else {
        return;
    };
    frame.execute_java_script(Some(&CefString::from(source.as_str())), None, 0);
}

/// The document is loaded: the general rules for the class names it has, now and a little later
/// (for what the page adds itself).
pub(crate) fn after_load(view: ViewId, url: &str) {
    ask_names(view, url);
    let url = url.to_string();
    CefEngine.after(2500, move || ask_names(view, &url));
}

fn ask_names(view: ViewId, url: &str) {
    let Some(sh) = shields() else { return };
    let rules = sh.page_rules(url);
    if !rules.generic {
        return;
    }
    with_browser(view, |b| {
        // The tab may have moved on in the meantime.
        if b.main_frame()
            .is_none_or(|f| CefString::from(&f.url()).to_string() != url)
        {
            return;
        }
        let Some(host) = b.host() else { return };
        listen(view, &host);
        let Some(mut params) = dictionary_value_create() else {
            return;
        };
        params.set_string(
            Some(&CefString::from("expression")),
            Some(&CefString::from(NAMES_JS)),
        );
        params.set_bool(Some(&CefString::from("returnByValue")), 1);
        let id = next_id();
        ALL.with(|a| {
            let mut a = a.borrow_mut();
            // Pages that never answered don't pile up.
            if a.asked.len() > 32 {
                a.asked.clear();
            }
            a.asked.insert(id, rules);
        });
        host.execute_dev_tools_method(
            id,
            Some(&CefString::from("Runtime.evaluate")),
            Some(&mut params),
        );
    });
}

fn strings(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .filter(|s| s.len() <= 200)
        .map(str::to_string)
        .collect()
}

wrap_dev_tools_message_observer! {
    struct AnswerObserver { view: ViewId }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            browser: Option<&mut Browser>,
            message_id: ::std::os::raw::c_int,
            success: ::std::os::raw::c_int,
            result: Option<&[u8]>,
        ) {
            // A script is registered: its navigation may go on.
            release(|h| h.message == message_id);
            if let Some((_, wanted)) = ALL.with(|a| a.borrow_mut().registering.remove(&message_id)) {
                let name = result
                    .filter(|_| success != 0)
                    .and_then(|r| serde_json::from_slice::<serde_json::Value>(r).ok())
                    .and_then(|a| a.get("identifier")?.as_str().map(str::to_string));
                match name {
                    Some(name) if wanted => ALL.with(|a| {
                        if let Some(page) = a.borrow_mut().pages.get_mut(&self.view) {
                            page.scripts.push(name);
                        }
                    }),
                    // The rules changed while it was on its way.
                    Some(name) => {
                        if let Some(host) = browser.and_then(|b| b.host()) {
                            remove(&host, &name);
                        }
                    }
                    None => {}
                }
                return;
            }
            // Every listener hears every answer of its page: only our own questions.
            let Some(rules) = ALL.with(|a| a.borrow_mut().asked.remove(&message_id)) else {
                return;
            };
            let Some(sh) = shields() else { return };
            if success == 0 {
                return;
            }
            let answer: Option<serde_json::Value> =
                result.and_then(|r| serde_json::from_slice(r).ok());
            let value = answer.as_ref().and_then(|a| a.pointer("/result/value"));
            let classes = strings(value.and_then(|v| v.get(0)));
            let ids = strings(value.and_then(|v| v.get(1)));
            let css = sh.generic_css(&rules, &classes, &ids);
            if css.is_empty() {
                return;
            }
            if let Some(frame) = browser.and_then(|b| b.main_frame()) {
                frame.execute_java_script(Some(&CefString::from(style_js(&css).as_str())), None, 0);
            }
        }
    }
}

fn remove(host: &BrowserHost, script: &str) {
    if let Some(mut params) = dictionary_value_create() {
        params.set_string(
            Some(&CefString::from("identifier")),
            Some(&CefString::from(script)),
        );
        command(
            host,
            "Page.removeScriptToEvaluateOnNewDocument",
            Some(&mut params),
        );
    }
}

/// Shields were switched for a site, or there are new lists: forget every registered script.
pub(crate) fn reset_all() {
    let views: Vec<(ViewId, Vec<String>)> = ALL.with(|a| {
        let mut a = a.borrow_mut();
        a.registering
            .values_mut()
            .for_each(|(_, wanted)| *wanted = false);
        a.pages
            .iter_mut()
            .filter_map(|(view, page)| {
                page.hosts.clear();
                page.fresh = None;
                let scripts = std::mem::take(&mut page.scripts);
                std::mem::replace(&mut page.enabled, false).then_some((*view, scripts))
            })
            .collect()
    });
    for (view, scripts) in views {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                for script in &scripts {
                    remove(&host, script);
                }
                command(&host, "Page.disable", None);
            }
        });
    }
}

/// The page view is gone (closed or put to sleep).
pub(crate) fn forget(view: ViewId) {
    release(|h| h.view == view);
    // Taken out first: releasing the listener must not happen under the borrow.
    let page = ALL.with(|a| {
        let mut a = a.borrow_mut();
        a.registering.retain(|_, (of, _)| *of != view);
        a.pages.remove(&view)
    });
    drop(page);
}

#[cfg(test)]
mod tests {
    use super::hostname;

    #[test]
    fn hostnames_are_those_of_the_page() {
        assert_eq!(
            hostname("https://www.YouTube.com/watch?v=1").as_deref(),
            Some("www.youtube.com")
        );
        assert_eq!(
            hostname("http://a@127.0.0.1:8765/x").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(hostname("http://[::1]:80/").as_deref(), Some("[::1]"));
        assert_eq!(hostname("constellations://settings"), None);
    }
}
