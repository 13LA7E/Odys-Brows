//! Addresses without the parts that only exist to follow a person from one site to another
//! (Q-01). Only names known to be used for that are removed; everything else, its order and its
//! encoding stay exactly as they were.

/// Click and mail identifiers of ad and newsletter systems, by their exact name.
const TRACKERS: &[&str] = &[
    "fbclid",
    "gclid",
    "gclsrc",
    "gbraid",
    "wbraid",
    "dclid",
    "msclkid",
    "yclid",
    "ysclid",
    "twclid",
    "ttclid",
    "igshid",
    "igsh",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "_hsenc",
    "_hsmi",
    "__hssc",
    "__hstc",
    "__hsfp",
    "hsctatracking",
    "oly_anon_id",
    "oly_enc_id",
    "vero_id",
    "_openstat",
    "ml_subscriber",
    "ml_subscriber_hash",
    "rb_clickid",
    "wickedid",
    "srsltid",
    "epik",
    "irclickid",
];

fn is_tracker(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("utm_") || TRACKERS.contains(&name.as_str())
}

/// The address without tracking parts, or `None` when there is nothing to remove. `more` names
/// parts beyond our own list.
pub fn clean(url: &str, more: &dyn Fn(&str) -> bool) -> Option<String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let (rest, fragment) = match url.split_once('#') {
        Some((r, f)) => (r, Some(f)),
        None => (url, None),
    };
    let (base, query) = rest.split_once('?')?;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| {
            let name = part.split('=').next().unwrap_or("");
            !is_tracker(name) && !more(name)
        })
        .collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    let mut out = base.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

/// For a page load: a site's own links keep everything (it may need its own newsletter ids, for
/// example to unsubscribe); only what another site or program added goes.
pub fn clean_for_load(url: &str, from: &str, more: &dyn Fn(&str) -> bool) -> Option<String> {
    let host = |u: &str| {
        let rest = u.split_once("://")?.1;
        let authority = rest.split(['/', '?', '#']).next()?;
        Some(authority.rsplit('@').next()?.to_ascii_lowercase())
    };
    if host(url).is_some() && host(url) == host(from) {
        return None;
    }
    clean(url, more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trackers_go_and_everything_else_stays_as_it_was() {
        assert_eq!(
            clean(
                "https://a.test/p?id=7&utm_source=x&q=a%20b+c&fbclid=abc#part",
                &|_| false
            )
            .as_deref(),
            Some("https://a.test/p?id=7&q=a%20b+c#part")
        );
        assert_eq!(
            clean("https://a.test/?gclid=1", &|_| false).as_deref(),
            Some("https://a.test/")
        );
        assert_eq!(
            clean("https://a.test/?UTM_Medium=1&b", &|_| false).as_deref(),
            Some("https://a.test/?b")
        );
    }

    #[test]
    fn nothing_to_remove_means_no_change() {
        for u in [
            "https://a.test/",
            "https://a.test/?",
            "https://a.test/?id=1&&x=",
            "https://a.test/#?gclid=1",
            "https://a.test/?next=https://b.test/?utmost=1",
            "https://a.test/?my_gclid=1",
            "file:///tmp/a?gclid=1",
            "constellations://settings?gclid=1",
            "data:text/html,?gclid=1",
            "",
        ] {
            assert_eq!(clean(u, &|_| false), None, "{u}");
        }
    }

    #[test]
    fn a_sites_own_links_are_left_alone() {
        let u = "https://news.test/unsubscribe?mc_eid=5";
        assert_eq!(
            clean_for_load(u, "https://NEWS.test/mail", &|_| false),
            None
        );
        assert!(clean_for_load(u, "https://mail.test/", &|_| false).is_some());
        assert!(clean_for_load(u, "", &|_| false).is_some());
        assert!(clean_for_load(u, "https://news.test@evil.test/", &|_| false).is_some());
    }
}
