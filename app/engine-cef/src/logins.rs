//! Sign-in forms in pages: the script that notices them, and the one that fills them in.
//!
//! Pages have no bridge, so the script speaks through the console. Every document gets a key of
//! its own, and what comes with a key counts for the address that *we* saw that document load
//! from: a page can neither name its own site nor speak for another frame.

use crate::{STATE, emit};
use cef::*;
use engine_api::{Event, LoginEvent, LoginPage, ViewId};

const FIELDS: &str = include_str!("login_fields.js");
const WATCH: &str = include_str!("login_watch.js");
const FILL: &str = include_str!("login_fill.js");
/// Documents remembered in each tab; a page can have any number of frames.
const FRAMES: usize = 64;
const PAGES: usize = 8;

/// The documents of a tab that a script was put into.
#[derive(Debug, Default)]
pub(crate) struct Known {
    pages: Vec<LoginPage>,
    frames: Vec<LoginPage>,
    /// Where a login was sent from last.
    sent: String,
}

impl Known {
    fn add(&mut self, page: LoginPage) {
        let (list, most) = if page.main {
            (&mut self.pages, PAGES)
        } else {
            (&mut self.frames, FRAMES)
        };
        if list.len() >= most {
            list.remove(0);
        }
        list.push(page);
    }

    fn find(&self, key: &str) -> Option<&LoginPage> {
        self.pages
            .iter()
            .chain(&self.frames)
            .rev()
            .find(|p| p.key == key)
    }
}

/// Nobody can guess it: the standard library's hasher starts from the system's random numbers.
fn key() -> String {
    use std::hash::{BuildHasher, RandomState};
    let part = || RandomState::new().hash_one(0u8);
    format!("{:016x}{:016x}", part(), part())
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| String::from("\"\""))
}

fn watch_script(key: &str) -> String {
    format!(
        "(function(KEY){{try{{{FIELDS}\n{WATCH}}}catch(e){{}}}})({});",
        quoted(key)
    )
}

fn fill_script(username: &str, password: &str) -> String {
    format!(
        "(function(USER,WORD){{try{{{FIELDS}\n{FILL}}}catch(e){{}}}})({},{});",
        quoted(username),
        quoted(password)
    )
}

/// A document begins to load. Before anything can be typed: a slow page takes a sign-in long
/// before it has loaded.
pub(crate) fn at_start(view: ViewId, frame: &Frame) {
    let main = frame.is_main() != 0;
    let url = CefString::from(&frame.url()).to_string();
    let id = CefString::from(&frame.identifier()).to_string();
    let web = url.starts_with("https://") || url.starts_with("http://");
    let page = LoginPage {
        key: key(),
        frame: id,
        url,
        main,
    };
    let left = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let known = &mut s.pages.get_mut(&view)?.logins;
        // The document a login was sent from is gone.
        let left = main || known.sent == page.frame;
        if left {
            known.sent.clear();
        }
        if web {
            known.add(page.clone());
        }
        Some(left)
    });
    if left == Some(true) {
        emit(Event::Login {
            view,
            page: page.clone(),
            what: LoginEvent::Left,
        });
    }
    if web && left.is_some() {
        frame.execute_java_script(
            Some(&CefString::from(watch_script(&page.key).as_str())),
            None,
            0,
        );
    }
}

/// What a script said, without its prefix.
pub(crate) fn heard(view: ViewId, text: &str) {
    if text.len() > 8192 {
        return;
    }
    let Ok(j) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let word = |name: &str| j[name].as_str().unwrap_or_default().to_string();
    let flag = |name: &str| j[name].as_bool().unwrap_or_default();
    let what = match j["w"].as_str() {
        Some("sent") => LoginEvent::Sent {
            username: word("u"),
            password: word("p"),
            new: flag("n"),
        },
        Some("name") => LoginEvent::Name {
            username: word("u"),
        },
        Some("gone") => LoginEvent::Gone,
        Some("form") => LoginEvent::Form {
            password: flag("p"),
            new: flag("n"),
        },
        Some("field") => LoginEvent::Field {
            password: flag("p"),
            username: word("u"),
        },
        _ => return,
    };
    let page = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let known = &mut s.pages.get_mut(&view)?.logins;
        let page = known.find(&word("k"))?.clone();
        if matches!(what, LoginEvent::Sent { .. }) {
            known.sent.clone_from(&page.frame);
        }
        Some(page)
    });
    if let Some(page) = page {
        emit(Event::Login { view, page, what });
    }
}

/// `https://example.com:8080` of an address.
fn origin(url: &str) -> Option<&str> {
    let host = url.find("://")? + 3;
    let end = url[host..].find(['/', '?', '#']);
    Some(&url[..end.map_or(url.len(), |e| host + e)])
}

/// Fills the form in the document it was asked for, if that is still what its frame shows.
pub(crate) fn fill(browser: &Browser, page: &LoginPage, username: &str, password: &str) {
    let Some(frame) = browser.frame_by_identifier(Some(&CefString::from(page.frame.as_str())))
    else {
        return;
    };
    let now = CefString::from(&frame.url()).to_string();
    if origin(&now).is_some() && origin(&now) == origin(&page.url) {
        let script = fill_script(username, password);
        frame.execute_java_script(Some(&CefString::from(script.as_str())), None, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_known_by_its_key_only() {
        let page = |key: &str, main| LoginPage {
            key: key.into(),
            frame: key.into(),
            url: format!("https://{key}.example"),
            main,
        };
        let mut known = Known::default();
        known.add(page("main", true));
        for n in 0..200 {
            known.add(page(&format!("ad{n}"), false));
        }
        // Any number of frames never pushes the page itself out.
        assert_eq!(known.find("main").unwrap().url, "https://main.example");
        assert!(known.find("ad0").is_none() && known.find("ad199").is_some());
        assert!(known.find("").is_none());
        assert_ne!(key(), key());
        assert_eq!(key().len(), 32);
    }

    #[test]
    fn origins() {
        assert_eq!(
            origin("https://a.example:8443/x?y"),
            Some("https://a.example:8443")
        );
        assert_eq!(origin("https://a.example"), Some("https://a.example"));
        assert_ne!(origin("http://a.example/"), origin("https://a.example/"));
        assert_eq!(origin("about:blank"), None);
    }

    #[test]
    fn a_login_can_not_leave_its_quotes() {
        let s = fill_script("a\"});alert(1);//", "</script>\u{2028}\\");
        assert!(s.contains(r#""a\"});alert(1);//""#));
        assert!(s.ends_with(");"));
    }
}
