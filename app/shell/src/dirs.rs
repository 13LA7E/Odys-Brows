//! Where our files live (L-11). Windows keeps everything in one folder. Linux follows the XDG base
//! directories: settings in the config folder, browsing data in the data folder, and what can be
//! fetched again in the cache folder. `--profile-dir=` puts all three in the given folder.

use crate::brand;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone, Copy)]
enum Kind {
    Config,
    Data,
    Cache,
}

/// Puts all of our files in one folder (`--profile-dir=`, self-tests).
pub fn set_override(dir: PathBuf) {
    let _ = OVERRIDE.set(dir);
}

/// Settings: `settings.json` and `ai.json`.
pub fn config() -> PathBuf {
    current(Kind::Config)
}

/// Browsing data, saved logins, open tabs and Chromium's profile.
pub fn data() -> PathBuf {
    current(Kind::Data)
}

/// Web cache and filter lists: safe to delete at any time.
pub fn cache() -> PathBuf {
    current(Kind::Cache)
}

/// The folder a private window hands to the engine. Its pages write nothing there; it is removed
/// when the window closes.
pub fn private_session() -> PathBuf {
    if let Some(p) = OVERRIDE.get() {
        return p.join("private-session");
    }
    let mut name = cache().into_os_string();
    name.push("-private");
    PathBuf::from(name)
}

fn current(kind: Kind) -> PathBuf {
    if let Some(p) = OVERRIDE.get() {
        return p.clone();
    }
    // Unit tests must never write into the real profile.
    if cfg!(test) {
        return std::env::temp_dir().join(format!(
            "{}-unit-test-{}",
            brand::DATA_DIR,
            std::process::id()
        ));
    }
    resolve(kind, cfg!(windows), |name| std::env::var_os(name))
}

fn resolve(kind: Kind, windows: bool, var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let base = if windows {
        var("LOCALAPPDATA").map(PathBuf::from)
    } else {
        let (name, fallback) = match kind {
            Kind::Config => ("XDG_CONFIG_HOME", ".config"),
            Kind::Data => ("XDG_DATA_HOME", ".local/share"),
            Kind::Cache => ("XDG_CACHE_HOME", ".cache"),
        };
        // The XDG spec says to ignore a value that isn't an absolute path.
        var(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| var("HOME").map(|h| Path::new(&h).join(fallback)))
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join(brand::DATA_DIR)
}

/// Linux builds made before L-11 kept everything in the data folder. Moves the settings and the
/// caches to where they belong. A file already at the new place is never overwritten.
pub fn migrate(config: &Path, data: &Path, cache: &Path) {
    if config != data {
        for name in ["settings.json", "settings.json.bak", "ai.json"] {
            move_file(&data.join(name), &config.join(name));
        }
    }
    if cache != data {
        for name in ["Default/Cache", "Default/Code Cache"] {
            move_cache(&data.join(name), &cache.join(name));
        }
        let lists = data.join("shields");
        for entry in std::fs::read_dir(&lists).into_iter().flatten().flatten() {
            let name = entry.file_name();
            // The downloaded lists are `.txt`; the list of allowed sites stays with the data.
            if Path::new(&name).extension().is_some_and(|e| e == "txt") {
                move_cache(&entry.path(), &cache.join("shields").join(&name));
            }
        }
    }
}

fn move_file(from: &Path, to: &Path) {
    if !from.is_file() || to.exists() {
        return;
    }
    let moved = (|| {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        // Another file system: copy under a temporary name so a half copy is never read.
        let tmp = to.with_extension("moving");
        std::fs::copy(from, &tmp)?;
        std::fs::rename(&tmp, to)?;
        std::fs::remove_file(from)
    })();
    if let Err(e) = moved {
        eprintln!("Couldn't move {} to {}: {e}", from.display(), to.display());
    }
}

/// Caches are only worth keeping when they can be renamed; otherwise they are fetched again.
fn move_cache(from: &Path, to: &Path) {
    if !from.exists() {
        return;
    }
    if let Some(parent) = to.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if to.exists() || std::fs::rename(from, to).is_err() {
        let _ = if from.is_dir() {
            std::fs::remove_dir_all(from)
        } else {
            std::fs::remove_file(from)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        move |name| pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.into())
    }

    #[test]
    #[cfg(unix)]
    fn linux_uses_the_xdg_folders_and_ignores_relative_values() {
        let set = [
            ("HOME", "/home/u"),
            ("XDG_CONFIG_HOME", "/c"),
            ("XDG_DATA_HOME", "relative"),
        ];
        let path = |k| resolve(k, false, env(&set));
        assert_eq!(path(Kind::Config), Path::new("/c").join(brand::DATA_DIR));
        assert_eq!(
            path(Kind::Data),
            Path::new("/home/u/.local/share").join(brand::DATA_DIR)
        );
        assert_eq!(
            path(Kind::Cache),
            Path::new("/home/u/.cache").join(brand::DATA_DIR)
        );
    }

    #[test]
    fn windows_keeps_one_folder() {
        let set = [("LOCALAPPDATA", "local"), ("XDG_CONFIG_HOME", "/c")];
        for kind in [Kind::Config, Kind::Data, Kind::Cache] {
            assert_eq!(
                resolve(kind, true, env(&set)),
                Path::new("local").join(brand::DATA_DIR)
            );
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dirs-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn old_files_move_and_nothing_newer_is_overwritten() {
        let root = scratch("move");
        let (config, data, cache) = (root.join("config"), root.join("data"), root.join("cache"));
        write(&data.join("settings.json"), "old settings");
        write(&data.join("ai.json"), "old ai");
        write(&config.join("ai.json"), "newer ai");
        write(&data.join("history.db"), "history");
        write(&data.join("Default/Cache/entry"), "cached");
        write(&data.join("shields/easylist.txt"), "list");
        write(&data.join("shields/shields_allowlist.json"), "mine");

        migrate(&config, &data, &cache);
        migrate(&config, &data, &cache); // a second start changes nothing

        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        assert_eq!(read(config.join("settings.json")), "old settings");
        assert!(!data.join("settings.json").exists());
        assert_eq!(read(config.join("ai.json")), "newer ai");
        assert_eq!(read(data.join("ai.json")), "old ai");
        assert_eq!(read(data.join("history.db")), "history");
        assert_eq!(read(cache.join("Default/Cache/entry")), "cached");
        assert!(!data.join("Default/Cache").exists());
        assert_eq!(read(cache.join("shields/easylist.txt")), "list");
        assert_eq!(read(data.join("shields/shields_allowlist.json")), "mine");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_folder_for_everything_is_left_alone() {
        let root = scratch("same");
        write(&root.join("settings.json"), "s");
        write(&root.join("Default/Cache/entry"), "c");
        migrate(&root, &root, &root);
        assert!(root.join("settings.json").exists());
        assert!(root.join("Default/Cache/entry").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
