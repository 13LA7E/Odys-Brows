//! Open tabs (M-03b): what each device has open, and tabs sent from one to the other. The phone asks; both sides say
//! in every message what is new. A sent tab stays with its sender until the other side has said that it arrived, and
//! with its receiver until someone has looked at it, so that none is lost when either is closed half way.
//!
//! What arrives is data from elsewhere: only web addresses, bounded texts and numbers.

use crate::{B64, clean_text, now, random, write_private};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MOST_TABS: usize = 500;
/// Sent and not yet arrived, or arrived and not yet looked at.
const MOST_SENT: usize = 100;
const MOST_OTHERS: usize = 10;
/// Ids of tabs that arrived, so that one sent twice is shown once.
const REMEMBERED: usize = 300;
const LONGEST: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub title: String,
    pub url: String,
}

impl Page {
    /// None for anything but an address on the web. One with a name and password in it is not passed on.
    pub fn new(title: &str, url: &str) -> Option<Self> {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))?;
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let ok = !host.is_empty()
            && !host.contains(['@', '\\'])
            && url.len() <= LONGEST
            && !url.chars().any(|c| c.is_control() || c.is_whitespace());
        ok.then(|| Self {
            title: clean_text(title, 200),
            url: url.into(),
        })
    }
    fn read(v: &Value) -> Option<Self> {
        Self::new(v["title"].as_str().unwrap_or(""), v["url"].as_str()?)
    }
}

/// A tab on its way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub id: String,
    pub at: i64,
    #[serde(flatten)]
    pub page: Page,
}

/// A computer the phone knows as well; its tabs come along with the phone's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Other {
    pub name: String,
    pub at: i64,
    pub tabs: Vec<Page>,
}

/// What is kept about one device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Held {
    /// When its tabs were last heard of.
    pub at: i64,
    pub tabs: Vec<Page>,
    pub others: Vec<Other>,
    /// On the way to it.
    pub out: Vec<Sent>,
    /// From it, not looked at yet.
    pub inbox: Vec<Sent>,
    arrived: Vec<String>,
}

/// By the device's id. On disk for this user only.
#[derive(Default)]
pub struct Tabs {
    pub held: BTreeMap<String, Held>,
    own: Vec<Page>,
    stamp: String,
    file: PathBuf,
}

fn stamp(own: &[Page]) -> String {
    let text = serde_json::to_vec(own).unwrap_or_default();
    B64.encode(&ring::digest::digest(&ring::digest::SHA256, &text).as_ref()[..12])
}
fn pages(v: &Value) -> Option<Vec<Page>> {
    let all = v.as_array()?.iter().take(MOST_TABS);
    Some(all.filter_map(Page::read).collect())
}
fn id(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| s.into())
}
/// A time from another clock: never in the future.
fn past(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0).clamp(0, now())
}

impl Tabs {
    pub fn load(file: &Path) -> Self {
        // It can be told again by the devices, so a damaged file is only put aside.
        let held = match std::fs::read(file).map(|b| serde_json::from_slice(&b)) {
            Ok(Ok(held)) => held,
            Ok(Err(e)) => {
                eprintln!("The tabs of your devices could not be read, the file is kept: {e}");
                let _ = std::fs::rename(file, file.with_extension("unreadable.json"));
                BTreeMap::new()
            }
            Err(_) => BTreeMap::new(),
        };
        Self {
            held,
            own: Vec::new(),
            stamp: stamp(&[]),
            file: file.into(),
        }
    }

    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_vec(&self.held).map_err(|e| e.to_string())?;
        let part = self.file.with_extension("part");
        write_private(&part, &text)
            .and_then(|_| std::fs::rename(&part, &self.file))
            .map_err(|e| format!("The tabs of your devices could not be saved: {e}"))
    }

    /// What is open here. The caller leaves out what is private.
    pub fn set_own(&mut self, own: Vec<Page>) {
        self.own = own;
        self.own.truncate(MOST_TABS);
        self.stamp = stamp(&self.own);
    }

    /// Puts a tab on its way. It leaves when the device asks the next time.
    pub fn send(&mut self, device: &str, page: Page) -> Result<(), String> {
        let id = B64.encode(random::<12>()?);
        let h = self.held.entry(device.into()).or_default();
        if h.out.len() >= MOST_SENT {
            return Err("Too many tabs are waiting for that device already.".into());
        }
        h.out.push(Sent {
            id,
            at: now(),
            page,
        });
        self.save()
    }

    /// Someone has looked at it (or sent it away).
    pub fn looked_at(&mut self, id: &str) -> Option<Page> {
        let mut found = None;
        for h in self.held.values_mut() {
            if let Some(i) = h.inbox.iter().position(|s| s.id == id) {
                found = Some(h.inbox.remove(i).page);
            }
        }
        if found.is_some()
            && let Err(e) = self.save()
        {
            eprintln!("{e}");
        }
        found
    }

    /// A device was removed: nothing of it stays here.
    pub fn keep_only(&mut self, devices: &[String]) {
        let before = self.held.len();
        self.held.retain(|id, _| devices.contains(id));
        if self.held.len() != before
            && let Err(e) = self.save()
        {
            eprintln!("{e}");
        }
    }

    /// Switched off: other devices' tabs go, and what was on its way.
    pub fn clear(&mut self) {
        self.set_own(Vec::new());
        self.keep_only(&[]);
    }

    /// One question of the phone and the answer to it. True: something is new here.
    pub fn exchange(&mut self, device: &str, m: &Value) -> (Value, bool) {
        let h = self.held.entry(device.into()).or_default();
        let before = h.clone();
        if let Some(tabs) = pages(&m["tabs"]) {
            h.tabs = tabs;
            h.at = now();
        }
        if let Some(others) = m["others"].as_array() {
            h.others = others
                .iter()
                .take(MOST_OTHERS)
                .filter_map(|o| {
                    Some(Other {
                        name: clean_text(o["name"].as_str()?, 40),
                        at: past(&o["at"]),
                        tabs: pages(&o["tabs"])?,
                    })
                })
                .collect();
        }
        for got in m["got"].as_array().into_iter().flatten().filter_map(id) {
            h.out.retain(|s| s.id != got);
        }
        let mut got = Vec::new();
        for s in m["send"].as_array().into_iter().flatten().take(MOST_SENT) {
            let Some(id) = id(&s["id"]) else { continue };
            let known = h.arrived.contains(&id);
            if !known && h.inbox.len() >= MOST_SENT {
                break; // it stays with the sender until there is room
            }
            if !known {
                // One that is no web address is answered too, or it would come again and again.
                if let Some(page) = Page::read(s) {
                    let at = past(&s["at"]);
                    h.inbox.push(Sent {
                        id: id.clone(),
                        at,
                        page,
                    });
                }
                h.arrived.push(id.clone());
            }
            got.push(id);
        }
        let more = h.arrived.len().saturating_sub(REMEMBERED);
        h.arrived.drain(..more);

        let new = *h != before;
        let send = h.out.clone();
        // Only what is safely written down is said to have arrived.
        if new && let Err(e) = self.save() {
            eprintln!("{e}");
            self.held.insert(device.into(), before);
            return (json!({ "no": "error" }), false);
        }
        let mut a = json!({ "ok": true, "v": self.stamp, "got": got, "send": send });
        if m["have"].as_str() != Some(&self.stamp) {
            a["tabs"] = json!(self.own);
        }
        (a, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("cnst-tabs-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&f);
        f
    }
    fn page(url: &str) -> Page {
        Page::new("T", url).unwrap()
    }

    #[test]
    fn only_addresses_on_the_web() {
        for u in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "constellations://settings",
            "https://",
            "https:///x",
            "https://me:secret@a.example/",
            "https://a.example\\@b.example/",
            "https://a.example/\nx",
            "https://a.example/ x",
            "HTTPS://a.example/",
            "",
        ] {
            assert!(Page::new("x", u).is_none(), "{u}");
        }
        assert!(Page::new("x", &format!("https://a.example/{}", "x".repeat(LONGEST))).is_none());
        let p = Page::new("a\nb\u{202e}c", "https://a.example/@me?q=x@y").unwrap();
        assert_eq!(p.title, "a bc");
    }

    #[test]
    fn tabs_are_told_once_until_they_change() {
        let mut t = Tabs::load(&place("told"));
        t.set_own(vec![page("https://a.example/")]);
        let (a, _) = t.exchange("p", &json!({ "do": "tabs" }));
        assert_eq!(a["tabs"][0]["url"], "https://a.example/");
        let have = a["v"].clone();
        assert!(
            t.exchange("p", &json!({ "have": have }))
                .0
                .get("tabs")
                .is_none()
        );
        t.set_own(vec![]);
        assert_eq!(
            t.exchange("p", &json!({ "have": have })).0["tabs"],
            json!([])
        );
        let _ = std::fs::remove_file(&t.file);
    }

    #[test]
    fn a_sent_tab_stays_until_it_has_arrived() {
        let f = place("out");
        let mut t = Tabs::load(&f);
        t.send("p", page("https://a.example/")).unwrap();
        let mut t = Tabs::load(&f); // closed in between
        let first = t.exchange("p", &json!({})).0["send"].clone();
        assert_eq!(first[0]["url"], "https://a.example/");
        // The answer was lost: it is there again, with the same id. Another device never sees it.
        assert_eq!(t.exchange("p", &json!({})).0["send"], first);
        assert_eq!(
            t.exchange("q", &json!({ "got": [first[0]["id"]] })).0["send"],
            json!([])
        );
        assert_eq!(
            t.exchange("p", &json!({ "got": [first[0]["id"]] })).0["send"],
            json!([])
        );
        assert!(Tabs::load(&f).held["p"].out.is_empty());
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn one_that_arrives_twice_is_shown_once() {
        let f = place("twice");
        let mut t = Tabs::load(&f);
        let m = json!({ "send": [{ "id": "x1", "at": 5, "title": "T", "url": "https://a.example/" }, { "id": "x2", "url": "file:///x" }, { "id": "../x", "url": "https://b.example/" }] });
        let (a, new) = t.exchange("p", &m);
        assert!(new && a["got"] == json!(["x1", "x2"]));
        assert_eq!(t.held["p"].inbox.len(), 1);
        assert!(t.looked_at("x1").is_some() && t.looked_at("x1").is_none());
        let mut t = Tabs::load(&f);
        let (a, new) = t.exchange("p", &m);
        assert!(!new && a["got"] == json!(["x1", "x2"]) && t.held["p"].inbox.is_empty());
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn nonsense_is_bounded() {
        let mut t = Tabs::load(&place("bounds"));
        let many: Vec<Value> = (0..2000)
            .map(|i| json!({ "title": "x".repeat(5000), "url": format!("https://a.example/{i}") }))
            .collect();
        let send: Vec<Value> = (0..2000)
            .map(|i| json!({ "id": format!("i{i}"), "at": i64::MAX, "url": "https://a.example/" }))
            .collect();
        let others = vec![json!({ "name": "n", "at": "x", "tabs": many }); 50];
        for _ in 0..3 {
            t.exchange(
                "p",
                &json!({ "tabs": many, "others": others, "send": send }),
            );
        }
        let h = &t.held["p"];
        assert_eq!((h.tabs.len(), h.others.len()), (MOST_TABS, MOST_OTHERS));
        assert!(h.inbox.len() <= MOST_SENT && h.arrived.len() <= REMEMBERED);
        assert!(h.inbox.iter().all(|s| s.at <= now()) && h.tabs[0].title.chars().count() == 200);
        for m in [
            json!(null),
            json!([]),
            json!({ "tabs": 5, "others": "x", "got": {}, "send": [null, 3] }),
        ] {
            t.exchange("p", &m);
        }
        assert_eq!(
            t.held["p"].tabs.len(),
            MOST_TABS,
            "no list is not an empty list"
        );
        let _ = std::fs::remove_file(&t.file);
    }

    #[test]
    fn a_removed_device_leaves_nothing() {
        let f = place("gone");
        let mut t = Tabs::load(&f);
        t.exchange(
            "p",
            &json!({ "tabs": [{ "title": "T", "url": "https://a.example/" }] }),
        );
        t.keep_only(&["q".into()]);
        assert!(t.held.is_empty() && !std::fs::read_to_string(&f).unwrap().contains("a.example"));
        std::fs::write(&f, "{ no").unwrap();
        assert!(Tabs::load(&f).held.is_empty() && f.with_extension("unreadable.json").exists());
        let _ = std::fs::remove_file(f.with_extension("unreadable.json"));
    }
}
