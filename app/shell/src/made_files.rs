//! Files our own pages make (the Pictures and PDF pages, Q-29, Q-30). They come over the bridge in
//! parts and are written to the downloads folder under a new name; nothing is ever replaced.

use base64::Engine as _;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What these pages can make. Nothing that runs.
const ENDINGS: [&str; 5] = ["jpg", "png", "webp", "pdf", "zip"];
/// Largest file taken: the disk is not to be filled by a page gone wrong.
const MOST: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug)]
struct Coming {
    file: File,
    part: PathBuf,
    name: String,
    bytes: u64,
}

#[derive(Debug, Default)]
pub struct MadeFiles(HashMap<u32, Coming>);

impl MadeFiles {
    /// Takes one part. `Ok(Some(path))`: that was the last one and the file is there.
    pub fn part(
        &mut self,
        dir: &Path,
        id: u32,
        name: &str,
        first: bool,
        last: bool,
        data: &str,
    ) -> Result<Option<PathBuf>, String> {
        let done = self.take(dir, id, name, first, last, data);
        if done.is_err()
            && let Some(c) = self.0.remove(&id)
        {
            let _ = std::fs::remove_file(c.part);
        }
        done
    }

    fn take(
        &mut self,
        dir: &Path,
        id: u32,
        name: &str,
        first: bool,
        last: bool,
        data: &str,
    ) -> Result<Option<PathBuf>, String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "Not saved: the file arrived damaged.")?;
        let failed = |e: std::io::Error| format!("Not saved: {e}");
        if first {
            let ending = Path::new(name).extension().and_then(|e| e.to_str());
            if !ending.is_some_and(|e| ENDINGS.contains(&e)) {
                return Err("Not saved: this kind of file is not made here.".into());
            }
            if let Some(old) = self.0.remove(&id) {
                let _ = std::fs::remove_file(old.part);
            }
            std::fs::create_dir_all(dir).map_err(failed)?;
            let part = segdl::unique_path(dir, &format!("{name}.part"));
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(failed)?;
            let name = name.to_string();
            self.0.insert(
                id,
                Coming {
                    file,
                    part,
                    name,
                    bytes: 0,
                },
            );
        }
        // A part of a file that failed before: it was already said.
        let Some(c) = self.0.get_mut(&id) else {
            return Ok(None);
        };
        c.bytes += bytes.len() as u64;
        if c.bytes > MOST {
            return Err("Not saved: the file is too large.".into());
        }
        c.file.write_all(&bytes).map_err(failed)?;
        if !last {
            return Ok(None);
        }
        c.file.sync_all().map_err(failed)?;
        let path = segdl::unique_path(dir, &c.name);
        std::fs::rename(&c.part, &path).map_err(failed)?;
        self.0.remove(&id);
        Ok(Some(path))
    }
}

/// The page of ours that can work on this file.
pub fn page_for(path: &Path) -> Option<&'static str> {
    let ending = path.extension()?.to_str()?.to_ascii_lowercase();
    match ending.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "bmp" | "svg" => Some("pictures"),
        "pdf" => Some("pdf"),
        _ => None,
    }
}

/// An address our UI can read `path` from, once.
pub fn give(path: PathBuf) -> Option<String> {
    use ring::rand::SecureRandom;
    let mut name = [0u8; 16];
    ring::rand::SystemRandom::new().fill(&mut name).ok()?;
    let name: String = name.iter().map(|b| format!("{b:02x}")).collect();
    Some(engine_cef::ui_scheme::give(&name, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_in_parts_and_replaces_nothing() {
        let dir = std::env::temp_dir().join(format!("made-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), "old").unwrap();
        let b64 = |t: &str| base64::engine::general_purpose::STANDARD.encode(t);
        let mut m = MadeFiles::default();
        assert_eq!(
            m.part(&dir, 1, "a.jpg", true, false, &b64("one ")),
            Ok(None)
        );
        assert_eq!(m.part(&dir, 2, "b.png", true, false, &b64("x")), Ok(None));
        let path = m
            .part(&dir, 1, "a.jpg", false, true, &b64("two"))
            .unwrap()
            .unwrap();
        assert_eq!(path, dir.join("a (1).jpg"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one two");
        assert_eq!(std::fs::read_to_string(dir.join("a.jpg")).unwrap(), "old");
        // damaged on the way: nothing is left behind, and later parts are ignored
        assert!(m.part(&dir, 2, "b.png", false, false, "%%").is_err());
        assert_eq!(m.part(&dir, 2, "b.png", false, true, &b64("y")), Ok(None));
        // nothing that runs, and no way out of the folder
        assert!(m.part(&dir, 3, "a.exe", true, true, &b64("x")).is_err());
        assert!(m.part(&dir, 3, "a", true, true, &b64("x")).is_err());
        let path = m
            .part(&dir, 4, "../../c.png", true, true, &b64("x"))
            .unwrap()
            .unwrap();
        assert_eq!(path.parent(), Some(dir.as_path()));
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left.len(), 3, "{left:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
