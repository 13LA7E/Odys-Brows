//! Bookmarks on several devices (M-03c). A bookmark is known by its address; the later change to it wins, and a deletion
//! is a change like others. Of a deleted one only a hash of its address is kept. The phone's half is `Merge.kt`; both
//! are tested with `app/sync/tests/marks.txt`.
//!
//! The list itself belongs to the browser. Here is what is known of it besides: when what changed, and what the list
//! was when it was looked at last (`base`). So every way to change the list is noticed, whoever made it.

use crate::parts::{MOST, MOST_TEXT, Store, plain};
use crate::tabs::Page;
use crate::{B64, clean_text, random, write_private};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Bookmarks, and separately deletions that are remembered.
const KEEP: usize = 20_000;
/// More deletions than this at once, and more than a quarter of all: the owner is asked.
const MANY: usize = 20;
/// The largest time a device may name (about the year 2255).
const LATEST: i64 = 9_000_000_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub url: String,
    pub title: String,
    pub folder: String,
    /// When it was made, in milliseconds. The newest stands first.
    pub added: i64,
}

impl Mark {
    /// None for what is not shared: anything but plain web addresses.
    pub fn new(url: &str, title: &str, folder: &str, added: i64) -> Option<Self> {
        let page = Page::new("", url).filter(|p| p.url.len() <= 4096)?;
        (0..=LATEST).contains(&added).then(|| Self {
            url: page.url,
            title: clean_text(title, 300),
            folder: clean_text(folder, 80),
            added,
        })
    }
    pub fn id(&self) -> String {
        id_of(&self.url)
    }
    /// Everything about it as one text, to compare.
    fn text(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}",
            self.url, self.title, self.folder, self.added
        )
    }
    fn stamp(&self) -> String {
        short_hash(&self.text())
    }
}

fn short_hash(text: &str) -> String {
    B64.encode(&ring::digest::digest(&ring::digest::SHA256, text.as_bytes()).as_ref()[..16])
}
pub fn id_of(url: &str) -> String {
    short_hash(url)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Rec {
    changed: i64,
    seq: u64,
    /// The epoch of the device it came from; empty: made here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    via: String,
    /// None: deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mark: Option<Mark>,
}

/// Which of two versions stays. The same everywhere, whichever came first: the later one, then a deletion, then the
/// larger text.
fn wins(new: (i64, Option<&Mark>), old: (i64, Option<&Mark>)) -> bool {
    let key = |(changed, m): (i64, Option<&Mark>)| {
        (
            changed,
            m.is_none(),
            m.map(Mark::text).unwrap_or_default().into_bytes(),
        )
    };
    key(new) > key(old)
}

/// A device wants to delete many at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub device: String,
    ids: Vec<(String, i64)>,
}
impl Asked {
    pub fn count(&self) -> usize {
        self.ids.len()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Known {
    epoch: String,
    top: u64,
    recs: BTreeMap<String, Rec>,
    base: BTreeMap<String, String>,
    have: BTreeMap<String, (String, u64)>,
}

#[derive(Default)]
pub struct Marks {
    k: Known,
    /// Waits for the owner's answer. Not on disk: after a restart the device brings it again.
    pub asked: Option<Asked>,
    allowed: Option<String>,
    file: PathBuf,
}

fn new_epoch() -> Result<String, String> {
    Ok(B64.encode(random::<12>()?))
}

impl Marks {
    /// `lost`: the browser's own list could not be read. Then nothing is known here either and the devices bring it
    /// back; otherwise the missing list would look like everything was deleted.
    pub fn load(file: &Path, lost: bool) -> Result<Self, String> {
        let mut k: Known = match std::fs::read(file).map(|b| serde_json::from_slice(&b)) {
            Ok(Ok(k)) if !lost => k,
            Ok(Err(e)) => {
                eprintln!("What is known of the bookmarks on your devices could not be read: {e}");
                let _ = std::fs::rename(file, file.with_extension("unreadable.json"));
                Known::default()
            }
            _ => Known::default(),
        };
        if k.epoch.is_empty() {
            k.epoch = new_epoch()?;
        }
        Ok(Self {
            k,
            file: file.into(),
            ..Self::default()
        })
    }

    pub fn save(&self) -> Result<(), String> {
        if self.file.as_os_str().is_empty() {
            return Ok(()); // tests
        }
        let text = serde_json::to_vec(&self.k).map_err(|e| e.to_string())?;
        let part = self.file.with_extension("part");
        write_private(&part, &text)
            .and_then(|_| std::fs::rename(&part, &self.file))
            .map_err(|e| {
                format!("What is known of the bookmarks on your devices could not be saved: {e}")
            })
    }

    fn put(&mut self, id: String, changed: i64, via: &str, mark: Option<Mark>) {
        self.k.top += 1;
        let rec = Rec {
            changed,
            seq: self.k.top,
            via: via.into(),
            mark,
        };
        self.k.recs.insert(id, rec);
    }

    /// Looks at the browser's list and notes what was changed there. True: something was.
    pub fn local(&mut self, list: &[Mark], now: i64) -> bool {
        // At the very start nobody knows when something was changed; when it was made is the best guess.
        let first = self.k.recs.is_empty() && self.k.base.is_empty();
        let top = self.k.top;
        let mut there = BTreeSet::new();
        for m in list {
            let (id, stamp) = (m.id(), m.stamp());
            if !there.insert(id.clone()) || self.k.base.get(&id) == Some(&stamp) {
                continue;
            }
            self.k.base.insert(id.clone(), stamp);
            let old = self.k.recs.get(&id);
            if old.and_then(|r| r.mark.as_ref()) != Some(m) {
                // Always later than what it replaces, even if that came from a clock that is ahead.
                let changed = old.map_or(if first { m.added } else { now }, |r| {
                    now.max(r.changed + 1)
                });
                self.put(id, changed, "", Some(m.clone()));
            }
        }
        let gone: Vec<String> = (self.k.base.keys())
            .filter(|id| !there.contains(*id))
            .cloned()
            .collect();
        for id in gone {
            self.k.base.remove(&id);
            if let Some(r) = self.k.recs.get(&id).filter(|r| r.mark.is_some()) {
                let changed = now.max(r.changed + 1);
                self.put(id, changed, "", None);
            }
        }
        self.k.top != top
    }

    /// The browser's list is now what `live` said.
    pub fn shown(&mut self) {
        let live = self.k.recs.iter();
        self.k.base = live
            .filter_map(|(id, r)| Some((id.clone(), r.mark.as_ref()?.stamp())))
            .collect();
    }

    /// All bookmarks, the newest first.
    pub fn live(&self) -> Vec<Mark> {
        let mut all: Vec<Mark> = (self.k.recs.values())
            .filter_map(|r| r.mark.clone())
            .collect();
        all.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.url.cmp(&b.url)));
        all
    }

    /// The owner's answer to `asked`: delete them here too, or keep them everywhere.
    pub fn decide(&mut self, delete: bool, now: i64) {
        let Some(a) = self.asked.take() else { return };
        if delete {
            self.allowed = Some(a.device);
            return;
        }
        for (id, changed) in a.ids {
            if let Some(m) = self.k.recs.get(&id).and_then(|r| r.mark.clone()) {
                self.put(id, now.max(changed + 1), "", Some(m));
            }
        }
    }

    /// Devices that were removed are forgotten.
    pub fn keep_only(&mut self, devices: &[String]) {
        self.k.have.retain(|id, _| devices.contains(id));
        if (self.asked.as_ref()).is_some_and(|a| !devices.contains(&a.device)) {
            self.asked = None;
        }
    }

    /// Deletions are few and small; only a very long list of them is cut, the oldest first.
    fn trim(&mut self) {
        let mut gone: Vec<(u64, String)> = (self.k.recs.iter())
            .filter(|(_, r)| r.mark.is_none())
            .map(|(id, r)| (r.seq, id.clone()))
            .collect();
        if gone.len() > KEEP {
            gone.sort();
            for (_, id) in &gone[..gone.len() - KEEP] {
                self.k.recs.remove(id);
            }
        }
    }
}

/// A change from elsewhere: id, time, and the bookmark if it is not a deletion.
fn read(v: &Value) -> Option<(String, i64, Option<Mark>)> {
    let changed = v["changed"].as_i64().filter(|c| (0..=LATEST).contains(c))?;
    if v["gone"] == true {
        return Some((plain(&v["id"])?.into(), changed, None));
    }
    let t = |k: &str| v[k].as_str().unwrap_or("");
    let m = Mark::new(
        v["url"].as_str()?,
        t("title"),
        t("folder"),
        v["added"].as_i64()?,
    )?;
    Some((m.id(), changed, Some(m)))
}

impl Store for Marks {
    fn epoch(&self) -> String {
        self.k.epoch.clone()
    }
    fn top(&self) -> u64 {
        self.k.top
    }
    fn have(&self, peer: &str) -> (String, u64) {
        self.k.have.get(peer).cloned().unwrap_or_default()
    }
    fn since(&self, from: u64, via: &str) -> (Vec<Value>, u64) {
        let mut new: Vec<(&String, &Rec)> =
            (self.k.recs.iter()).filter(|(_, r)| r.seq > from).collect();
        new.sort_by_key(|(_, r)| r.seq);
        let (mut items, mut text) = (Vec::new(), 0);
        for (id, r) in new {
            if items.len() >= MOST || text > MOST_TEXT {
                return (items, r.seq - 1);
            }
            if r.via == via {
                continue;
            }
            items.push(match &r.mark {
                None => json!({ "id": id, "changed": r.changed, "gone": true }),
                Some(m) => {
                    text += m.url.len() + m.title.len();
                    json!({ "changed": r.changed, "url": m.url, "title": m.title, "folder": m.folder, "added": m.added })
                }
            });
        }
        (items, self.k.top)
    }
    fn take(
        &mut self,
        peer: &str,
        epoch: &str,
        upto: u64,
        items: &[Value],
    ) -> Result<bool, String> {
        let mut better: Vec<(String, i64, Option<Mark>)> = Vec::new();
        for (id, changed, mark) in items.iter().filter_map(read) {
            let old = self.k.recs.get(&id);
            if old.is_none_or(|r| wins((changed, mark.as_ref()), (r.changed, r.mark.as_ref()))) {
                better.push((id, changed, mark));
            }
        }
        let live = self.k.recs.values().filter(|r| r.mark.is_some()).count();
        let there = |id: &str| self.k.recs.get(id).is_some_and(|r| r.mark.is_some());
        let gone: Vec<(String, i64)> = (better.iter())
            .filter(|(id, _, m)| m.is_none() && there(id))
            .map(|(id, c, _)| (id.clone(), *c))
            .collect();
        if gone.len() > MANY && gone.len() * 4 > live && self.allowed.as_deref() != Some(peer) {
            let asked = Asked {
                device: peer.into(),
                ids: gone,
            };
            let new = self.asked.as_ref() != Some(&asked);
            self.asked = Some(asked);
            return Ok(new);
        }
        self.allowed = None;
        self.asked = self.asked.take().filter(|a| a.device != peer);
        let new = !better.is_empty();
        let mut room = KEEP.saturating_sub(live);
        for (id, changed, mark) in better {
            if mark.is_some() && !self.k.recs.get(&id).is_some_and(|r| r.mark.is_some()) {
                if room == 0 {
                    continue;
                }
                room -= 1;
            }
            self.put(id, changed, epoch, mark);
        }
        self.trim();
        self.k.have.insert(peer.into(), (epoch.into(), upto));
        self.save()?;
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::answer;

    fn new() -> Marks {
        Marks {
            k: Known {
                epoch: new_epoch().unwrap(),
                ..Known::default()
            },
            ..Marks::default()
        }
    }
    fn mark(n: u64, title: &str) -> Mark {
        Mark::new(&format!("https://example.com/{n}"), title, "", n as i64).unwrap()
    }
    /// A phone `a` and a computer `b` talk until nothing is new, as `Shared.kt` does it.
    pub(crate) fn talk(
        a: (&str, &mut Marks),
        b: (&str, &mut Marks),
        breaks: &mut dyn FnMut() -> bool,
    ) {
        let mut theirs = json!(["", 0]);
        for _ in 0..50 {
            let from = match (theirs[0].as_str(), theirs[1].as_u64()) {
                (Some(e), Some(n)) if e == a.1.epoch() => Some(n),
                _ => None,
            };
            let h = a.1.have(b.0);
            let mut m = json!({ "epoch": a.1.epoch(), "have": [h.0, h.1] });
            let e = b.1.epoch();
            let (items, upto) = a.1.since(from.unwrap_or(0), &e);
            m["from"] = json!(from.unwrap_or(0));
            m["upto"] = json!(upto);
            m["items"] = json!(items);
            let (r, _) = answer(b.1, a.0, &m);
            if breaks() {
                return; // the answer never arrived
            }
            let before = (a.1.have(b.0), theirs.clone());
            answer(a.1, b.0, &r);
            theirs = r["have"].clone();
            if before == (a.1.have(b.0), theirs.clone()) {
                return;
            }
        }
        panic!("they never come to an end");
    }

    /// The same lines `MergeTest.kt` reads.
    #[test]
    fn the_same_examples_as_on_the_phone() {
        let text = std::fs::read_to_string("tests/marks.txt").unwrap();
        let un = |s: &str| serde_json::from_str::<String>(&format!("\"{s}\"")).unwrap();
        let mut n = 0;
        for l in text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let f: Vec<&str> = l.split('|').collect();
            match f[0] {
                "clean" => assert_eq!(
                    clean_text(&un(f[1]), f[2].parse().unwrap()),
                    un(f[3]),
                    "{l}"
                ),
                "id" => assert_eq!(id_of(f[1]), f[2], "{l}"),
                "address" => assert_eq!(
                    Mark::new(&un(f[1]), "", "", 0).is_some(),
                    f[2] == "yes",
                    "{l}"
                ),
                "stamp" => assert_eq!(
                    Mark::new(f[1], &un(f[2]), &un(f[3]), f[4].parse().unwrap())
                        .unwrap()
                        .stamp(),
                    f[5],
                    "{l}"
                ),
                "wins" => {
                    let v = |i: usize| {
                        let m = (f[i + 1] != "gone").then(|| {
                            Mark::new(
                                "https://example.com/",
                                &un(f[i + 1]),
                                "",
                                f[i + 2].parse().unwrap(),
                            )
                            .unwrap()
                        });
                        (f[i].parse::<i64>().unwrap(), m)
                    };
                    let (a, b) = (v(1), v(4));
                    assert_eq!(
                        wins((a.0, a.1.as_ref()), (b.0, b.1.as_ref())),
                        f[7] == "yes",
                        "{l}"
                    );
                }
                other => panic!("{other}"),
            }
            n += 1;
        }
        assert!(n > 25);
    }

    #[test]
    fn notices_every_change_of_the_list() {
        let mut m = new();
        assert!(m.local(&[mark(2, "b"), mark(1, "a")], 1000));
        assert_eq!(m.k.recs[&mark(1, "").id()].changed, 1, "when it was made");
        assert!(!m.local(&[mark(2, "b"), mark(1, "a")], 2000));
        assert!(m.local(&[mark(2, "B")], 3000));
        assert_eq!(m.live(), [mark(2, "B")]);
        let gone = &m.k.recs[&mark(1, "").id()];
        assert!(gone.mark.is_none() && gone.changed == 3000);
        // Nothing of a deleted one's address stays.
        assert!(
            !serde_json::to_string(&m.k)
                .unwrap()
                .contains("example.com/1")
        );
        // Again, though the clock was put back.
        assert!(m.local(&[mark(2, "B"), mark(1, "a")], 10));
        assert_eq!(m.k.recs[&mark(1, "").id()].changed, 3001);
    }

    #[test]
    fn a_change_that_is_not_in_the_list_yet_is_no_deletion() {
        let (mut a, mut b) = (new(), new());
        a.local(&[mark(1, "a")], 100);
        b.local(&[mark(2, "b")], 100);
        talk(("a", &mut a), ("b", &mut b), &mut || false);
        // The browser was closed before it wrote the new list: it still has only its own.
        assert!(!b.local(&[mark(2, "b")], 200));
        assert_eq!(b.live().len(), 2);
        // It wrote the list, but was closed before that was noted.
        let live = b.live();
        assert!(!b.local(&live, 300));
        b.shown();
        assert!(b.local(&[mark(2, "b")], 400));
        assert_eq!(b.live(), [mark(2, "b")]);
    }

    #[test]
    fn asks_before_many_are_deleted() {
        let all: Vec<Mark> = (0..60).map(|n| mark(n, "x")).collect();
        for delete in [true, false] {
            let (mut a, mut b) = (new(), new());
            a.local(&all, 100);
            talk(("a", &mut a), ("b", &mut b), &mut || false);
            b.shown();
            assert_eq!(b.live().len(), 60);
            a.local(&all[..30], 1000);
            talk(("a", &mut a), ("b", &mut b), &mut || false);
            assert_eq!(b.live().len(), 60, "nothing without an answer");
            assert_eq!(b.asked.as_ref().unwrap().count(), 30);
            b.decide(delete, 50); // a clock that is behind
            talk(("a", &mut a), ("b", &mut b), &mut || false);
            let left = if delete { 30 } else { 60 };
            assert_eq!((a.live().len(), b.live().len()), (left, left));
            assert!(b.asked.is_none());
        }
    }

    #[test]
    fn a_lost_list_comes_back_instead_of_going_everywhere() {
        let dir = std::env::temp_dir().join(format!("cnst-marks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("m.json");
        let (mut a, mut b) = (new(), Marks::load(&f, false).unwrap());
        a.local(&[mark(1, "a"), mark(2, "b")], 100);
        talk(("a", &mut a), ("b", &mut b), &mut || false);
        b.shown();
        b.save().unwrap();
        let mut b = Marks::load(&f, true).unwrap();
        b.local(&[], 500);
        talk(("a", &mut a), ("b", &mut b), &mut || false);
        assert_eq!((a.live().len(), b.live().len()), (2, 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rubbish_changes_nothing() {
        let mut m = new();
        m.local(&[mark(1, "a")], 100);
        for part in [
            json!(null),
            json!({ "epoch": "" }),
            json!({ "epoch": "a b" }),
            json!({ "epoch": 5 }),
        ] {
            assert_eq!(answer(&mut m, "x", &part), (Value::Null, false));
        }
        let bad = json!([null, 5, {}, { "gone": true }, { "id": "../x", "changed": 9, "gone": true },
            { "url": "javascript:1", "changed": 9, "added": 1 }, { "url": "https://a.example/", "changed": -1, "added": 1 },
            { "url": "https://a.example/", "changed": 9.5, "added": 1 }, { "url": "https://u:p@a.example/", "changed": 9, "added": 1 }]);
        answer(
            &mut m,
            "x",
            &json!({ "epoch": "e", "from": 0, "upto": 9, "items": bad }),
        );
        assert_eq!(m.live(), [mark(1, "a")]);
        // A part that skips something is not taken.
        let far = json!({ "epoch": "e", "from": 50, "upto": 60, "items": [{ "url": "https://b.example/", "changed": 9, "added": 1 }] });
        assert_eq!(answer(&mut m, "x", &far).0["have"], json!(["e", 9]));
        assert_eq!(m.live().len(), 1);
    }

    /// Two computers that never meet and a phone, clocks that differ, breaks in the connection, lists that are written
    /// late: in the end all three have the same, and nothing deleted is back.
    #[test]
    fn three_devices_end_with_the_same_list() {
        for seed in 1..=60u64 {
            let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut dice = |n: u64| {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                r % n
            };
            let names = ["phone", "linux", "windows"];
            let mut m = [new(), new(), new()];
            let mut list: [Vec<Mark>; 3] = Default::default();
            let skew = [0i64, 7_200_000, -3_600_000];
            for step in 0..200i64 {
                let now = |i: usize| 1_800_000_000_000 + step * 1000 + skew[i];
                let i = dice(3) as usize;
                match dice(6) {
                    0 | 1 => {
                        let n = dice(25);
                        if !list[i].iter().any(|x| x.url.ends_with(&format!("/{n}"))) {
                            list[i].push(
                                Mark::new(&format!("https://example.com/{n}"), "new", "", now(i))
                                    .unwrap(),
                            );
                        }
                    }
                    2 if !list[i].is_empty() => {
                        let n = dice(list[i].len() as u64) as usize;
                        list[i][n].title = format!("t{}", dice(9));
                    }
                    3 if !list[i].is_empty() => {
                        let n = dice(list[i].len() as u64) as usize;
                        list[i].remove(n);
                    }
                    _ => {
                        let c = 1 + dice(2) as usize;
                        m[0].local(&list[0], now(0));
                        m[c].local(&list[c], now(c));
                        let (p, rest) = m.split_at_mut(1);
                        let (cut, mut n) = (dice(4), 0);
                        talk(
                            (names[0], &mut p[0]),
                            (names[c], &mut rest[c - 1]),
                            &mut || {
                                n += 1;
                                n == cut
                            },
                        );
                        for x in [0, c] {
                            m[x].decide(true, now(x));
                            if dice(3) > 0 {
                                m[x].local(&list[x], now(x));
                                list[x] = m[x].live();
                                m[x].shown();
                            }
                        }
                    }
                }
            }
            for _ in 0..4 {
                for c in [1, 2] {
                    for x in [0, c] {
                        m[x].local(&list[x], 1_800_001_000_000 + skew[x]);
                    }
                    let (p, rest) = m.split_at_mut(1);
                    talk(
                        (names[0], &mut p[0]),
                        (names[c], &mut rest[c - 1]),
                        &mut || false,
                    );
                    for x in [0, c] {
                        m[x].decide(true, 0);
                        list[x] = m[x].live();
                        m[x].shown();
                    }
                }
            }
            assert_eq!(list[0], list[1], "seed {seed}");
            assert_eq!(list[0], list[2], "seed {seed}");
        }
    }
}
