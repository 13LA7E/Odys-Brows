//! Notes (H8). Each note is a file of its own in the profile's `notes` folder, so two windows can write at the
//! same time and a broken file takes only itself away. The text is Markdown; pictures lie beside the notes and
//! are named in the text as `![words](note:<name>)`. Nothing here is ever sent anywhere.

use crate::wallpaper;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DAY: i64 = 86_400_000;
/// How long a note stays in the trash.
pub const TRASH_DAYS: i64 = 30;
pub const MAX_TEXT: usize = 400_000;
const MAX_NOTES: usize = 5000;
const PICTURE: &str = "](note:";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub pinned: bool,
    /// Milliseconds since 1970: when it was made, when its words changed last, when it was thrown away (0: not).
    #[serde(default)]
    pub made: i64,
    #[serde(default)]
    pub changed: i64,
    #[serde(default)]
    pub trashed: i64,
}

#[derive(Debug, Default)]
pub struct Notes {
    dir: PathBuf,
}

fn now() -> i64 {
    let past = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    past.map_or(0, |d| d.as_millis() as i64)
}

fn hex(bytes: usize) -> Result<String, String> {
    use ring::rand::SecureRandom;
    let mut b = vec![0u8; bytes];
    ring::rand::SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| "No random numbers.")?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

/// Ids come from the interface and become file names.
fn id_ok(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn picture_ok(name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(id, ext)| id_ok(id) && ["png", "jpg", "webp"].contains(&ext))
}

/// The pictures a text shows.
fn pictures_in(text: &str) -> impl Iterator<Item = &str> {
    text.split(PICTURE)
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(name, _)| name))
        .filter(|name| picture_ok(name))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = path.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(&part, bytes)
        .and_then(|()| std::fs::rename(&part, path))
        .map_err(|e| format!("Not saved: {e}"))
}

/// The first line with words in it, without its Markdown.
pub fn title(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim_start_matches(['#', '>', '-', '*', ' ', '\t']))
        .map(|l| {
            l.trim_start_matches("[ ] ")
                .trim_start_matches("[x] ")
                .trim()
        })
        .find(|l| !l.is_empty() && !l.starts_with("!["));
    let words: String = line.unwrap_or("Note").chars().take(80).collect();
    words.replace("**", "").replace('`', "")
}

/// What is written down for a page or for words chosen on it, with its link.
pub fn from_page(words: &str, page: &str, url: &str) -> String {
    let words = words.trim();
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let site = url
        .split_once("://")
        .map_or(url, |u| u.1)
        .split('/')
        .next()
        .unwrap_or(url);
    let name = if page.is_empty() { site } else { &page };
    let label = |t: &str| {
        let t = t.replace(['[', ']'], " ");
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let link = url
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29");
    if words.is_empty() {
        return format!("# {name}\n\n[{}]({link})\n", label(site));
    }
    let mut out = String::new();
    for l in words.lines() {
        out.push_str("> ");
        out.push_str(l.trim());
        out.push('\n');
    }
    format!("{out}\n[{}]({link})\n", label(name))
}

impl Notes {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, id: &str) -> Result<PathBuf, String> {
        if !id_ok(id) {
            return Err("That is not a note.".into());
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    fn read(path: &Path) -> Option<Note> {
        let note: Note = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        (path.file_stem()?.to_str()? == note.id && id_ok(&note.id)).then_some(note)
    }

    /// All of them, the newest first. Files that can't be read stay where they are and are left out.
    pub fn list(&self) -> Vec<Note> {
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut all: Vec<Note> = files
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| Self::read(&p))
            .collect();
        all.sort_by(|a, b| b.changed.cmp(&a.changed).then(a.id.cmp(&b.id)));
        all
    }

    fn put(&self, note: &Note) -> Result<(), String> {
        let path = self.file(&note.id)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("Not saved: {e}"))?;
        write(&path, &serde_json::to_vec(note).map_err(|e| e.to_string())?)
    }

    pub fn save(&self, id: &str, text: &str, folder: &str, pinned: bool) -> Result<Note, String> {
        let path = self.file(id)?;
        if text.len() > MAX_TEXT {
            return Err("Not saved: this note is too long. Go on in a new one.".into());
        }
        let folder: String = folder.split_whitespace().collect::<Vec<_>>().join(" ");
        let folder: String = folder.chars().take(40).collect();
        let old = Self::read(&path);
        if old.is_none() && std::fs::read_dir(&self.dir).is_ok_and(|d| d.count() >= MAX_NOTES * 2) {
            return Err("Not saved: there are too many notes.".into());
        }
        let same = old.as_ref().is_some_and(|o| o.text == text);
        let note = Note {
            id: id.into(),
            text: text.into(),
            folder,
            pinned,
            made: old.as_ref().map_or_else(now, |o| o.made),
            changed: old
                .as_ref()
                .filter(|_| same)
                .map_or_else(now, |o| o.changed),
            trashed: old.map_or(0, |o| o.trashed),
        };
        self.put(&note)?;
        Ok(note)
    }

    /// A new note with this text; returns its id.
    pub fn keep(&self, text: &str) -> Result<String, String> {
        let id = hex(8)?;
        let most = (0..=text.len().min(MAX_TEXT))
            .rev()
            .find(|i| text.is_char_boundary(*i));
        self.save(&id, &text[..most.unwrap_or(0)], "", false)?;
        Ok(id)
    }

    /// Into the trash, or out of it.
    pub fn trash(&self, id: &str, gone: bool) -> Result<(), String> {
        let Some(mut note) = Self::read(&self.file(id)?) else {
            return Ok(());
        };
        note.trashed = if gone { now() } else { 0 };
        self.put(&note)
    }

    /// For good. Only what is in the trash already.
    pub fn delete(&self, ids: &[String]) -> Result<(), String> {
        for id in ids {
            let path = self.file(id)?;
            if Self::read(&path).is_some_and(|n| n.trashed > 0) {
                std::fs::remove_file(&path).map_err(|e| format!("Not deleted: {e}"))?;
            }
        }
        self.clean(0);
        Ok(())
    }

    /// What has been in the trash long enough goes, and pictures no note shows any more. One that is
    /// `young` (milliseconds) may belong to a note that is being written.
    pub fn clean(&self, young: i64) {
        let all = self.list();
        let old = now() - TRASH_DAYS * DAY;
        for n in all.iter().filter(|n| n.trashed > 0 && n.trashed < old) {
            if let Ok(path) = self.file(&n.id) {
                let _ = std::fs::remove_file(path);
            }
        }
        let files: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .collect();
        // With a note that can't be read nobody knows which pictures it shows.
        let notes = files
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "json"));
        if notes.count() > all.len() {
            return;
        }
        let shown: HashSet<&str> = all
            .iter()
            .filter(|n| n.trashed == 0 || n.trashed >= old)
            .flat_map(|n| pictures_in(&n.text))
            .collect();
        for p in &files {
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let age = std::fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok());
            if picture_ok(name)
                && !shown.contains(name)
                && age.is_some_and(|a| a >= Duration::from_millis(young.max(0) as u64))
            {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// Keeps a picture (`data:` address) and returns its name.
    pub fn add_picture(&self, data: &str) -> Result<String, String> {
        let (mime, bytes) = wallpaper::decode(data)?;
        let ext = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            _ => "webp",
        };
        let name = format!("{}.{ext}", hex(8)?);
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("Not saved: {e}"))?;
        write(&self.dir.join(&name), &bytes)?;
        Ok(name)
    }

    pub fn picture(&self, name: &str) -> Option<String> {
        use base64::Engine as _;
        if !picture_ok(name) {
            return None;
        }
        let bytes = std::fs::read(self.dir.join(name)).ok()?;
        let mime = match name.rsplit('.').next()? {
            "png" => "image/png",
            "jpg" => "image/jpeg",
            _ => "image/webp",
        };
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Some(format!("data:{mime};base64,{data}"))
    }

    /// For the backup: every note that is not in the trash, and its pictures as far as there is `room`
    /// (bytes of base64). The number is of the pictures that did not fit or could not be read.
    pub fn pack(&self, mut room: usize) -> (Vec<Note>, BTreeMap<String, String>, usize) {
        use base64::Engine as _;
        let notes: Vec<Note> = self.list().into_iter().filter(|n| n.trashed == 0).collect();
        let (mut pictures, mut left) = (BTreeMap::new(), 0);
        for name in notes.iter().flat_map(|n| pictures_in(&n.text)) {
            if pictures.contains_key(name) {
                continue;
            }
            let path = self.dir.join(name);
            let size = std::fs::metadata(&path).map_or(usize::MAX, |m| m.len() as usize);
            let data = (size < room / 4 * 3)
                .then(|| std::fs::read(&path).ok())
                .flatten()
                .map(|b| base64::engine::general_purpose::STANDARD.encode(b));
            match data {
                Some(d) if d.len() <= room => {
                    room -= d.len();
                    pictures.insert(name.to_string(), d);
                }
                _ => left += 1,
            }
        }
        (notes, pictures, left)
    }

    /// From a backup: adds the notes that are not here yet, and their pictures. What is here stays as it
    /// is. Returns how many were added.
    pub fn unpack(
        &self,
        notes: &[Note],
        pictures: &BTreeMap<String, String>,
    ) -> Result<usize, String> {
        use base64::Engine as _;
        let mut added = 0;
        let here = self.list().len();
        for n in notes {
            let path = self.file(&n.id)?;
            if path.exists() || n.text.len() > MAX_TEXT {
                continue;
            }
            if here + added >= MAX_NOTES {
                return Err("there are too many notes".into());
            }
            // The pictures first: a note must not show one that isn't there.
            for name in pictures_in(&n.text) {
                let to = self.dir.join(name);
                if let Some(data) = pictures.get(name).filter(|_| !to.exists())
                    && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data)
                {
                    std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
                    write(&to, &bytes)?;
                }
            }
            self.put(&Note {
                folder: n.folder.chars().take(40).collect(),
                trashed: 0,
                ..n.clone()
            })?;
            added += 1;
        }
        Ok(added)
    }

    /// Writes notes as Markdown: one without pictures as a file, more as a folder. Returns what was made.
    pub fn export(&self, ids: &[String], into: &Path) -> Result<PathBuf, String> {
        let notes: Vec<Note> = self
            .list()
            .into_iter()
            .filter(|n| ids.contains(&n.id) && n.trashed == 0)
            .collect();
        let bad = |e: std::io::Error| format!("Not saved: {e}");
        let named = |n: &Note| {
            let name = segdl::sanitize_filename(&title(&n.text));
            format!("{}.md", name.trim_end_matches('.'))
        };
        match notes.as_slice() {
            [] => Err("There is nothing to export.".into()),
            [one] if pictures_in(&one.text).next().is_none() => {
                let path = segdl::unique_path(into, &named(one));
                std::fs::write(&path, &one.text).map_err(bad)?;
                Ok(path)
            }
            all => {
                let folder = segdl::unique_path(into, "Constellations notes");
                for n in all {
                    let under = match n.folder.as_str() {
                        "" => folder.clone(),
                        f => folder.join(segdl::sanitize_filename(f)),
                    };
                    std::fs::create_dir_all(&under).map_err(bad)?;
                    for name in pictures_in(&n.text) {
                        // A picture that is gone doesn't keep the words from being saved.
                        let _ = std::fs::copy(self.dir.join(name), under.join(name));
                    }
                    let path = segdl::unique_path(&under, &named(n));
                    std::fs::write(path, n.text.replace(PICTURE, "](")).map_err(bad)?;
                }
                Ok(folder)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> (Notes, PathBuf) {
        let dir = std::env::temp_dir().join(format!("cons-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Notes::new(dir.join("notes")), dir)
    }
    const A: &str = "00000000000000aa";
    const B: &str = "00000000000000bb";

    #[test]
    fn a_note_is_kept_changed_thrown_away_and_deleted() {
        let (n, dir) = place("life");
        assert!(n.list().is_empty());
        let first = n.save(A, "One", "  Work   things ", false).unwrap();
        assert_eq!(first.folder, "Work things");
        // Pinning or moving it is no change of its words.
        let pinned = n.save(A, "One", "", true).unwrap();
        assert_eq!((pinned.made, pinned.changed), (first.made, first.changed));
        n.delete(&[A.into()]).unwrap();
        assert_eq!(n.list().len(), 1, "only from the trash");
        n.trash(A, true).unwrap();
        assert!(n.list()[0].trashed > 0);
        n.trash(A, false).unwrap();
        assert_eq!(n.list()[0].trashed, 0);
        n.trash(A, true).unwrap();
        n.delete(&[A.into()]).unwrap();
        assert!(n.list().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn names_from_outside_never_leave_the_folder() {
        let (n, dir) = place("names");
        for bad in [
            "",
            "../../etc/passwd",
            "00000000000000AA",
            "00000000000000a/",
        ] {
            assert!(n.save(bad, "x", "", false).is_err(), "{bad}");
            assert!(n.trash(bad, true).is_err());
            assert!(n.picture(&format!("{bad}.png")).is_none());
        }
        assert!(n.picture("00000000000000aa.json").is_none());
        assert!(n.add_picture("data:image/svg+xml;base64,PHN2Zz4=").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_file_takes_only_itself_away_and_no_pictures() {
        let (n, dir) = place("broken");
        n.save(A, "Fine", "", false).unwrap();
        std::fs::write(n.dir.join(format!("{B}.json")), "{\"id\":").unwrap();
        std::fs::write(n.dir.join(format!("{B}.png")), "x").unwrap();
        assert_eq!(n.list().len(), 1);
        n.clean(0);
        assert!(n.dir.join(format!("{B}.json")).exists());
        assert!(n.dir.join(format!("{B}.png")).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pictures_go_with_the_last_note_that_shows_them() {
        let (n, dir) = place("pictures");
        let png = "data:image/png;base64,iVBORw0KGgoAAAAAAAAA";
        let name = n.add_picture(png).unwrap();
        assert!(n.picture(&name).unwrap().starts_with("data:image/png"));
        n.clean(DAY);
        assert!(n.picture(&name).is_some(), "its note may still be written");
        let text = format!("# Trip\n\n![The sea](note:{name})\n");
        n.save(A, &text, "", false).unwrap();
        n.trash(A, true).unwrap();
        n.clean(0);
        assert!(n.picture(&name).is_some(), "it can be put back");
        n.delete(&[A.into()]).unwrap();
        assert!(n.picture(&name).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_trash_is_emptied_after_a_month() {
        let (n, dir) = place("month");
        n.save(A, "Old", "", false).unwrap();
        let mut old = n.list().remove(0);
        old.trashed = now() - (TRASH_DAYS + 1) * DAY;
        n.put(&old).unwrap();
        n.save(B, "New", "", false).unwrap();
        n.trash(B, true).unwrap();
        n.clean(DAY);
        let left: Vec<String> = n.list().into_iter().map(|n| n.id).collect();
        assert_eq!(left, [B]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_page_or_a_quotation_comes_with_its_link() {
        let url = "https://example.com/a_(b)?q=1";
        assert_eq!(
            from_page("", "A  page\n[draft]", url),
            "# A page [draft]\n\n[example.com](https://example.com/a_%28b%29?q=1)\n"
        );
        assert_eq!(
            from_page(" first\nsecond ", "A [page]", url),
            "> first\n> second\n\n[A page](https://example.com/a_%28b%29?q=1)\n"
        );
        assert_eq!(title(&from_page("first\nsecond", "x", url)), "first");
        assert_eq!(title("\n\n- [x] **Buy** milk"), "Buy milk");
        assert_eq!(title(""), "Note");
    }

    #[test]
    fn notes_leave_as_markdown_with_their_pictures() {
        let (n, dir) = place("export");
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        n.save(A, "# A/B: plan", "", false).unwrap();
        let one = n.export(&[A.into()], &out).unwrap();
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "# A/B: plan");
        assert!(one.parent() == Some(&*out) && one.extension().unwrap() == "md");
        let name = n
            .add_picture("data:image/png;base64,iVBORw0KGgoAAAAAAAAA")
            .unwrap();
        n.save(B, &format!("Sea\n![s](note:{name})"), "Trips/2027", false)
            .unwrap();
        let folder = n.export(&[A.into(), B.into()], &out).unwrap();
        let under = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .find(|f| f.path().is_dir())
            .unwrap();
        assert!(under.path().join(&name).exists());
        assert!(
            std::fs::read_to_string(under.path().join("Sea.md"))
                .unwrap()
                .contains(&format!("]({name})"))
        );
        assert!(n.export(&[], &out).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_backup_brings_what_is_missing_and_changes_nothing_else() {
        let at =
            |n: &str| std::env::temp_dir().join(format!("cons-pack-{n}-{}", std::process::id()));
        let (a, b) = (Notes::new(at("a")), Notes::new(at("b")));
        let pic = "00000000000000aa.png";
        std::fs::create_dir_all(&a.dir).unwrap();
        std::fs::write(a.dir.join(pic), b"picture").unwrap();
        let (one, two, gone) = ("0000000000000001", "0000000000000002", "0000000000000003");
        a.save(one, &format!("One ![x](note:{pic})"), "Work", true)
            .unwrap();
        a.save(two, "Two", "", false).unwrap();
        a.save(gone, "Gone", "", false).unwrap();
        a.trash(gone, true).unwrap();
        b.save(two, "Two, written on", "", false).unwrap();

        let (notes, pictures, left) = a.pack(10_000);
        assert_eq!((notes.len(), pictures.len(), left), (2, 1, 0));
        assert_eq!(a.pack(4).2, 1); // no room for the picture, and it says so
        assert_eq!(b.unpack(&notes, &pictures), Ok(1));
        assert_eq!(b.unpack(&notes, &pictures), Ok(0));
        let all = b.list();
        let text = |id: &str| all.iter().find(|n| n.id == id).unwrap();
        assert_eq!(text(two).text, "Two, written on");
        assert_eq!(
            (text(one).folder.as_str(), text(one).pinned),
            ("Work", true)
        );
        assert_eq!(std::fs::read(b.dir.join(pic)).unwrap(), b"picture");
        // A made-up file names no other place.
        let bad = Note {
            id: "../../x".into(),
            ..Default::default()
        };
        assert!(b.unpack(&[bad], &pictures).is_err());
        for n in [a, b] {
            let _ = std::fs::remove_dir_all(n.dir);
        }
    }
}
