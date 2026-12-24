//! Updates (AUDIT-23): find a newer version, download it, check it, and install it.
//!
//! Nothing is installed that was not signed by us. The update manifest (`latest.json`) lists, per
//! platform, the file's address, its SHA-256 and size and an Ed25519 signature over
//! `constellations-update/v1\n<version>\n<platform>\n<sha256>\n<size>`. The matching public key is
//! built into the program, so a hacked server or a swapped file cannot make us run anything. The
//! download is checked (size, SHA-256, signature) before the installer is started, and a failed
//! check deletes it. Only `https` addresses are used (a local test server is allowed in debug builds).
//! No identifier or history is sent: it is one plain GET of the manifest, then one of the file.

use base64::Engine as _;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Where the manifest is read from when the user has not set another address.
pub const DEFAULT_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/13LA7E/Odys-Brows/Constellations/releases/latest.json";

/// The public half of the signing key (the private half is kept by the owner, never in the repo).
const PUBLIC_KEY_B64: &str = "9up2e0vwR92mqP71NyKkB0DUOTSt/dKaGo88oDlAIBs=";

/// Largest download accepted.
pub const MAX_DOWNLOAD: u64 = 700 * 1024 * 1024;

/// Longest address accepted. GitHub forwards a release's download to one of about 950 characters.
const MAX_ADDRESS: usize = 8 * 1024;

pub const PLATFORM: &str = if cfg!(windows) {
    "windows-x86_64"
} else {
    "linux-x86_64"
};

#[derive(Clone, Debug, Deserialize)]
pub struct PlatformEntry {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// Base64 of the Ed25519 signature.
    pub signature: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub platforms: std::collections::HashMap<String, PlatformEntry>,
}

/// A newer version that has been checked and is ready to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Available {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// The version of this program (debug builds may pretend to be another, to test updating).
pub fn current_version() -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("CONSTELLATIONS_FAKE_VERSION") {
        return v;
    }
    env!("CARGO_PKG_VERSION").to_string()
}

/// The public key to check with. Debug builds may be pointed at a test key.
fn public_key() -> Result<VerifyingKey, String> {
    #[cfg(debug_assertions)]
    let b64 = std::env::var("CONSTELLATIONS_UPDATE_PUBKEY")
        .unwrap_or_else(|_| PUBLIC_KEY_B64.to_string());
    #[cfg(not(debug_assertions))]
    let b64 = PUBLIC_KEY_B64.to_string();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "The built-in update key is damaged.".to_string())?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "The built-in update key is damaged.".to_string())?;
    VerifyingKey::from_bytes(&arr).map_err(|_| "The built-in update key is damaged.".to_string())
}

/// The text that is signed for one platform's file.
pub fn signed_message(version: &str, platform: &str, sha256: &str, size: u64) -> String {
    format!("constellations-update/v1\n{version}\n{platform}\n{sha256}\n{size}")
}

fn verify_signature(key: &VerifyingKey, msg: &str, signature_b64: &str) -> bool {
    let Ok(sig_bytes) = base64::engine::general_purpose::STANDARD.decode(signature_b64.trim())
    else {
        return false;
    };
    let Ok(arr) = <[u8; 64]>::try_from(sig_bytes.as_slice()) else {
        return false;
    };
    key.verify(msg.as_bytes(), &Signature::from_bytes(&arr))
        .is_ok()
}

/// "1.2.3" or "1.2.3-beta" as numbers; a version with a pre-release tag is older than the same
/// number without it. `None` when it is not a version at all.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64, bool)> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once(['-', '+']) {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c, !pre))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Only https (and, in debug builds, a local test server).
pub fn allowed_url(url: &str) -> bool {
    if url.len() > MAX_ADDRESS || url.chars().any(|c| c.is_control() || c == ' ') {
        return false;
    }
    if url.starts_with("https://") {
        return true;
    }
    cfg!(debug_assertions)
        && (url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost"))
}

/// Looks at a manifest's text: is there a newer, properly signed version for this platform?
/// `Ok(None)` = up to date. Anything wrong (bad signature, wrong platform, odd address) is an error.
pub fn evaluate(manifest_text: &str, current: &str) -> Result<Option<Available>, String> {
    let m: Manifest = serde_json::from_str(manifest_text)
        .map_err(|_| "The update information could not be read.".to_string())?;
    if parse_version(&m.version).is_none() {
        return Err("The update information has an odd version number.".into());
    }
    if !is_newer(&m.version, current) {
        return Ok(None);
    }
    let entry = m
        .platforms
        .get(PLATFORM)
        .ok_or("There is no update for this kind of computer yet.")?;
    let sha = entry.sha256.trim().to_lowercase();
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("The update information is damaged.".into());
    }
    if entry.size == 0 || entry.size > MAX_DOWNLOAD {
        return Err("The update file has an odd size.".into());
    }
    if !allowed_url(&entry.url) {
        return Err("The update address is not allowed.".into());
    }
    let key = public_key()?;
    let msg = signed_message(&m.version, PLATFORM, &sha, entry.size);
    if !verify_signature(&key, &msg, &entry.signature) {
        return Err("The update is not signed by us, so it was not used.".into());
    }
    Ok(Some(Available {
        version: m.version,
        notes: m.notes.chars().take(2000).collect(),
        url: entry.url.clone(),
        sha256: sha,
        size: entry.size,
    }))
}

/// Reads the manifest from `url` and evaluates it.
pub async fn check(url: &str, current: &str) -> Result<Option<Available>, String> {
    if !allowed_url(url) {
        return Err("The update address must start with https://.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("Constellations-updater")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Could not reach the update server: {e}"))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        // No release has been offered to installed copies yet (docs/UPDATES.md).
        return Err("No update has been published yet.".into());
    }
    if !resp.status().is_success() {
        return Err(format!("The update server answered {}.", resp.status()));
    }
    if resp.content_length().is_some_and(|n| n > 256 * 1024) {
        return Err("The update information is too big.".into());
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if text.len() > 256 * 1024 {
        return Err("The update information is too big.".into());
    }
    evaluate(&text, current)
}

/// Downloads the file, checks its size and SHA-256 against the signed values and returns its path.
/// A file that does not match is deleted. `progress(received, total)` is called now and then.
pub async fn download(
    a: &Available,
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let ext = if cfg!(windows) {
        if cfg!(debug_assertions) && a.url.ends_with(".bat") {
            "bat"
        } else {
            "exe"
        }
    } else {
        "AppImage"
    };
    // Only plain characters from the version end up in the file name (and so in the command that
    // starts the installer).
    let version: String = a
        .version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let final_path = dir.join(format!("Constellations-Update-{version}.{ext}"));
    let part = final_path.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .user_agent("Constellations-updater")
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(&a.url)
        .send()
        .await
        .map_err(|e| format!("Could not reach the update server: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("The update server answered {}.", resp.status()));
    }
    // a redirect must not lead somewhere we would not have gone
    if !allowed_url(resp.url().as_str()) {
        return Err("The update address is not allowed.".into());
    }
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut got: u64 = 0;
    let fail = |msg: String, part: &Path| -> Result<PathBuf, String> {
        let _ = std::fs::remove_file(part);
        Err(msg)
    };
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                got += chunk.len() as u64;
                if got > a.size || got > MAX_DOWNLOAD {
                    drop(file);
                    return fail("The update file is bigger than it should be.".into(), &part);
                }
                hasher.update(&chunk);
                if file.write_all(&chunk).is_err() {
                    drop(file);
                    return fail(
                        "The update could not be saved (is the disk full?).".into(),
                        &part,
                    );
                }
                progress(got, a.size);
            }
            Ok(None) => break,
            Err(e) => {
                drop(file);
                return fail(format!("The download was interrupted: {e}"), &part);
            }
        }
    }
    drop(file);
    if got != a.size {
        return fail("The update file is incomplete.".into(), &part);
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != a.sha256 {
        return fail(
            "The update file does not match what was signed, so it was deleted.".into(),
            &part,
        );
    }
    std::fs::rename(&part, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

/// Linux: the AppImage this program is running from, which an update replaces. `None` for a
/// package or a build from source. The variables are only believed when this program really is
/// inside that AppImage: they are inherited by whatever another AppImage starts.
#[cfg(not(windows))]
fn running_appimage() -> Option<PathBuf> {
    let file = PathBuf::from(std::env::var_os("APPIMAGE")?);
    let mounted = PathBuf::from(std::env::var_os("APPDIR")?);
    let exe = std::env::current_exe().ok()?;
    (mounted.is_absolute() && exe.starts_with(&mounted) && file.is_file()).then_some(file)
}

/// Linux: the folder `tools/installer/install_local.sh` put this program in, which an update
/// replaces as a whole (Q-17). `None` for anything installed elsewhere.
#[cfg(not(windows))]
fn running_local_install() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let folder = home.join(".local/opt/constellations").canonicalize().ok()?;
    let exe = std::env::current_exe().ok()?;
    (exe.parent() == Some(&folder)).then_some(folder)
}

#[cfg(not(windows))]
const UNPACKED: &str = ".constellations-update";
#[cfg(not(windows))]
const REPLACED: &str = ".constellations-old";

/// Takes the program out of a checked AppImage, into a folder beside `folder` (so that swapping
/// them is only a rename).
#[cfg(not(windows))]
fn unpack(appimage: &Path, folder: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let work = folder.with_file_name(UNPACKED);
    let failed = |what: &str, e: &dyn std::fmt::Display| format!("Could not {what}: {e}");
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| failed("clear the last update", &e))?;
    }
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&work)
        .map_err(|e| failed("make room for the update", &e))?;
    let new = (|| {
        std::fs::set_permissions(appimage, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| failed("unpack the update", &e))?;
        // An AppImage unpacks itself, into `squashfs-root` where it is started.
        let done = crate::files::system_command(appimage)
            .arg("--appimage-extract")
            .current_dir(&work)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .status()
            .map_err(|e| failed("unpack the update", &e))?;
        let new = work.join("squashfs-root/usr/lib/constellations");
        let whole = ["constellations", "libcef.so", "ui/index.html"]
            .iter()
            .all(|f| std::fs::symlink_metadata(new.join(f)).is_ok_and(|m| m.is_file()));
        if !done.success() || !whole {
            return Err("The update could not be unpacked. Is the disk full?".to_string());
        }
        let _ = std::fs::copy(folder.join("uninstall.sh"), new.join("uninstall.sh"));
        Ok(new)
    })();
    if new.is_err() {
        let _ = std::fs::remove_dir_all(&work);
    }
    let _ = std::fs::remove_file(appimage);
    new
}

/// Puts the folder `new` where `folder` is. The old one stays beside it for [`clean_up`]: this
/// program, and maybe a private window, still runs from it.
#[cfg(not(windows))]
fn replace_folder(new: &Path, folder: &Path) -> std::io::Result<()> {
    let old = folder.with_file_name(REPLACED);
    if old.exists() {
        std::fs::remove_dir_all(&old)?;
    }
    std::fs::rename(folder, &old)?;
    std::fs::rename(new, folder).inspect_err(|_| {
        let _ = std::fs::rename(&old, folder);
    })
}

/// What a checked download needs before "Restart and install" can be quick. Gives back what
/// [`start_installer`] wants.
pub fn prepare(download: PathBuf) -> Result<PathBuf, String> {
    #[cfg(not(windows))]
    if running_appimage().is_none()
        && let Some(folder) = running_local_install()
    {
        return unpack(&download, &folder);
    }
    Ok(download)
}

/// Removes the version an update replaced, once nothing runs from it any more.
pub fn clean_up() {
    #[cfg(not(windows))]
    if let Some(folder) = running_local_install() {
        let old = folder.with_file_name(REPLACED);
        let in_use = std::fs::read_dir("/proc").is_ok_and(|all| {
            all.flatten()
                .filter_map(|p| std::fs::read_link(p.path().join("exe")).ok())
                .any(|exe| exe.starts_with(&old))
        });
        if old.is_dir() && !in_use {
            let _ = std::fs::remove_dir_all(&old);
            let _ = std::fs::remove_dir_all(folder.with_file_name(UNPACKED));
        }
    }
}

/// Whether this copy installs updates itself. On Linux a package manager owns any other install.
pub fn can_self_update() -> bool {
    #[cfg(windows)]
    {
        true
    }
    #[cfg(not(windows))]
    {
        running_appimage().is_some() || running_local_install().is_some()
    }
}

/// Puts `new` where `old` is, in one step: a failed update leaves the old program working.
#[cfg(not(windows))]
fn replace_program(new: &Path, old: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut name = old.as_os_str().to_owned();
    name.push(".new");
    let staged = PathBuf::from(name);
    let done = std::fs::copy(new, &staged)
        .and_then(|_| std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)))
        .and_then(|()| std::fs::rename(&staged, old));
    if done.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    done
}

/// Starts the installer, then the caller quits.
/// Windows: the NSIS setup with `/S` (silent) and `/UPDATE`: it waits until this program has closed,
/// replaces every file or none, and starts the browser again (installer.nsi, Q-42). Linux: the new
/// AppImage, or the new program folder, replaces the old and starts.
pub fn start_installer(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Started directly: a waiting `cmd` showed a black window for the whole installation.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new(path)
            .args(["/S", "/UPDATE"])
            // Not our own folder: that is the one being replaced.
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not start the installer: {e}"))
    }
    #[cfg(not(windows))]
    {
        let program = if let Some(program) = running_appimage() {
            replace_program(path, &program)
                .map_err(|e| format!("Could not replace {}: {e}", program.display()))?;
            let _ = std::fs::remove_file(path);
            program
        } else if let Some(folder) = running_local_install() {
            replace_folder(path, &folder)
                .map_err(|e| format!("Could not replace {}: {e}", folder.display()))?;
            folder.join("constellations")
        } else {
            return Err("This copy is updated the way it was installed.".to_string());
        };
        // The shell only waits: the path is its argument, never part of the script.
        crate::files::system_command("sh")
            .args(["-c", "sleep 3; exec \"$0\""])
            .arg(&program)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not start the new version: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn test_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn with_test_key<T>(f: impl FnOnce() -> T) -> T {
        let pk =
            base64::engine::general_purpose::STANDARD.encode(test_key().verifying_key().to_bytes());
        // tests share one process: set the key for the duration of one call
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: serialised by LOCK; nothing else reads this variable concurrently in tests.
        unsafe { std::env::set_var("CONSTELLATIONS_UPDATE_PUBKEY", pk) };
        let r = f();
        unsafe { std::env::remove_var("CONSTELLATIONS_UPDATE_PUBKEY") };
        r
    }

    fn manifest(version: &str, sha: &str, size: u64, sign: bool, url: &str) -> String {
        let msg = signed_message(version, PLATFORM, sha, size);
        let sig = if sign {
            base64::engine::general_purpose::STANDARD
                .encode(test_key().sign(msg.as_bytes()).to_bytes())
        } else {
            base64::engine::general_purpose::STANDARD.encode([0u8; 64])
        };
        serde_json::json!({
            "version": version, "notes": "Better things.",
            "platforms": { PLATFORM: { "url": url, "sha256": sha, "size": size, "signature": sig } }
        })
        .to_string()
    }

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn versions_compare_like_people_expect() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("0.1.10", "0.1.9") && !is_newer("0.1.9", "0.1.10"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(
            is_newer("0.1.0", "0.1.0-beta"),
            "a release is newer than its beta"
        );
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0") && !is_newer("0.2.0", "garbage"));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0, true)));
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn only_https_addresses_are_used() {
        assert!(allowed_url("https://example.com/a.exe"));
        assert!(!allowed_url("http://example.com/a.exe"));
        assert!(!allowed_url("file:///c:/x.exe"));
        assert!(!allowed_url("ftp://example.com/x"));
        assert!(!allowed_url("https://exa mple.com/x"));
        assert!(!allowed_url(&format!(
            "https://e.com/{}",
            "a".repeat(MAX_ADDRESS)
        )));
        // where GitHub forwards a download to (0.1.0 to 0.1.7 refused it: over 600 characters)
        assert!(allowed_url(&format!(
            "https://release-assets.githubusercontent.com/{}",
            "a".repeat(2000)
        )));
        // a local test server is allowed in debug builds (which these tests are)
        assert!(allowed_url("http://127.0.0.1:8080/latest.json"));
        assert!(!allowed_url("http://evil.test/latest.json"));
    }

    #[test]
    fn a_signed_newer_version_is_offered_and_everything_else_is_not() {
        with_test_key(|| {
            let ok = evaluate(
                &manifest("9.9.9", SHA, 1000, true, "https://example.com/x.exe"),
                "0.1.0",
            )
            .unwrap()
            .unwrap();
            assert_eq!((ok.version.as_str(), ok.size), ("9.9.9", 1000));
            // up to date
            assert_eq!(
                evaluate(
                    &manifest("0.1.0", SHA, 1000, true, "https://example.com/x.exe"),
                    "0.1.0"
                )
                .unwrap(),
                None
            );
            // forged signature
            assert!(
                evaluate(
                    &manifest("9.9.9", SHA, 1000, false, "https://example.com/x.exe"),
                    "0.1.0"
                )
                .unwrap_err()
                .contains("not signed")
            );
            // a signature for other values does not carry over (the file, size or version changed)
            let m = manifest("9.9.9", SHA, 1000, true, "https://example.com/x.exe")
                .replace("1000", "2000");
            assert!(evaluate(&m, "0.1.0").unwrap_err().contains("not signed"));
            let m = manifest("9.9.9", SHA, 1000, true, "https://example.com/x.exe")
                .replace("9.9.9", "9.9.8");
            assert!(evaluate(&m, "0.1.0").unwrap_err().contains("not signed"));
            // odd input
            assert!(evaluate("not json", "0.1.0").is_err());
            assert!(
                evaluate(
                    &manifest("9.9.9", "zz", 1000, true, "https://example.com/x.exe"),
                    "0.1.0"
                )
                .is_err()
            );
            assert!(
                evaluate(
                    &manifest("9.9.9", SHA, 0, true, "https://example.com/x.exe"),
                    "0.1.0"
                )
                .is_err()
            );
            assert!(
                evaluate(
                    &manifest(
                        "9.9.9",
                        SHA,
                        MAX_DOWNLOAD + 1,
                        true,
                        "https://example.com/x.exe"
                    ),
                    "0.1.0"
                )
                .is_err()
            );
            assert!(
                evaluate(
                    &manifest("9.9.9", SHA, 1000, true, "http://example.com/x.exe"),
                    "0.1.0"
                )
                .unwrap_err()
                .contains("not allowed")
            );
            assert!(
                evaluate(r#"{"version":"9.9.9","platforms":{}}"#, "0.1.0")
                    .unwrap_err()
                    .contains("no update")
            );
        });
    }

    #[test]
    fn the_built_in_key_is_a_valid_public_key() {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(PUBLIC_KEY_B64)
            .unwrap();
        assert_eq!(bytes.len(), 32);
        assert!(VerifyingKey::from_bytes(&bytes.try_into().unwrap()).is_ok());
        // and a signature made with another key is not accepted by it
        let key = VerifyingKey::from_bytes(
            &base64::engine::general_purpose::STANDARD
                .decode(PUBLIC_KEY_B64)
                .unwrap()
                .try_into()
                .unwrap(),
        )
        .unwrap();
        let sig =
            base64::engine::general_purpose::STANDARD.encode(test_key().sign(b"hello").to_bytes());
        assert!(!verify_signature(&key, "hello", &sig));
    }

    #[test]
    #[cfg(unix)]
    fn a_new_program_replaces_the_old_one_or_nothing_changes() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("updater-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("My App.AppImage"), dir.join("downloaded"));
        std::fs::write(&old, "old").unwrap();
        assert!(
            replace_program(&new, &old).is_err(),
            "nothing was downloaded"
        );
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");
        std::fs::write(&new, "new").unwrap();
        replace_program(&new, &old).unwrap();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "new");
        assert_eq!(
            std::fs::metadata(&old).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert!(!dir.join("My App.AppImage.new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn a_new_folder_replaces_the_old_one_or_nothing_changes() {
        let dir = std::env::temp_dir().join(format!("updater-folder-{}", std::process::id()));
        let (old, new) = (dir.join("constellations"), dir.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("v"), "1").unwrap();
        assert!(replace_folder(&new, &old).is_err(), "nothing was unpacked");
        assert_eq!(std::fs::read_to_string(old.join("v")).unwrap(), "1");
        for v in ["2", "3"] {
            std::fs::create_dir_all(&new).unwrap();
            std::fs::write(new.join("v"), v).unwrap();
            replace_folder(&new, &old).unwrap();
            assert_eq!(std::fs::read_to_string(old.join("v")).unwrap(), v);
        }
        assert_eq!(
            std::fs::read_to_string(dir.join(REPLACED).join("v")).unwrap(),
            "2",
            "the one before stays until nothing runs from it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn a_file_that_does_not_unpack_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("updater-unpack-{}", std::process::id()));
        let folder = dir.join("constellations");
        std::fs::create_dir_all(&folder).unwrap();
        for bad in [
            "#!/bin/sh\nexit 0\n",
            "#!/bin/sh\nexit 1\n",
            "not a program",
        ] {
            let file = dir.join("update.AppImage");
            std::fs::write(&file, bad).unwrap();
            assert!(unpack(&file, &folder).is_err(), "{bad}");
            assert!(!dir.join(UNPACKED).exists() && !file.exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
