//! Links that go through a tracker first (Q-15): `tracker.example/r?url=https://shop.example`.
//! Brave's list says which addresses do that and where the real one is; we go there directly.
//! Its second list says which parts of an address only follow you, for all sites or for one.
//! Rules that need regular expressions (a dozen, mostly AMP pages) are left out.

use base64::Engine as _;
use serde::Deserialize;

#[derive(Deserialize)]
struct Detour {
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    action: String,
    param: String,
    #[serde(default)]
    prepend_scheme: Option<String>,
}

#[derive(Deserialize)]
struct Followers {
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    params: Vec<String>,
}

#[derive(Default)]
pub struct LinkRules {
    detours: Vec<Detour>,
    followers: Vec<Followers>,
}

/// `*` stands for anything, everything else for itself.
fn glob(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty(); // no star at all
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// Chrome's match patterns: `*://*.example.com/path*`.
fn matches(pattern: &str, scheme: &str, host: &str, path: &str) -> bool {
    let Some((s, rest)) = pattern.split_once("://") else {
        return false;
    };
    let (h, p) = rest.find('/').map_or((rest, "/"), |at| rest.split_at(at));
    let host_ok = match h.strip_prefix("*.") {
        Some(base) => host == base || host.strip_suffix(base).is_some_and(|x| x.ends_with('.')),
        None => h == "*" || h == host,
    };
    (s == "*" || s == scheme) && host_ok && glob(p, path)
}

/// Scheme, host (no port, no name) and path with query.
fn parts(url: &str) -> Option<(&str, String, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.split('#').next()?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let host = authority.rsplit('@').next()?.split(':').next()?;
    Some((
        scheme,
        host.to_ascii_lowercase(),
        if path.is_empty() { "/" } else { path },
    ))
}

fn percent_decode(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

impl LinkRules {
    /// From the two downloaded files; what can't be read is left out.
    pub fn read(debounce: &str, clean_urls: &str) -> Self {
        let mut detours: Vec<Detour> = serde_json::from_str(debounce).unwrap_or_default();
        detours.retain(|d| d.action == "redirect" || d.action == "base64,redirect");
        Self {
            detours,
            followers: serde_json::from_str(clean_urls).unwrap_or_default(),
        }
    }

    /// Where a link that goes through a tracker really leads.
    pub fn direct(&self, url: &str) -> Option<String> {
        let (scheme, host, path) = parts(url)?;
        let hit = |list: &[String]| list.iter().any(|p| matches(p, scheme, &host, path));
        let query = path.split_once('?')?.1;
        self.detours
            .iter()
            .filter(|d| hit(&d.include) && !hit(&d.exclude))
            .find_map(|d| {
                let value = query.split('&').find_map(|part| {
                    let (name, value) = part.split_once('=')?;
                    (name == d.param).then_some(value)
                })?;
                let mut target = percent_decode(value)?;
                if d.action.starts_with("base64") {
                    let bytes = [
                        base64::engine::general_purpose::STANDARD_NO_PAD,
                        base64::engine::general_purpose::URL_SAFE_NO_PAD,
                    ]
                    .iter()
                    .find_map(|e| e.decode(target.trim_end_matches('=')).ok())?;
                    target = String::from_utf8(bytes).ok()?;
                }
                if let Some(scheme) = &d.prepend_scheme
                    && !target.contains("://")
                {
                    target = format!("{scheme}://{target}");
                }
                // Only to another website, and only to one that could be typed as it is.
                let (_, to, _) = parts(&target)?;
                let plain = !target.chars().any(|c| c.is_control() || c.is_whitespace());
                let elsewhere = crate::site_of(&to) != crate::site_of(&host);
                (plain && to.contains('.') && elsewhere).then_some(target)
            })
    }

    /// Whether this part of this address only follows you.
    pub fn follows(&self, url: &str, name: &str) -> bool {
        let Some((scheme, host, path)) = parts(url) else {
            return false;
        };
        let hit = |list: &[String]| list.iter().any(|p| matches(p, scheme, &host, path));
        self.followers
            .iter()
            .any(|f| f.params.iter().any(|p| p == name) && hit(&f.include) && !hit(&f.exclude))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> LinkRules {
        LinkRules::read(
            r#"[{"include":["*://*.track.example/r?*"],"exclude":["*://ok.track.example/*"],"action":"redirect","param":"url"},
                {"include":["*://b.example/*"],"exclude":[],"action":"base64,redirect","param":"u"},
                {"include":["*://s.example/*"],"exclude":[],"action":"redirect","param":"to","prepend_scheme":"https"},
                {"include":["*://x.example/*"],"exclude":[],"action":"regex-path","param":"^/(.*)$"}]"#,
            r#"[{"include":["*://*/*"],"exclude":["*://keep.example/*"],"params":["pk_kwd"]},
                {"include":["*://*.social.example/*"],"exclude":[],"params":["ref"]}]"#,
        )
    }

    #[test]
    fn goes_straight_to_where_the_link_leads() {
        let r = rules();
        let to = |u: &str| r.direct(u);
        assert_eq!(
            to("https://a.track.example/r?x=1&url=https%3A%2F%2Fshop.example%2Fp%3Fq%3D1")
                .as_deref(),
            Some("https://shop.example/p?q=1")
        );
        assert_eq!(
            to("https://b.example/?u=aHR0cHM6Ly9zaG9wLmV4YW1wbGUv").as_deref(),
            Some("https://shop.example/")
        );
        assert_eq!(
            to("https://s.example/?to=shop.example/x").as_deref(),
            Some("https://shop.example/x")
        );
        // Not on the list, excepted, a rule we don't do, no target.
        assert_eq!(to("https://other.example/r?url=https://shop.example"), None);
        assert_eq!(
            to("https://ok.track.example/r?url=https://shop.example"),
            None
        );
        assert_eq!(to("https://x.example/shop.example?url=https://a.b"), None);
        assert_eq!(to("https://a.track.example/r?y=1"), None);
        // Never to a program, to this computer, or round in circles.
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "http://localhost/",
            "https://track.example/r?url=1",
            "https://a.example/%0Ab",
        ] {
            assert_eq!(
                to(&format!("https://a.track.example/r?url={bad}")),
                None,
                "{bad}"
            );
        }
    }

    #[test]
    fn names_that_follow_you() {
        let r = rules();
        assert!(r.follows("https://any.example/?pk_kwd=1", "pk_kwd"));
        assert!(!r.follows("https://keep.example/?pk_kwd=1", "pk_kwd"));
        assert!(r.follows("https://www.social.example/x", "ref"));
        assert!(!r.follows("https://any.example/", "ref"));
    }

    #[test]
    fn patterns() {
        assert!(glob("/a*b*", "/a1b2") && glob("/a", "/a") && !glob("/a", "/ab"));
        assert!(glob("/*", "/") && !glob("/r?*", "/r") && glob("/*/s/*", "/x/s/y"));
        assert!(!matches("*://*.a.example/*", "https", "nota.example", "/"));
    }
}
