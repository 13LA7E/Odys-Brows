//! The private folder of Downloads: files that only this browser can open, and only after the
//! system has checked that it is you.
//!
//! Every file is encrypted on its own (AES-256-GCM, in pieces so that a film can be played from
//! the middle), with its name inside, under a key that the system's secure store keeps. There is
//! no list beside them that could get lost or say too much: the folder *is* the list. Nothing is
//! deleted elsewhere before the encrypted copy has been read back and found the same.

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, MAX_TAG_LEN, Nonce, UnboundKey};
use ring::digest::{Context, SHA256};
use ring::hkdf::{HKDF_SHA256, Salt};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The name of the key in the system's secure store.
const KEY: &str = "private-folder";
const MAGIC: &[u8; 4] = b"CPF1";
const ENDING: &str = "private";
/// How much is encrypted at a time.
const PIECE: usize = 64 * 1024;
const TAG: usize = MAX_TAG_LEN;
/// Magic, salt, length of the file, length of what is known about it.
const HEAD: usize = 4 + 16 + 8 + 4;
/// The number the description is encrypted under; no file has that many pieces.
const ABOUT: u64 = u64::MAX;

const DAMAGED: &str = "This file is damaged and can't be opened.";

/// What is known about a file. It is encrypted too.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub name: String,
    pub url: String,
    /// Seconds since 1970.
    pub when: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub size: u64,
    pub about: About,
}

pub struct Folder {
    dir: PathBuf,
    key: [u8; 32],
}

impl std::fmt::Debug for Folder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Folder({})", self.dir.display())
    }
}

fn say(e: std::io::Error) -> String {
    e.to_string()
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    use ring::rand::SecureRandom;
    let mut out = [0u8; N];
    ring::rand::SystemRandom::new()
        .fill(&mut out)
        .map_err(|_| "The system gives no random numbers.")?;
    Ok(out)
}

/// A name nobody can guess.
pub fn random_name() -> Option<String> {
    random::<16>().ok().map(|r| hex(&r))
}

/// Whether there is something in it already. That can be seen without the key.
pub fn used(dir: &Path) -> bool {
    Folder::ids(dir).next().is_some()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn nonce(number: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&number.to_be_bytes());
    Nonce::assume_unique_for_key(n)
}

/// One encrypted file: its own key, made from the folder's and its salt.
struct Sealed {
    key: LessSafeKey,
    head: [u8; HEAD],
}

impl Sealed {
    fn new(folder: &[u8; 32], head: [u8; HEAD]) -> Self {
        let mut own = [0u8; 32];
        Salt::new(HKDF_SHA256, &head[4..20])
            .extract(folder)
            .expand(&[b"private folder"], HKDF_SHA256)
            .and_then(|k| k.fill(&mut own))
            .expect("32 bytes are what SHA-256 gives");
        let key = UnboundKey::new(&AES_256_GCM, &own).expect("the key has the right length");
        Self {
            key: LessSafeKey::new(key),
            head,
        }
    }

    /// The head is bound in: pieces of another file, or of one with another length, don't fit.
    fn seal(&self, number: u64, data: &mut Vec<u8>) {
        self.key
            .seal_in_place_append_tag(nonce(number), Aad::from(self.head), data)
            .expect("a piece is never too long");
    }

    fn open<'a>(&self, number: u64, data: &'a mut [u8]) -> Result<&'a mut [u8], String> {
        self.key
            .open_in_place(nonce(number), Aad::from(self.head), data)
            .map_err(|_| DAMAGED.to_string())
    }
}

/// Reads an encrypted file from any place.
pub struct Reader {
    file: File,
    sealed: Sealed,
    size: u64,
    start: u64,
    about: About,
    /// The piece that was read last.
    piece: Vec<u8>,
    number: Option<u64>,
}

impl Reader {
    fn new(key: &[u8; 32], path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(say)?;
        let mut head = [0u8; HEAD];
        file.read_exact(&mut head).map_err(|_| DAMAGED)?;
        let size = u64::from_be_bytes(head[20..28].try_into().expect("eight bytes"));
        let long = u32::from_be_bytes(head[28..32].try_into().expect("four bytes")) as usize;
        if &head[..4] != MAGIC || long > 1 << 20 {
            return Err(DAMAGED.into());
        }
        let sealed = Sealed::new(key, head);
        let mut about = vec![0u8; long + TAG];
        file.read_exact(&mut about).map_err(|_| DAMAGED)?;
        let about = sealed.open(ABOUT, &mut about)?;
        Ok(Self {
            about: serde_json::from_slice(about).map_err(|_| DAMAGED)?,
            file,
            sealed,
            size,
            start: (HEAD + long + TAG) as u64,
            piece: Vec::new(),
            number: None,
        })
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    /// Bytes from `at` on: at most the rest of a piece. 0: the end.
    pub fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, String> {
        if at >= self.size || out.is_empty() {
            return Ok(0);
        }
        let number = at / PIECE as u64;
        if self.number != Some(number) {
            self.number = None;
            let from = number * PIECE as u64;
            let long = (self.size - from).min(PIECE as u64) as usize;
            self.piece.resize(long + TAG, 0);
            let place = self.start + number * (PIECE + TAG) as u64;
            self.file.seek(SeekFrom::Start(place)).map_err(say)?;
            self.file.read_exact(&mut self.piece).map_err(|_| DAMAGED)?;
            self.sealed.open(number, &mut self.piece)?;
            self.piece.truncate(long);
            self.number = Some(number);
        }
        let from = (at % PIECE as u64) as usize;
        let n = out.len().min(self.piece.len() - from);
        out[..n].copy_from_slice(&self.piece[from..from + n]);
        Ok(n)
    }
}

/// Fills `buf` as far as there is something. Less than full: that was the end.
fn fill(from: &mut impl Read, buf: &mut [u8]) -> Result<usize, String> {
    let mut n = 0;
    while n < buf.len() {
        match from.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(say(e)),
        }
    }
    Ok(n)
}

/// Removes what was begun, unless it was finished.
struct Begun(Option<PathBuf>);
impl Drop for Begun {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl Folder {
    /// Opens the folder with its key from the secure store; the first time, one is made.
    pub fn unlock(dir: PathBuf) -> Result<Self, String> {
        let stored = vault::secrets::get(KEY)?;
        let key = match stored.as_deref().map(unhex) {
            Some(Some(key)) => key,
            Some(None) => return Err("The key of the private folder is damaged.".into()),
            None => {
                // A new key would never open what an old one locked: better say so.
                if used(&dir) {
                    return Err("The key of the private folder is missing from this computer's password store, so its files can't be opened.".into());
                }
                let key = random::<32>()?;
                vault::secrets::set(KEY, &hex(&key))?;
                if vault::secrets::get(KEY)?.as_deref() != Some(hex(&key).as_str()) {
                    return Err("This computer's password store doesn't keep the key.".into());
                }
                key
            }
        };
        Self::with_key(dir, key)
    }

    fn with_key(dir: PathBuf, key: [u8; 32]) -> Result<Self, String> {
        std::fs::create_dir_all(&dir).map_err(say)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        Ok(Self { dir, key })
    }

    fn ids(dir: &Path) -> impl Iterator<Item = String> + use<> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let id = p.file_stem()?.to_str()?.to_string();
                (p.extension()? == ENDING && Self::right(&id)).then_some(id)
            })
    }

    fn right(id: &str) -> bool {
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        if !Self::right(id) {
            return Err("There is no such file.".into());
        }
        Ok(self.dir.join(format!("{id}.{ENDING}")))
    }

    /// Everything in it, the newest first, and how many files can't be read.
    pub fn list(&self) -> (Vec<Item>, usize) {
        let mut items = Vec::new();
        let mut damaged = 0;
        for id in Self::ids(&self.dir) {
            match self.read(&id) {
                Ok(r) => items.push(Item {
                    id,
                    size: r.size,
                    about: r.about,
                }),
                Err(_) => damaged += 1,
            }
        }
        items.sort_by(|a, b| (b.about.when, &a.about.name).cmp(&(a.about.when, &b.about.name)));
        (items, damaged)
    }

    pub fn read(&self, id: &str) -> Result<Reader, String> {
        Reader::new(&self.key, &self.path(id)?)
    }

    /// Moves a file in. The original goes only after the copy in here was read back and is the
    /// same. `Ok(false)`: it is in here, but the original could not be deleted.
    pub fn take(&self, from: &Path, about: &About) -> Result<bool, String> {
        // Of a link, the file itself: it must not stay behind where the link pointed.
        let from = &std::fs::canonicalize(from).map_err(say)?;
        let mut source = File::open(from).map_err(say)?;
        let meta = source.metadata().map_err(say)?;
        if !meta.is_file() {
            return Err("That is not a file.".into());
        }
        let size = meta.len();
        let mut text = serde_json::to_vec(about).map_err(|e| e.to_string())?;
        let mut head = [0u8; HEAD];
        head[..4].copy_from_slice(MAGIC);
        head[4..20].copy_from_slice(&random::<16>()?);
        head[20..28].copy_from_slice(&size.to_be_bytes());
        head[28..32].copy_from_slice(&(text.len() as u32).to_be_bytes());
        let sealed = Sealed::new(&self.key, head);
        sealed.seal(ABOUT, &mut text);

        let id = hex(&random::<16>()?);
        let whole = self.path(&id)?;
        let part = self.dir.join(format!("{id}.part"));
        let mut begun = Begun(Some(part.clone()));
        let mut to = std::io::BufWriter::new(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(say)?,
        );
        to.write_all(&head).map_err(say)?;
        to.write_all(&text).map_err(say)?;
        let mut sum = Context::new(&SHA256);
        let mut buf = vec![0u8; PIECE];
        let mut done = 0u64;
        for number in 0.. {
            let n = fill(&mut source, &mut buf)?;
            if n == 0 {
                break;
            }
            sum.update(&buf[..n]);
            let mut piece = buf[..n].to_vec();
            sealed.seal(number, &mut piece);
            to.write_all(&piece).map_err(say)?;
            done += n as u64;
            if n < PIECE {
                break;
            }
        }
        if done != size {
            return Err("The file changed while it was being moved. It stays where it was.".into());
        }
        let file = to.into_inner().map_err(|e| e.to_string())?;
        file.sync_all().map_err(say)?;
        drop(file);

        // Read back from the disk, as it will be read later.
        let mut back = Reader::new(&self.key, &part)?;
        let mut check = Context::new(&SHA256);
        let mut at = 0;
        loop {
            let n = back.read_at(at, &mut buf)?;
            if n == 0 {
                break;
            }
            check.update(&buf[..n]);
            at += n as u64;
        }
        if at != size || check.finish().as_ref() != sum.finish().as_ref() {
            return Err("The copy is not the same. The file stays where it was.".into());
        }
        std::fs::rename(&part, &whole).map_err(say)?;
        begun.0 = None;
        #[cfg(unix)]
        if let Ok(d) = File::open(&self.dir) {
            let _ = d.sync_all();
        }
        drop(source);
        Ok(std::fs::remove_file(from).is_ok())
    }

    /// Puts a file back among the ordinary ones, in `dir`, under its name or one like it.
    pub fn give_back(&self, id: &str, dir: &Path) -> Result<(PathBuf, About), String> {
        let mut from = self.read(id)?;
        std::fs::create_dir_all(dir).map_err(say)?;
        let part = segdl::unique_path(dir, &format!("{}.part", from.about.name));
        let mut begun = Begun(Some(part.clone()));
        let mut to = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(say)?;
        let mut buf = vec![0u8; PIECE];
        let mut at = 0;
        loop {
            let n = from.read_at(at, &mut buf)?;
            if n == 0 {
                break;
            }
            to.write_all(&buf[..n]).map_err(say)?;
            at += n as u64;
        }
        to.sync_all().map_err(say)?;
        drop(to);
        let path = segdl::unique_path(dir, &from.about.name);
        std::fs::rename(&part, &path).map_err(say)?;
        begun.0 = None;
        let about = std::mem::take(&mut from.about);
        drop(from);
        std::fs::remove_file(self.path(id)?).map_err(say)?;
        Ok((path, about))
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(id)?).map_err(say)
    }
}

/// Moves a file from elsewhere into `dir`. On another disk it is copied, compared and only then
/// deleted there. `false`: the original could not be deleted.
pub fn move_into(from: &Path, dir: &Path) -> Result<(PathBuf, bool), String> {
    let name = from
        .file_name()
        .ok_or("That is not a file.")?
        .to_string_lossy();
    if !from.is_file() {
        return Err("That is not a file.".into());
    }
    // A moved link would point nowhere: the file itself is moved, under the name that was chosen.
    let real = std::fs::canonicalize(from).map_err(say)?;
    std::fs::create_dir_all(dir).map_err(say)?;
    let same = |a: &Path, b: &Path| matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b);
    if from.parent().is_some_and(|p| same(p, dir)) {
        return Ok((from.to_path_buf(), true));
    }
    let from = real.as_path();
    let to = segdl::unique_path(dir, &name);
    if std::fs::rename(from, &to).is_ok() {
        return Ok((to, true));
    }
    let part = segdl::unique_path(dir, &format!("{name}.part"));
    let mut begun = Begun(Some(part.clone()));
    let sum = |path: &Path, mut copy: Option<&mut File>| -> Result<_, String> {
        let mut file = File::open(path).map_err(say)?;
        let mut sum = Context::new(&SHA256);
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = fill(&mut file, &mut buf)?;
            if n == 0 {
                return Ok(sum.finish());
            }
            sum.update(&buf[..n]);
            if let Some(c) = copy.as_mut() {
                c.write_all(&buf[..n]).map_err(say)?;
            }
        }
    };
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .map_err(say)?;
    let was = sum(from, Some(&mut out))?;
    out.sync_all().map_err(say)?;
    drop(out);
    if sum(&part, None)?.as_ref() != was.as_ref() {
        return Err("The copy is not the same. The file stays where it was.".into());
    }
    std::fs::rename(&part, &to).map_err(say)?;
    begun.0 = None;
    Ok((to, std::fs::remove_file(from).is_ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("private-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        dir
    }

    fn about(name: &str) -> About {
        About {
            name: name.into(),
            url: "https://example.com/a".into(),
            when: 7,
        }
    }

    #[test]
    fn a_file_goes_in_and_comes_out_the_same() {
        let dir = place("round");
        let folder = Folder::with_key(dir.join("in"), [7; 32]).unwrap();
        for size in [0, 1, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE + 77] {
            let data: Vec<u8> = (0..size).map(|i| (i * 31 % 251) as u8).collect();
            let from = dir.join("film.mp4");
            std::fs::write(&from, &data).unwrap();
            assert_eq!(folder.take(&from, &about("film.mp4")), Ok(true));
            assert!(!from.exists());
            let (items, damaged) = folder.list();
            assert_eq!((items.len(), damaged), (1, 0));
            assert_eq!(
                (items[0].size, &items[0].about),
                (size as u64, &about("film.mp4"))
            );
            // From the middle, across a border between two pieces.
            let mut r = folder.read(&items[0].id).unwrap();
            let mut some = [0u8; 100];
            let at = size.saturating_sub(120);
            let n = r.read_at(at as u64, &mut some).unwrap();
            assert_eq!(some[..n], data[at..at + n]);
            assert_eq!(r.read_at(size as u64, &mut some), Ok(0));
            let (back, what) = folder.give_back(&items[0].id, &dir.join("out")).unwrap();
            assert_eq!(
                (std::fs::read(&back).unwrap(), what),
                (data, about("film.mp4"))
            );
            assert!(folder.list().0.is_empty());
            std::fs::remove_file(back).unwrap();
        }
        // Nothing half done is left anywhere.
        assert_eq!(std::fs::read_dir(dir.join("in")).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(dir.join("out")).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_can_be_read_or_changed_without_the_key() {
        let dir = place("key");
        let folder = Folder::with_key(dir.join("in"), [7; 32]).unwrap();
        let from = dir.join("secret name.txt");
        std::fs::write(&from, b"secret words".repeat(20_000)).unwrap();
        folder.take(&from, &about("secret name.txt")).unwrap();
        let id = folder.list().0[0].id.clone();
        let file = dir.join("in").join(format!("{id}.private"));
        let raw = std::fs::read(&file).unwrap();
        let has = |w: &[u8]| raw.windows(w.len()).any(|x| x == w);
        assert!(!has(b"secret") && !has(b"example.com"));
        let other = Folder::with_key(dir.join("in"), [8; 32]).unwrap();
        assert_eq!((other.list().0.len(), other.list().1), (0, 1));
        // A changed byte, a piece cut off and two pieces swapped are all noticed.
        let end = |raw: &[u8]| {
            std::fs::write(&file, raw).unwrap();
            let mut r = folder.read(&id)?;
            let (mut at, mut buf) = (0, vec![0; PIECE]);
            while at < r.size() {
                at += r.read_at(at, &mut buf)? as u64;
            }
            Ok::<_, String>(())
        };
        assert_eq!(end(&raw), Ok(()));
        let mut bad = raw.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(end(&bad).is_err());
        assert!(end(&raw[..raw.len() - PIECE]).is_err());
        let start = raw.len() - (20_000 * 12 % PIECE + TAG) - 3 * (PIECE + TAG);
        let mut bad = raw.clone();
        let (a, b) = bad[start..].split_at_mut(PIECE + TAG);
        a.swap_with_slice(&mut b[..PIECE + TAG]);
        assert!(end(&bad).is_err());
        // Such a file is not put back half, and it stays.
        assert!(folder.give_back(&id, &dir.join("out")).is_err());
        assert!(file.exists());
        assert_eq!(std::fs::read_dir(dir.join("out")).unwrap().count(), 0);
        assert!(folder.read("../../x").is_err() && folder.delete("").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_moved_into_downloads_replaces_nothing() {
        let dir = place("move");
        std::fs::write(dir.join("a.mp4"), "new").unwrap();
        std::fs::write(dir.join("out/a.mp4"), "old").unwrap();
        let (to, gone) = move_into(&dir.join("a.mp4"), &dir.join("out")).unwrap();
        assert!(gone && !dir.join("a.mp4").exists());
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert_eq!(std::fs::read(dir.join("out/a.mp4")).unwrap(), b"old");
        // What is there already stays as it is.
        assert_eq!(
            move_into(&to, &dir.join("out")).unwrap(),
            (to.clone(), true)
        );
        assert!(to.exists());
        assert!(move_into(&dir.join("out"), &dir).is_err());
        assert!(move_into(&dir.join("nothing"), &dir).is_err());
        // A link: the file it points to is moved, and nothing of it stays there.
        #[cfg(unix)]
        {
            let real = dir.join("real.mp4");
            let link = dir.join("link.mp4");
            std::fs::write(&real, "film").unwrap();
            std::os::unix::fs::symlink(&real, &link).unwrap();
            let (to, gone) = move_into(&link, &dir.join("out")).unwrap();
            assert!(gone && !real.exists());
            assert_eq!(to.file_name().unwrap(), "link.mp4");
            assert!(!to.is_symlink() && std::fs::read(&to).unwrap() == b"film");
            std::fs::remove_file(&link).unwrap();
            std::fs::write(&real, "film").unwrap();
            std::os::unix::fs::symlink(&real, &link).unwrap();
            let folder = Folder::with_key(dir.join("in"), [7; 32]).unwrap();
            assert_eq!(folder.take(&link, &about("link.mp4")), Ok(true));
            assert!(!real.exists() && folder.list().0.len() == 1);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
