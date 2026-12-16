//! Getting extensions from the store without a page: newer versions of installed ones (N-11) and
//! the ones that come with the browser (N-13). Runs on its own thread; the shell applies the result.

use crate::{extensions, webstore};
use std::path::{Path, PathBuf};

/// One extension to look at.
#[derive(Debug)]
pub struct Wanted {
    /// Our key for it (empty for one that is not installed yet).
    pub key: String,
    pub store_id: String,
    /// The installed version; `0` for one that is not installed yet.
    pub version: String,
    /// Where the new files go.
    pub into: PathBuf,
    /// Write the store's key into the manifest (only if the installed copy has one, or is new).
    pub with_key: bool,
}

/// One that was downloaded and checked.
#[derive(Debug)]
pub struct Fetched {
    pub key: String,
    pub store_id: String,
    pub version: String,
    pub into: PathBuf,
}

async fn fetch_one(
    client: &reqwest::Client,
    wanted: &Wanted,
    holding: &Path,
) -> Option<Result<Fetched, String>> {
    let update = webstore::check(client, &wanted.store_id, &wanted.version).await?;
    let file = holding.join(format!("{}.crx", wanted.store_id));
    let result = async {
        extensions::fetch_crx(&update.url, &file).await?;
        let data = std::fs::read(&file).map_err(|e| e.to_string())?;
        if !webstore::matches_hash(&data, &update.sha256) {
            return Err("The download does not match what the store named.".to_string());
        }
        let key = webstore::key_of(&data)
            .filter(|(id, _)| *id == wanted.store_id)
            .ok_or("The package is not the extension that was asked for.")?
            .1;
        extensions::unpack_into(&file, &wanted.into)?;
        if wanted.with_key {
            extensions::set_key(&wanted.into, &key)?;
        }
        Ok(Fetched {
            key: wanted.key.clone(),
            store_id: wanted.store_id.clone(),
            version: update.version.clone(),
            into: wanted.into.clone(),
        })
    }
    .await;
    let _ = std::fs::remove_file(&file);
    Some(result)
}

/// Looks at each and downloads what is newer. Blocks: call it on a thread of its own.
pub fn fetch(list: &[Wanted], holding: &Path) -> Vec<Fetched> {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Vec::new();
    };
    rt.block_on(async {
        let Ok(client) = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(60))
            .build()
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for wanted in list {
            match fetch_one(&client, wanted, holding).await {
                Some(Ok(done)) => out.push(done),
                Some(Err(e)) => eprintln!("Extension {}: {e}", wanted.store_id),
                None => {}
            }
        }
        out
    })
}

/// Puts a downloaded newer version in the place of the old one. Only while the extension is not
/// loaded, that is, at start. The old files come back if this fails.
pub fn swap(dir: &Path) -> bool {
    let with = |suffix: &str| PathBuf::from(format!("{}{suffix}", dir.display()));
    let (new, old) = (with(".new"), with(".old"));
    if !new.join("manifest.json").exists() {
        return false;
    }
    let _ = std::fs::remove_dir_all(&old);
    if std::fs::rename(dir, &old).is_err() {
        return false;
    }
    if std::fs::rename(&new, dir).is_err() {
        let _ = std::fs::rename(&old, dir);
        return false;
    }
    let _ = std::fs::remove_dir_all(old);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_in_a_complete_new_version_only() {
        let root = std::env::temp_dir().join(format!("swap-test-{}", std::process::id()));
        let dir = root.join("ext");
        let new = root.join("ext.new");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), "old").unwrap();
        std::fs::create_dir_all(&new).unwrap();
        assert!(!swap(&dir), "nothing without a manifest");
        std::fs::write(new.join("manifest.json"), "new").unwrap();
        assert!(swap(&dir));
        assert_eq!(
            std::fs::read_to_string(dir.join("manifest.json")).unwrap(),
            "new"
        );
        assert!(!new.exists() && !root.join("ext.old").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
