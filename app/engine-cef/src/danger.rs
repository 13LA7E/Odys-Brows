//! The warning shown instead of a known malware or phishing page (N-08).
//!
//! The page is answered by us at its own address, so nothing of the dangerous site is ever loaded.
//! "Continue anyway" is a link to a reserved address that only the warning's own token opens.

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cef::*;
use engine_api::ViewId;
use shields::Danger;

use crate::{CefEngine, SHIELDS};

/// Settings > Shields: warn before dangerous sites.
pub(crate) static WARN: AtomicBool = AtomicBool::new(true);
/// Never resolves (RFC 2606), so it can't be a real site.
const PROCEED: &str = "https://proceed.constellations.invalid/";

/// Hosts the person chose to visit anyway, until the browser closes.
static ALLOWED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// The warning each view is showing: (view, token, address).
static SHOWN: Mutex<Vec<(ViewId, String, String)>> = Mutex::new(Vec::new());

/// What is wrong with this address, unless the person has chosen to go there anyway.
pub(crate) fn check(url: &str) -> Option<Danger> {
    if !WARN.load(Ordering::Relaxed) {
        return None;
    }
    let danger = SHIELDS.get()?.danger(url)?;
    let host = shields::extract_host(url);
    let allowed = ALLOWED
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|a| a.contains(&host));
    (!allowed).then_some(danger)
}

/// A main-frame navigation: true if it was the warning's "continue" link, which is dealt with here
/// (and never loaded).
pub(crate) fn proceed(view: ViewId, frame: &Frame, url: &str, user_gesture: bool) -> bool {
    let Some(token) = url.strip_prefix(PROCEED) else {
        return false;
    };
    let target = {
        let shown = SHOWN.lock().unwrap();
        shown
            .iter()
            .find(|(v, t, _)| *v == view && t == token && user_gesture)
            .map(|(_, _, target)| target.clone())
    };
    if let Some(target) = target {
        ALLOWED
            .lock()
            .unwrap()
            .get_or_insert_with(HashSet::new)
            .insert(shields::extract_host(&target));
        // Just after: a load started inside the handler is cancelled along with the link.
        let frame = frame.clone();
        CefEngine.after(0, move || {
            frame.load_url(Some(&CefString::from(target.as_str())));
        });
    }
    true
}

pub(crate) fn forget(view: ViewId) {
    SHOWN.lock().unwrap().retain(|(v, _, _)| *v != view);
}

/// A word a page can't guess, for the link of one warning.
fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    // `RandomState` is seeded by the system.
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    format!("{:016x}", hasher.finish())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn warning_html(host: &str, danger: Danger, token: &str) -> String {
    let what = match danger {
        Danger::Malware => "has been reported for spreading harmful software (URLhaus).",
        Danger::Phishing => {
            "has been reported as a fake site that steals passwords or payment details (phishing-filter)."
        }
    };
    include_str!("danger.html")
        .replace("{host}", &escape(host))
        .replace("{what}", what)
        .replace("{proceed}", &format!("{PROCEED}{token}"))
}

/// Answers the request for `url` in `view` with the warning.
pub(crate) fn warning(view: ViewId, url: &str, danger: Danger) -> ResourceHandler {
    let token = token();
    let html = warning_html(&shields::extract_host(url), danger, &token);
    let mut shown = SHOWN.lock().unwrap();
    shown.retain(|(v, _, _)| *v != view);
    shown.push((view, token, url.to_string()));
    Warning::new(Arc::new(html.into_bytes()), Cell::new(0))
}

wrap_resource_handler! {
    struct Warning { body: Arc<Vec<u8>>, sent: Cell<usize> }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            if let Some(handle) = handle_request {
                *handle = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if let Some(r) = response {
                r.set_status(200);
                r.set_mime_type(Some(&CefString::from("text/html")));
                r.set_header_by_name(
                    Some(&CefString::from("Cache-Control")),
                    Some(&CefString::from("no-store")),
                    1,
                );
            }
            if let Some(length) = response_length {
                *length = self.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: ::std::os::raw::c_int,
            bytes_read: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> ::std::os::raw::c_int {
            let sent = self.sent.get();
            let n = (self.body.len() - sent).min(bytes_to_read.max(0) as usize);
            if n > 0 && !data_out.is_null() {
                // SAFETY: CEF gives a buffer of `bytes_to_read` bytes, and `n` is no larger.
                unsafe { std::ptr::copy_nonoverlapping(self.body[sent..].as_ptr(), data_out, n) };
                self.sent.set(sent + n);
            }
            if let Some(read) = bytes_read {
                *read = n as ::std::os::raw::c_int;
            }
            i32::from(n > 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_escapes_the_host_and_keeps_its_token() {
        let html = warning_html("a\"<b>.test", Danger::Phishing, "abc");
        assert!(html.contains("a&quot;&lt;b&gt;.test"), "{html}");
        assert!(html.contains("https://proceed.constellations.invalid/abc"));
        assert_ne!(token(), token());
    }
}
