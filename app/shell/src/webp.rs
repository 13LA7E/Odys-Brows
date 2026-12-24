//! WebP and AVIF pictures become JPG after the download, or PNG when they are see-through (Q-31).
//! The picture is untrusted, so it is decoded in a sealed frame of our UI (`ui/turnpicture.js`),
//! not here: this file only tells what a file is and puts the new one in its place.

use std::io::Read;
use std::path::{Path, PathBuf};

/// Larger files are left as they are: the picture goes through memory as a whole.
const MOST: u64 = 60 * 1024 * 1024;

/// Whether these first bytes are of a still WebP or AVIF picture. A moving one would lose that.
fn still(head: &[u8]) -> bool {
    if head.len() >= 21 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        let moving = &head[12..16] == b"VP8X" && head[20] & 0x02 != 0;
        return !moving;
    }
    head.len() >= 12 && &head[4..12] == b"ftypavif"
}

/// Whether this download is to be turned. The content decides, sites name WebP pictures ".jpg" too.
/// What a page made itself (`blob:`) was wanted that way.
pub fn wanted(url: &str, path: &Path) -> bool {
    let named = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["webp", "avif", "jpg", "jpeg", "jfif", "png"].contains(&e.to_ascii_lowercase().as_str())
    });
    if !named || url.starts_with("blob:") {
        return false;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let small = file.metadata().is_ok_and(|m| m.len() <= MOST);
    let mut head = Vec::new();
    small && file.take(32).read_to_end(&mut head).is_ok() && still(&head)
}

/// `made` takes the place of `old`: its name with the new ending, unless another file has that.
pub fn replace(old: &Path, made: PathBuf) -> PathBuf {
    let ending = made.extension().unwrap_or_default();
    let name = old.with_extension(ending);
    if std::fs::remove_file(old).is_err() || name == made || name.exists() {
        return made;
    }
    match std::fs::rename(&made, &name) {
        Ok(()) => name,
        Err(_) => made,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webp(kind: &[u8; 4], flags: u8) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(&[10, 0, 0, 0, flags, 0, 0, 0]);
        b
    }

    #[test]
    fn knows_still_pictures_by_their_content() {
        assert!(
            still(&webp(b"VP8 ", 0x02)) && still(&webp(b"VP8L", 0)) && still(&webp(b"VP8X", 0x10))
        );
        assert!(!still(&webp(b"VP8X", 0x12)), "a moving one stays");
        assert!(still(b"\0\0\0\x20ftypavif\0\0\0\0") && !still(b"\0\0\0\x20ftypavis\0\0\0\0"));
        assert!(!still(b"\xff\xd8\xff\xe0 a real JPG file") && !still(b"RIFF") && !still(b""));

        let dir = std::env::temp_dir().join(format!("webp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.webp", "b.jpg", "c.txt"] {
            std::fs::write(dir.join(name), webp(b"VP8 ", 0)).unwrap();
        }
        let at = |n: &str| wanted("https://example.org/x", &dir.join(n));
        assert!(at("a.webp") && at("b.jpg") && !at("c.txt") && !at("none.webp"));
        assert!(!wanted("blob:https://example.org/1", &dir.join("a.webp")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_new_picture_takes_the_name_and_replaces_nothing_else() {
        let dir = std::env::temp_dir().join(format!("webp-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |n: &str, t: &str| {
            std::fs::write(dir.join(n), t).unwrap();
            dir.join(n)
        };
        // named .jpg although it is a WebP picture
        let made = replace(&put("a.jpg", "old"), put("a (1).jpg", "new"));
        assert_eq!(
            (made.clone(), std::fs::read_to_string(&made).unwrap()),
            (dir.join("a.jpg"), "new".into())
        );
        // another picture has the name already
        put("b.jpg", "other");
        let made = replace(&put("b.webp", "old"), put("b (1).jpg", "new"));
        assert_eq!(made, dir.join("b (1).jpg"));
        assert_eq!(std::fs::read_to_string(dir.join("b.jpg")).unwrap(), "other");
        assert!(!dir.join("b.webp").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
