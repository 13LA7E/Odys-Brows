//! Bookmarks (Q-04): `bookmarks.json` in the data folder, and reading the ones of other browsers on
//! this computer (only when asked to). A private window can open them but changes nothing.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use sync::marks::Mark;

const KEEP: usize = 20_000;
const LARGEST_FILE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    #[serde(default)]
    pub key: u64,
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// The name of its folder; empty for none.
    #[serde(default)]
    pub folder: String,
    /// When it was made, in milliseconds (M-03c). 0 in lists from before.
    #[serde(default)]
    pub added: i64,
}

#[derive(Debug, Default)]
pub struct Bookmarks {
    /// Newest first.
    items: Vec<Bookmark>,
    /// The one removed last and where it was, to put it back.
    removed: Option<(usize, Bookmark)>,
    file: PathBuf,
    read_only: bool,
    /// There is no list on disk, or none that can be read.
    lost: bool,
}

fn short(text: &str, most: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(most)
        .collect()
}

fn now_ms() -> i64 {
    let past = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    past.map_or(0, |d| d.as_millis() as i64)
}

pub fn allowed(url: &str) -> bool {
    url.len() <= 4096 && (url.starts_with("https://") || url.starts_with("http://"))
}

impl Bookmarks {
    pub fn load(file: PathBuf, read_only: bool) -> Self {
        let text = std::fs::read_to_string(&file).ok();
        let mut lost = text.is_none();
        let items = match text.as_deref().map(serde_json::from_str::<Vec<Bookmark>>) {
            Some(Ok(items)) => items,
            Some(Err(e)) => {
                // Never write over a file that could not be read.
                eprintln!("The bookmarks could not be read, the file is kept: {e}");
                if !read_only {
                    let _ = std::fs::rename(&file, file.with_extension("unreadable.json"));
                }
                lost = true;
                Vec::new()
            }
            None => Vec::new(),
        };
        Self {
            items,
            removed: None,
            file,
            read_only,
            lost,
        }
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    /// For the devices (M-03c). Those from before get a time in their order.
    pub fn for_devices(&mut self) -> Vec<Mark> {
        let now = now_ms();
        for (i, b) in self.items.iter_mut().enumerate() {
            if b.added == 0 {
                b.added = now - i as i64 * 1000;
            }
        }
        let all = self.items.iter();
        all.filter_map(|b| Mark::new(&b.url, &b.title, &b.folder, b.added))
            .collect()
    }

    /// The list as all devices have it now, the newest first. What isn't shared stays.
    pub fn replace(&mut self, new: Vec<Mark>) -> Result<(), String> {
        let old = std::mem::take(&mut self.items);
        let mut key = old.iter().map(|b| b.key).max().unwrap_or(0);
        key = key.max(self.removed.as_ref().map_or(0, |(_, b)| b.key));
        let mut there: HashMap<String, Bookmark> = HashMap::new();
        for b in old {
            match Mark::new(&b.url, &b.title, &b.folder, b.added) {
                Some(_) => drop(there.insert(b.url.clone(), b)),
                None => self.items.push(b),
            }
        }
        for m in new {
            let known = there.remove(&m.url);
            let same =
                |b: &Bookmark| Mark::new(&b.url, &b.title, &b.folder, b.added).as_ref() == Some(&m);
            self.items.push(match known {
                Some(b) if same(&b) => b,
                known => Bookmark {
                    key: known.map_or_else(
                        || {
                            key += 1;
                            key
                        },
                        |b| b.key,
                    ),
                    url: m.url,
                    title: m.title,
                    folder: m.folder,
                    added: m.added,
                },
            });
        }
        self.items.sort_by_key(|b| std::cmp::Reverse(b.added));
        self.save()
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn list(&self) -> &[Bookmark] {
        &self.items
    }

    pub fn can_undo(&self) -> bool {
        self.removed.is_some()
    }

    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string(&self.items).map_err(|e| e.to_string())?;
        let part = self.file.with_extension("part");
        std::fs::write(&part, text)
            .and_then(|()| std::fs::rename(&part, &self.file))
            .map_err(|e| format!("The bookmarks could not be saved: {e}"))
    }

    /// Bookmarks the page, or removes its bookmark.
    pub fn toggle(&mut self, url: &str, title: &str) -> Result<(), String> {
        if let Some(b) = self.items.iter().find(|b| b.url == url) {
            return self.remove(b.key);
        }
        let new = Bookmark {
            url: url.into(),
            title: title.into(),
            ..Bookmark::default()
        };
        self.add(vec![new]).map(|_| ())
    }

    /// Adds those that are not there yet, in front and in their order; returns how many.
    pub fn add(&mut self, new: Vec<Bookmark>) -> Result<usize, String> {
        if self.read_only {
            return Err("A private window does not change bookmarks.".into());
        }
        let mut known: HashSet<String> = self.items.iter().map(|b| b.url.clone()).collect();
        let mut key = self.items.iter().map(|b| b.key).max().unwrap_or(0);
        if let Some((_, b)) = &self.removed {
            key = key.max(b.key);
        }
        let newest = self.items.iter().map(|b| b.added).max().unwrap_or(0);
        let mut added = now_ms().max(newest + 1) + new.len() as i64;
        let mut fresh = Vec::new();
        for b in new {
            if self.items.len() + fresh.len() >= KEEP {
                break;
            }
            if allowed(&b.url) && known.insert(b.url.clone()) {
                key += 1;
                added -= 1;
                fresh.push(Bookmark {
                    key,
                    added,
                    title: short(&b.title, 300),
                    folder: short(&b.folder, 80),
                    url: b.url,
                });
            }
        }
        let count = fresh.len();
        if count > 0 {
            fresh.append(&mut self.items);
            self.items = fresh;
            self.save()?;
        }
        Ok(count)
    }

    pub fn edit(&mut self, key: u64, title: &str, folder: &str) -> Result<(), String> {
        if self.read_only {
            return Err("A private window does not change bookmarks.".into());
        }
        if let Some(b) = self.items.iter_mut().find(|b| b.key == key) {
            b.title = short(title, 300);
            b.folder = short(folder, 80);
            self.save()?;
        }
        Ok(())
    }

    pub fn remove(&mut self, key: u64) -> Result<(), String> {
        if self.read_only {
            return Err("A private window does not change bookmarks.".into());
        }
        if let Some(at) = self.items.iter().position(|b| b.key == key) {
            self.removed = Some((at, self.items.remove(at)));
            self.save()?;
        }
        Ok(())
    }

    pub fn undo(&mut self) -> Result<(), String> {
        if let Some((at, b)) = self.removed.take()
            && !self.items.iter().any(|i| i.url == b.url)
        {
            self.items.insert(at.min(self.items.len()), b);
            self.save()?;
        }
        Ok(())
    }

    /// The file format every browser reads.
    pub fn to_html(&self) -> String {
        let esc = |t: &str| {
            t.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let mut out = String::from(
            "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
        );
        let mut folders: Vec<&str> = Vec::new();
        for b in &self.items {
            if !folders.contains(&b.folder.as_str()) {
                folders.push(&b.folder);
            }
        }
        for folder in folders {
            if !folder.is_empty() {
                out.push_str(&format!("<DT><H3>{}</H3>\n<DL><p>\n", esc(folder)));
            }
            for b in self.items.iter().filter(|b| b.folder == folder) {
                let title = if b.title.is_empty() { &b.url } else { &b.title };
                out.push_str(&format!(
                    "<DT><A HREF=\"{}\">{}</A>\n",
                    esc(&b.url),
                    esc(title)
                ));
            }
            if !folder.is_empty() {
                out.push_str("</DL><p>\n");
            }
        }
        out.push_str("</DL><p>\n");
        out
    }
}

/// Where a browser keeps its profiles: its name, whether it is of the Firefox family, the folder.
fn places() -> Vec<(&'static str, bool, PathBuf)> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let mut out = Vec::new();
    if cfg!(windows) {
        if let Some(local) = var("LOCALAPPDATA") {
            for (name, dir) in [
                ("Chrome", "Google/Chrome/User Data"),
                ("Edge", "Microsoft/Edge/User Data"),
                ("Brave", "BraveSoftware/Brave-Browser/User Data"),
                ("Vivaldi", "Vivaldi/User Data"),
                ("Chromium", "Chromium/User Data"),
            ] {
                out.push((name, false, local.join(dir)));
            }
        }
        if let Some(roaming) = var("APPDATA") {
            out.push(("Opera", false, roaming.join("Opera Software")));
            out.push(("Firefox", true, roaming.join("Mozilla/Firefox/Profiles")));
        }
        return out;
    }
    let home = var("HOME").unwrap_or_default();
    let config = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let flatpak = home.join(".var/app");
    for (name, dir, app) in [
        ("Chrome", "google-chrome", "com.google.Chrome"),
        ("Edge", "microsoft-edge", "com.microsoft.Edge"),
        ("Brave", "BraveSoftware/Brave-Browser", "com.brave.Browser"),
        ("Vivaldi", "vivaldi", "com.vivaldi.Vivaldi"),
        ("Chromium", "chromium", "org.chromium.Chromium"),
        ("Opera", "opera", "com.opera.Opera"),
    ] {
        out.push((name, false, config.join(dir)));
        out.push((name, false, flatpak.join(app).join("config").join(dir)));
    }
    out.push(("Firefox", true, config.join("mozilla/firefox")));
    out.push(("Firefox", true, home.join(".mozilla/firefox")));
    out.push((
        "Firefox",
        true,
        flatpak.join("org.mozilla.firefox/.mozilla/firefox"),
    ));
    out.push((
        "Firefox",
        true,
        home.join("snap/firefox/common/.mozilla/firefox"),
    ));
    out
}

/// The bookmark files in a browser's folder: its own and those of its profiles.
fn files_in(dir: &Path, firefox: bool) -> Vec<PathBuf> {
    let name = if firefox {
        "places.sqlite"
    } else {
        "Bookmarks"
    };
    let mut dirs = vec![dir.to_path_buf()];
    let mut inner: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    inner.sort();
    dirs.append(&mut inner);
    dirs.iter()
        .map(|d| d.join(name))
        .filter(|f| std::fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() <= LARGEST_FILE))
        .collect()
}

/// The browsers on this computer that have bookmarks. Looks only at which files exist.
pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (name, firefox, dir) in places() {
        if !out.iter().any(|n| n == name) && !files_in(&dir, firefox).is_empty() {
            out.push(name.to_string());
        }
    }
    out
}

/// The bookmarks of one of [`sources`], all its profiles together. Nothing there is changed.
pub fn read_from(source: &str) -> Result<Vec<Bookmark>, String> {
    let mut out = Vec::new();
    let mut problem = None;
    for (_, firefox, dir) in places().into_iter().filter(|p| p.0 == source) {
        for file in files_in(&dir, firefox) {
            let read = if firefox {
                history::firefox_bookmarks(&file)
                    .map(|rows| {
                        rows.into_iter()
                            .map(|(url, title, folder)| Bookmark {
                                url,
                                title,
                                folder,
                                ..Bookmark::default()
                            })
                            .collect()
                    })
                    .map_err(|e| e.to_string())
            } else {
                std::fs::read_to_string(&file)
                    .map_err(|e| e.to_string())
                    .and_then(|t| from_chromium(&t))
            };
            match read {
                Ok(mut found) => out.append(&mut found),
                Err(e) => problem = Some(e),
            }
        }
    }
    match problem {
        Some(e) if out.is_empty() => Err(format!("{source}'s bookmarks could not be read: {e}")),
        _ => Ok(out),
    }
}

fn from_chromium(text: &str) -> Result<Vec<Bookmark>, String> {
    let all: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for root in ["bookmark_bar", "other", "synced"] {
        walk(&all["roots"][root], "", 0, &mut out);
    }
    Ok(out)
}

fn walk(node: &serde_json::Value, folder: &str, depth: usize, out: &mut Vec<Bookmark>) {
    if depth > 40 {
        return;
    }
    for child in node["children"].as_array().into_iter().flatten() {
        let name = child["name"].as_str().unwrap_or_default();
        if let Some(url) = child["url"].as_str() {
            out.push(Bookmark {
                url: url.into(),
                title: name.into(),
                folder: folder.into(),
                ..Bookmark::default()
            });
        } else {
            walk(child, name, depth + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(url: &str, title: &str, folder: &str) -> Bookmark {
        Bookmark {
            key: 0,
            url: url.into(),
            title: title.into(),
            folder: folder.into(),
            added: 0,
        }
    }

    fn file(name: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("ody-marks-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&f);
        f
    }

    #[test]
    fn bookmarks_are_kept_once_and_can_be_put_back() {
        let f = file("a");
        let mut b = Bookmarks::load(f.clone(), false);
        assert_eq!(
            b.add(vec![
                mark("https://a.org/", " A \n page ", "News"),
                mark("https://a.org/", "again", ""),
                mark("javascript:alert(1)", "bad", ""),
                mark("https://b.org/", "B", ""),
            ]),
            Ok(2)
        );
        b.toggle("https://c.org/", "C").unwrap();
        assert_eq!(b.list()[0].url, "https://c.org/");
        assert_eq!(b.list()[1].title, "A page");
        b.toggle("https://a.org/", "").unwrap();
        assert_eq!(b.list().len(), 2);
        b.undo().unwrap();
        let again = Bookmarks::load(f.clone(), true);
        assert_eq!(again.list(), b.list());
        assert_eq!(again.list()[1].folder, "News");
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn the_list_of_all_devices_replaces_this_one() {
        let f = file("d");
        std::fs::write(&f, r#"[{"key":7,"url":"https://b.org/","title":"B"},{"key":3,"url":"https://a.org/","title":"A"},
            {"key":5,"url":"https://u:p@c.org/","title":"C"}]"#).unwrap();
        let mut b = Bookmarks::load(f.clone(), false);
        let mut all = b.for_devices();
        assert_eq!(all.len(), 2, "not the one with a password in it");
        assert!(
            all[0].added > all[1].added,
            "their order counts as their age"
        );
        assert_eq!(b.for_devices(), all, "once and for all");
        all[1].title = "A2".into();
        all.remove(0);
        all.push(Mark::new("https://d.org/", "D", "News", 5).unwrap());
        b.replace(all).unwrap();
        let now: Vec<_> = b.list().iter().map(|b| (b.key, b.title.as_str())).collect();
        assert_eq!(now, [(3, "A2"), (5, "C"), (8, "D")]);
        b.toggle("https://e.org/", "E").unwrap();
        assert_eq!(b.for_devices()[0].title, "E");
        assert_eq!(Bookmarks::load(f.clone(), false).list(), b.list());
        assert!(!b.lost());
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn a_private_window_changes_nothing_and_a_broken_file_is_kept() {
        let f = file("b");
        let mut private = Bookmarks::load(f.clone(), true);
        assert!(private.toggle("https://a.org/", "A").is_err());
        assert!(!f.exists());
        std::fs::write(&f, "[{broken").unwrap();
        let mut b = Bookmarks::load(f.clone(), false);
        b.toggle("https://a.org/", "A").unwrap();
        let kept = f.with_extension("unreadable.json");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "[{broken");
        let _ = std::fs::remove_file(f);
        let _ = std::fs::remove_file(kept);
    }

    #[test]
    fn chromium_bookmarks_come_with_the_name_of_their_folder() {
        let text = r#"{"roots":{"bookmark_bar":{"name":"Bar","children":[
            {"type":"url","name":"A","url":"https://a.org/"},
            {"type":"folder","name":"Work","children":[{"type":"url","name":"B","url":"https://b.org/"}]}]},
            "other":{"children":[]}}}"#;
        assert_eq!(
            from_chromium(text).unwrap(),
            [
                mark("https://a.org/", "A", ""),
                mark("https://b.org/", "B", "Work")
            ]
        );
        assert!(from_chromium("no").is_err());
    }

    #[test]
    fn the_exported_file_escapes_names() {
        let f = file("c");
        let mut b = Bookmarks::load(f.clone(), false);
        b.add(vec![mark("https://a.org/?x=1&y=\"", "<b>A</b>", "R&D")])
            .unwrap();
        let html = b.to_html();
        assert!(html.contains("<H3>R&amp;D</H3>"));
        assert!(
            html.contains("<A HREF=\"https://a.org/?x=1&amp;y=&quot;\">&lt;b&gt;A&lt;/b&gt;</A>")
        );
        let _ = std::fs::remove_file(f);
    }
}
