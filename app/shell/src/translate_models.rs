//! Mozilla's offline translation models (Q-09b): which there are, and getting them. The list is
//! part of the program, with the SHA-256 of every file (`tools/update_translation_models.py`), so
//! nothing else is ever loaded, whatever the server sends. Only the language pair is visible to
//! Mozilla's server, never the page or its text.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

const CDN: &str =
    "https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/";

/// Kind (as the engine calls it), SHA-256, size, name on the server.
#[derive(Clone, Debug, Deserialize)]
pub struct File(pub String, pub String, pub u64, pub String);

#[derive(Clone, Debug, Deserialize)]
pub struct Model {
    pub from: String,
    pub to: String,
    pub files: Vec<File>,
}

static LIST: LazyLock<Vec<Model>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("translate_models.json")).expect("checked by a test")
});

/// The models that lead from one language to the other: one, or two by way of English.
pub fn way(from: &str, to: &str) -> Option<Vec<&'static Model>> {
    let one = |a: &str, b: &str| LIST.iter().find(|m| m.from == a && m.to == b);
    if from == to {
        return None;
    }
    if let Some(direct) = one(from, to) {
        return Some(vec![direct]);
    }
    Some(vec![one(from, "en")?, one("en", to)?])
}

/// Where they are kept.
pub fn folder() -> PathBuf {
    crate::dirs::cache().join("translation-models")
}

/// Files whose content was checked since the browser started.
static CHECKED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
/// Two tabs that need the same file: one after the other.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn is_whole(path: &Path, file: &File) -> bool {
    if CHECKED.lock().unwrap().contains(&file.1) {
        return path.is_file();
    }
    let right = std::fs::metadata(path).is_ok_and(|m| m.len() == file.2)
        && std::fs::read(path).is_ok_and(|data| hex(&Sha256::digest(&data)) == file.1);
    if right {
        CHECKED.lock().unwrap().insert(file.1.clone());
    }
    right
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Forgets that these files were fine: the engine could not read them.
pub fn doubt(models: &[&Model]) {
    let mut checked = CHECKED.lock().unwrap();
    for file in models.iter().flat_map(|m| &m.files) {
        checked.remove(&file.1);
    }
}

/// What still has to be downloaded, in bytes.
pub fn missing(models: &[&Model]) -> u64 {
    let dir = folder();
    models
        .iter()
        .flat_map(|m| &m.files)
        .filter(|f| !is_whole(&dir.join(&f.1), f))
        .map(|f| f.2)
        .sum()
}

/// Downloads what is missing; `got` counts the bytes.
pub async fn fetch(models: &[&Model], got: &AtomicU64) -> Result<(), String> {
    let _turn = ONE_AT_A_TIME.lock().await;
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not save the language: {e}"))?;
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(30))
        .https_only(!cfg!(debug_assertions))
        .user_agent("Constellations")
        .build()
        .map_err(|e| e.to_string())?;
    // A stand-in for Mozilla's server, in debug builds.
    let mut server = CDN.to_string();
    if cfg!(debug_assertions)
        && let Ok(other) = std::env::var("CONSTELLATIONS_TRANSLATION_MODELS")
    {
        server = other;
    }
    for file in models.iter().flat_map(|m| &m.files) {
        let path = dir.join(&file.1);
        if is_whole(&path, file) {
            continue;
        }
        let before = got.load(Ordering::Relaxed);
        let mut last = String::new();
        let mut done = false;
        for attempt in 0..3u64 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_secs(attempt)).await;
                got.store(before, Ordering::Relaxed);
            }
            match download(&client, &format!("{server}{}", file.3), file, &path, got).await {
                Ok(()) => {
                    done = true;
                    break;
                }
                Err(e) => last = e,
            }
        }
        if !done {
            return Err(last);
        }
    }
    Ok(())
}

async fn download(
    client: &reqwest::Client,
    url: &str,
    file: &File,
    path: &Path,
    got: &AtomicU64,
) -> Result<(), String> {
    let offline =
        |_| "Could not reach Mozilla's server for the language. Are you online?".to_string();
    let mut answer = client.get(url).send().await.map_err(offline)?;
    if !answer.status().is_success() {
        return Err(format!(
            "Mozilla's server does not have this language ({}).",
            answer.status().as_u16()
        ));
    }
    let part = path.with_extension("part");
    let mut out =
        std::fs::File::create(&part).map_err(|e| format!("Could not save the language: {e}"))?;
    let (mut hasher, mut size) = (Sha256::new(), 0u64);
    let result = loop {
        match answer.chunk().await {
            Ok(Some(chunk)) => {
                size += chunk.len() as u64;
                got.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                hasher.update(&chunk);
                if size > file.2 {
                    break Err("The language file is not the right one.".to_string());
                }
                if let Err(e) = out.write_all(&chunk) {
                    break Err(format!("Could not save the language: {e}"));
                }
            }
            Ok(None) if size == file.2 && hex(&hasher.finalize_reset()) == file.1 => break Ok(()),
            Ok(None) => break Err("The language file is not the right one.".to_string()),
            Err(e) => break Err(offline(e)),
        }
    };
    drop(out);
    let result = result.and_then(|()| {
        std::fs::rename(&part, path).map_err(|e| format!("Could not save the language: {e}"))
    });
    match &result {
        Ok(()) => {
            CHECKED.lock().unwrap().insert(file.1.clone());
        }
        Err(_) => {
            let _ = std::fs::remove_file(&part);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_complete_and_only_names_files() {
        assert!(LIST.len() > 100);
        for m in LIST.iter() {
            assert!(m.from == "en" || m.to == "en", "{} {}", m.from, m.to);
            let kinds: Vec<&str> = m.files.iter().map(|f| f.0.as_str()).collect();
            assert!(kinds.contains(&"model") && kinds.contains(&"lex"));
            for f in &m.files {
                assert!(f.1.len() == 64 && f.1.chars().all(|c| c.is_ascii_hexdigit()));
                assert!(f.2 < 100_000_000);
                assert!(!f.3.contains('/') && !f.3.contains(".."));
            }
        }
    }

    #[test]
    fn every_language_in_settings_can_be_reached_from_every_other() {
        let codes: Vec<&str> = crate::translate::LANGUAGES
            .iter()
            .map(|l| crate::translate::code_of(l).unwrap())
            .collect();
        for from in &codes {
            for to in &codes {
                let steps = way(from, to).map(|w| w.len());
                let want = match (from == to, *from == "en" || *to == "en") {
                    (true, _) => None,
                    (false, true) => Some(1),
                    (false, false) => Some(2),
                };
                assert_eq!(steps, want, "{from} to {to}");
            }
        }
        assert!(way("tlh", "en").is_none());
    }
}
