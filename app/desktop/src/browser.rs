//! What other programs may ask the browser, without how they ask: `door` has that. Kept apart from
//! the shell so that it can be tested on its own.

use url::Url;

/// What the user has switched on in Settings. Everything is off as installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    pub tabs: bool,
    pub history: bool,
    pub downloads: bool,
}

/// An open tab, with its whole address.
#[derive(Clone, Debug)]
pub struct OpenTab {
    pub id: u64,
    pub title: String,
    pub url: String,
}

/// A visited page, with its whole address.
#[derive(Clone, Debug)]
pub struct Visited {
    pub title: String,
    pub url: String,
    /// Seconds since 1970.
    pub when: i64,
    /// Where to go on from, for `Browser::history`.
    pub place: (i64, i64),
}

#[derive(Clone, Debug)]
pub struct Downloaded {
    pub name: String,
    pub path: String,
    pub url: String,
    /// -1 if not known.
    pub size: i64,
    /// Seconds since 1970.
    pub when: u64,
    /// As in the interface: running, paused, done, failed, cancelled, harmful.
    pub state: &'static str,
}

/// The browser, asked from another thread. `None`: it can not answer now, because it is closing or
/// does not react.
pub trait Browser: Send + Sync + 'static {
    fn version(&self) -> String;
    /// Asked before every single answer, so a switch takes effect at once.
    fn allowed(&self) -> Allowed;
    /// Opens an address in a new tab and brings the window to the front.
    fn open(&self, url: String) -> Option<()>;
    fn tabs(&self) -> Option<Vec<OpenTab>>;
    /// Shows a tab. False if it has been closed.
    fn show(&self, tab: u64) -> Option<bool>;
    /// Some visits, the last first, from `after` on. None left: an empty list.
    fn history(&self, after: Option<(i64, i64)>) -> Option<Vec<Visited>>;
    /// The newest first.
    fn downloads(&self) -> Option<Vec<Downloaded>>;
}

/// An address that another program may open, in the form in which it is opened.
pub(crate) fn may_open(address: &str) -> Option<String> {
    let lower = address.get(..8).unwrap_or(address).to_ascii_lowercase();
    if address.len() > 8192
        || !(lower.starts_with("http://") || lower.starts_with("https://"))
        // Parsers drop or replace these without a word, so an address could look like another.
        || address.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let url = web(address)?;
    (url.username().is_empty() && url.password().is_none()).then(|| url.into())
}

fn web(address: &str) -> Option<Url> {
    Url::parse(address)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
}

/// A page as others may see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub title: String,
    pub address: String,
    pub shortened: bool,
}

/// `None` for everything that is not a website.
pub(crate) fn shown(title: &str, address: &str) -> Option<Shown> {
    let whole = web(address)?;
    let mut url = whole.clone();
    url.set_query(None);
    url.set_fragment(None);
    // These only fail for addresses without a host.
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    let shortened = url != whole;
    let short = String::from(url);
    let title = if tells_address(title, &whole) {
        bare(&short).trim_end_matches('/').to_owned()
    } else {
        title.to_owned()
    };
    Some(Shown {
        title,
        address: short,
        shortened,
    })
}

fn bare(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |parts| parts.1);
    rest.strip_prefix("www.").unwrap_or(rest)
}

/// A page without a title gets its address as one, with everything that was to be left out.
fn tells_address(title: &str, url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let title = title.trim();
    let is_address = bare(title)
        .to_lowercase()
        .strip_prefix(host)
        .is_some_and(|rest| rest.starts_with(['/', '?', '#', ':']));
    // A single letter would be in every title.
    let has = |part: Option<&str>| part.is_some_and(|part| part.len() > 3 && title.contains(part));
    is_address
        || title.contains("://")
        || has(url.query())
        || has(url.fragment())
        || has(url.password())
}

impl Shown {
    /// Only looks at what is shown: otherwise one could find out letter by letter what was left out.
    pub fn contains(&self, lower_case: &str) -> bool {
        self.title.to_lowercase().contains(lower_case)
            || self.address.to_lowercase().contains(lower_case)
    }
}

/// The site of an address, like example.org; empty if it has none.
pub(crate) fn site(address: &str) -> String {
    let url = web(address);
    url.and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_web_addresses_are_opened() {
        for (address, opened) in [
            ("https://example.org", "https://example.org/"),
            (
                "HTTPS://Example.org:8443/a?b=c#d",
                "https://example.org:8443/a?b=c#d",
            ),
            ("http://[::1]/", "http://[::1]/"),
            // Letters that look like others show what they are.
            ("https://ex\u{430}mple.org/", "https://xn--exmple-4nf.org/"),
        ] {
            assert_eq!(may_open(address).as_deref(), Some(opened), "{address}");
        }
        let long = format!("https://example.org/{}", "a".repeat(8192));
        for address in [
            "",
            "example.org",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "constellations://settings",
            "chrome://settings",
            "chrome-extension://abc/page.html",
            "view-source:https://example.org",
            "ftp://example.org",
            "http:example.org",
            "http:/example.org",
            "https://",
            " https://example.org",
            "https://example.org/a b",
            "https://exam\nple.org",
            "https://example.org/\0",
            "https://user@example.org",
            "https://user:secret@example.org",
            "https://good.example\\@bad.example/",
            "https://example.org:99999/",
            "--private",
            &long,
        ] {
            assert_eq!(may_open(address), None, "{address:?}");
        }
    }

    #[test]
    fn what_carries_secrets_is_left_out() {
        let page = shown(
            "Reset",
            "https://me:pass@example.org/reset?token=abcdef#part",
        )
        .unwrap();
        assert_eq!(page.address, "https://example.org/reset");
        assert!(page.shortened && page.title == "Reset");
        // Searching does not find out what was left out.
        for (text, found) in [
            ("reset", true),
            ("EXAMPLE.org/re", true),
            ("token", false),
            ("abc", false),
            ("me:", false),
            ("part", false),
        ] {
            assert_eq!(page.contains(&text.to_lowercase()), found, "{text}");
        }
        assert!(!shown("a", "https://example.org/a").unwrap().shortened);
        for title in [
            "example.org/reset?token=abcdef",
            "https://www.example.org/reset?token=abcdef",
            "Example.org/reset?token=abcdef",
            "Go on: token=abcdef",
        ] {
            let page = shown(title, "https://www.example.org/reset?token=abcdef").unwrap();
            assert_eq!(page.title, "example.org/reset", "{title}");
        }
        let plain = shown("example.org is great", "https://example.org/?q=1").unwrap();
        assert_eq!(plain.title, "example.org is great");
        for address in [
            "",
            "constellations://history",
            "file:///home/a/x",
            "about:blank",
        ] {
            assert_eq!(shown("x", address), None);
        }
        assert_eq!(site("https://a.example.org/x"), "a.example.org");
        assert_eq!(site("blob:https://example.org/1"), "");
    }
}
