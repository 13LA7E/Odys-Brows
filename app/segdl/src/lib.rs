//! Our own downloader for large files: several connections (`fetch`), and file names.
//!
//! When the engine starts a download, we ask the server whether it gives parts of the file. If it
//! does and the file is big enough, we fetch it into `<name>.odypart` and rename that at the end.
//! Cancelling deletes it. After a broken line or a restart it stays, together with a note of what
//! is missing, so that the download can go on.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod fetch;
pub use fetch::*;

/// Same spelling the UI uses to match a download to its path.
pub fn path_key(p: &str) -> String {
    p.replace('\\', "/").to_lowercase()
}

/// Key for matching a download by address.
pub fn url_key(u: &str) -> String {
    format!(
        "url:{}",
        reqwest::Url::parse(u)
            .map(|x| x.to_string())
            .unwrap_or_else(|_| u.to_string())
    )
}

pub fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".odypart");
    PathBuf::from(s)
}

/// Sanitize filename: avoid Windows reserved names, invalid characters, and empty names (EDGE_CASES §5).
pub fn sanitize_filename(name: &str) -> String {
    let mut cleaned = String::new();
    for c in name.chars() {
        if "<>:\"/\\|?*".contains(c) || c.is_control() {
            cleaned.push('_');
        } else {
            cleaned.push(c);
        }
    }
    let trimmed = cleaned.trim().trim_end_matches('.').to_string();
    let stem = Path::new(&trimmed)
        .file_stem()
        .map(|s| s.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        format!("_{trimmed}")
    } else if trimmed.is_empty() {
        "download".to_string()
    } else {
        trimmed
    }
}

/// Find a unique file path in `dir` avoiding collisions, e.g. `file (1).ext` (EDGE_CASES §5).
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let safe_name = sanitize_filename(name);
    let first = dir.join(&safe_name);
    // Neither a file, nor one that is still being fetched.
    let free = |p: &Path| !p.exists() && !part_path(p).exists();
    if free(&first) {
        return first;
    }
    let p = Path::new(&safe_name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".into());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..10000 {
        let candidate = dir.join(format!("{stem} ({i}){ext}"));
        if free(&candidate) {
            return candidate;
        }
    }
    first
}

/// The folder chosen in Settings, and whether files go into a folder for their kind.
static FOLDER: Mutex<(Option<PathBuf>, bool)> = Mutex::new((None, false));

pub fn set_folder(chosen: Option<PathBuf>, sorted: bool) {
    *FOLDER.lock().unwrap() = (chosen, sorted);
}

/// The folder for this kind of file, if it is one of the common kinds.
fn kind_folder(name: &str) -> Option<&'static str> {
    let ending = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ending.as_str() {
        "jpg" | "jpeg" | "jfif" | "png" | "webp" | "gif" | "avif" | "bmp" | "svg" | "heic"
        | "tif" | "tiff" | "ico" | "psd" => "Pictures",
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "wmv" | "mpg" | "mpeg" | "ts" => "Videos",
        "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "wma" => "Music",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "ods" | "csv"
        | "ppt" | "pptx" | "odp" | "epub" => "Documents",
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "tgz" => "Archives",
        "exe" | "msi" | "msix" | "deb" | "rpm" | "appimage" | "flatpak" | "iso" | "img" | "apk"
        | "dmg" => "Programs",
        _ => return None,
    })
}

/// Where a download with this name goes: a free name in the right folder.
pub fn place_for(name: &str) -> PathBuf {
    let dir = default_download_dir();
    let kind = kind_folder(name).filter(|_| FOLDER.lock().unwrap().1);
    let sorted = kind.map(|k| dir.join(k));
    let dir = match sorted {
        Some(s) if std::fs::create_dir_all(&s).is_ok() => s,
        _ => dir,
    };
    unique_path(&dir, name)
}

/// The folder for downloads: the chosen one while it is there, else the system's.
pub fn default_download_dir() -> PathBuf {
    let chosen = FOLDER.lock().unwrap().0.clone();
    chosen.filter(|d| d.is_dir()).unwrap_or_else(system_folder)
}

fn system_folder() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Downloads"))
            .unwrap_or_else(std::env::temp_dir)
    } else {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        std::env::var_os("XDG_DOWNLOAD_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                // Where the desktop keeps the folder's (possibly translated) name.
                let home = home.as_deref()?;
                let config = std::env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .unwrap_or_else(|| home.join(".config"));
                let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
                user_dirs_download(&text, home)
            })
            .or_else(|| home.as_deref().map(|h| h.join("Downloads")))
            .unwrap_or_else(std::env::temp_dir)
    }
}

/// The download folder named in `user-dirs.dirs`: lines like `XDG_DOWNLOAD_DIR="$HOME/Downloads"`,
/// absolute or relative to home, with backslash escapes. Home itself means "none".
fn user_dirs_download(text: &str, home: &Path) -> Option<PathBuf> {
    let value = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))
        .next_back()?
        .strip_prefix('"')?
        .strip_suffix('"')?;
    let (base, rest) = match value.strip_prefix("$HOME") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            (home.to_path_buf(), rest.trim_start_matches('/'))
        }
        _ => (PathBuf::new(), value),
    };
    let mut plain = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        plain.push(if c == '\\' { chars.next()? } else { c });
    }
    let path = if plain.is_empty() {
        base
    } else {
        base.join(plain)
    };
    (path.is_absolute() && path != home).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn download_folder_is_read_from_user_dirs() {
        let home = Path::new("/home/u");
        let read = |t: &str| user_dirs_download(t, home);
        assert_eq!(
            read(
                "# comment\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n"
            ),
            Some(home.join("Téléchargements"))
        );
        assert_eq!(
            read("XDG_DOWNLOAD_DIR=\"/mnt/big disk/dl\"\n"),
            Some(PathBuf::from("/mnt/big disk/dl"))
        );
        assert_eq!(
            read("XDG_DOWNLOAD_DIR=\"$HOME/a \\\"b\\\"\"\n"),
            Some(home.join("a \"b\""))
        );
        // Turned off (home itself), relative, unquoted or missing: not used.
        for bad in [
            "XDG_DOWNLOAD_DIR=\"$HOME/\"",
            "XDG_DOWNLOAD_DIR=\"$HOME\"",
            "XDG_DOWNLOAD_DIR=\"Downloads\"",
            "XDG_DOWNLOAD_DIR=\"$HOMEX/dl\"",
            "XDG_DOWNLOAD_DIR=$HOME/Downloads",
            "",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn files_go_to_the_chosen_folder_and_the_one_for_their_kind() {
        let dir = std::env::temp_dir().join(format!("segdl-folder-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        set_folder(Some(dir.clone()), true);
        assert_eq!(place_for("a.JPG"), dir.join("Pictures").join("a.JPG"));
        assert_eq!(place_for("notes"), dir.join("notes"));
        std::fs::write(dir.join("Archives"), "a file is in the way").unwrap();
        assert_eq!(place_for("b.zip"), dir.join("b.zip"));
        set_folder(Some(dir.clone()), false);
        assert_eq!(place_for("a.JPG"), dir.join("a.JPG"));
        std::fs::remove_dir_all(&dir).unwrap();
        // A stick that was pulled out: the system's folder.
        assert_eq!(default_download_dir(), system_folder());
        set_folder(None, false);
    }

    #[test]
    fn part_path_generation() {
        let p = Path::new("C:/Downloads/video.mp4");
        assert_eq!(
            part_path(p),
            PathBuf::from("C:/Downloads/video.mp4.odypart")
        );
    }

    #[test]
    fn path_and_url_keys() {
        assert_eq!(
            path_key("C:\\Users\\User\\Downloads\\File.PDF"),
            "c:/users/user/downloads/file.pdf"
        );
        assert_eq!(
            url_key("https://example.com/file.zip?token=123"),
            "url:https://example.com/file.zip?token=123"
        );
    }

    #[test]
    fn sanitize_and_unique_paths() {
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("nul"), "_nul");
        assert_eq!(
            sanitize_filename("hello:world/foo?bar.pdf"),
            "hello_world_foo_bar.pdf"
        );
        assert_eq!(sanitize_filename("   "), "download");

        let tmp = std::env::temp_dir().join(format!("segdl_unique_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let f1 = unique_path(&tmp, "test.txt");
        assert_eq!(f1, tmp.join("test.txt"));
        std::fs::write(&f1, "1").unwrap();

        let f2 = unique_path(&tmp, "test.txt");
        assert_eq!(f2, tmp.join("test (1).txt"));
        std::fs::write(&f2, "2").unwrap();

        let f3 = unique_path(&tmp, "test.txt");
        assert_eq!(f3, tmp.join("test (2).txt"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
