//! Sync between the owner's own devices (M-03, `docs/SYNC.md`). The computer listens, the phone calls. Both know each
//! other by the SHA-256 of their certificates, exchanged once through a code on this computer's screen.
//!
//! The connection doesn't know what is synced: `Handler` answers what a paired device asks. `tabs` has the rules for tabs, `marks` those
//! for bookmarks; `parts` is how changes travel.

mod address;
mod find;
pub mod marks;
pub mod parts;
mod serve;
pub mod tabs;

pub use address::{addresses, near};
pub use find::{ANSWER, ASK, answer_to, ask};
pub use serve::{Handler, LARGEST, PORT, Sync, read_frame, write_frame};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a code can be scanned.
pub const CODE_LASTS: Duration = Duration::from_secs(300);
/// What both sides name in the handshake, so that two versions that don't fit part at once.
pub const PROTOCOL: &[u8] = b"cnst-sync/1";
const CODE: &str = "CNST1";
const MOST_DEVICES: usize = 20;

/// This computer's certificate and its key. The key belongs into the system's keyring, nowhere else.
#[derive(Clone)]
pub struct Identity {
    pub certificate: Vec<u8>,
    key: Vec<u8>,
}

impl Identity {
    pub fn new() -> Result<Self, String> {
        let text = |e: rcgen::Error| format!("No certificate could be made: {e}");
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(text)?;
        // The name says nothing: everyone who knocks gets to see it.
        let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).map_err(text)?;
        p.distinguished_name = rcgen::DistinguishedName::new();
        p.distinguished_name
            .push(rcgen::DnType::CommonName, "device");
        p.not_before = rcgen::date_time_ymd(2020, 1, 1);
        p.not_after = rcgen::date_time_ymd(2099, 1, 1);
        Ok(Self {
            certificate: p.self_signed(&key).map_err(text)?.der().to_vec(),
            key: key.serialize_der(),
        })
    }
    /// For the keyring: one line of text.
    pub fn to_text(&self) -> String {
        format!(
            "{}.{}",
            B64.encode(&self.certificate),
            B64.encode(&self.key)
        )
    }
    pub fn from_text(text: &str) -> Option<Self> {
        let (c, k) = text.split_once('.')?;
        Some(Self {
            certificate: B64.decode(c).ok()?,
            key: B64.decode(k).ok()?,
        })
    }
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.certificate)
    }
}

/// What a device is known by.
pub fn fingerprint(certificate: &[u8]) -> String {
    B64.encode(ring::digest::digest(&ring::digest::SHA256, certificate))
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| "The system gives no random numbers.".to_string())?;
    Ok(b)
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A device that was let in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// The fingerprint of its certificate.
    pub id: String,
    pub name: String,
    /// "phone" or "computer".
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub added: i64,
    #[serde(default)]
    pub seen: i64,
    /// With this key it finds this computer again after the address changed. It opens nothing.
    #[serde(default)]
    pub(crate) find: String,
}

/// A text from another device: one line, at most `most` characters.
pub(crate) fn clean_text(text: &str, most: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        // Signs that turn the direction of writing could make a name look like another.
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(most).collect()
}

/// A name another device gave itself.
pub(crate) fn clean(name: &str) -> String {
    let name = clean_text(name, 40);
    if name.is_empty() {
        "A device".into()
    } else {
        name
    }
}

/// The devices on disk.
#[derive(Default)]
pub(crate) struct Devices {
    pub list: Vec<Device>,
    file: PathBuf,
}

impl Devices {
    pub fn load(file: &Path) -> Self {
        let list = match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str::<Vec<Device>>(&text).unwrap_or_else(|e| {
                // Nobody gets in with a damaged list; it is kept to be looked at.
                eprintln!("The list of devices could not be read, the file is kept: {e}");
                let _ = std::fs::rename(file, file.with_extension("unreadable.json"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Self {
            list,
            file: file.to_path_buf(),
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.list).map_err(|e| e.to_string())?;
        let part = self.file.with_extension("part");
        write_private(&part, text.as_bytes())
            .and_then(|_| std::fs::rename(&part, &self.file))
            .map_err(|e| format!("The list of devices could not be saved: {e}"))
    }
    pub fn known(&self, id: &str) -> Option<&Device> {
        self.list.iter().find(|d| d.id == id)
    }
    pub fn add(&mut self, d: Device) -> Result<(), String> {
        self.list.retain(|o| o.id != d.id);
        if self.list.len() >= MOST_DEVICES {
            return Err("There are too many devices. Remove one first.".into());
        }
        self.list.push(d);
        self.save()
    }
}

fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(data)?;
    f.sync_all()
}

/// A code on the screen: works once, for five minutes, and for five wrong tries at most.
pub(crate) struct Offer {
    pub secret: [u8; 16],
    pub until: Instant,
    pub wrong: u32,
}

impl Offer {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            secret: random()?,
            until: Instant::now() + CODE_LASTS,
            wrong: 0,
        })
    }
    pub fn open(&self) -> bool {
        Instant::now() < self.until && self.wrong < 5
    }
}

/// What the QR code says: who this computer is, the secret, and where it can be reached.
pub fn code(fingerprint: &str, secret: &[u8; 16], port: u16, at: &[Ipv4Addr]) -> String {
    let at: Vec<String> = at.iter().map(|a| a.to_string()).collect();
    format!(
        "{CODE}|{fingerprint}|{}|{port}|{}",
        B64.encode(secret),
        at.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_survives_the_keyring() {
        let a = Identity::new().unwrap();
        let b = Identity::from_text(&a.to_text()).unwrap();
        assert_eq!(a.fingerprint(), b.fingerprint());
        assert_ne!(a.fingerprint(), Identity::new().unwrap().fingerprint());
        for bad in ["", ".", "x", "a.b.c", "!!.!!"] {
            assert!(
                Identity::from_text(bad).is_none_or(|i| i.key.len() < 40),
                "{bad}"
            );
        }
    }

    #[test]
    fn names_are_one_short_line() {
        assert_eq!(clean("  My\nphone\t "), "My phone");
        assert_eq!(clean("a\u{202e}b"), "ab");
        assert_eq!(clean("\u{0}"), "A device");
        assert_eq!(clean(&"x".repeat(500)).len(), 40);
    }

    #[test]
    fn code_says_where_and_who() {
        let c = code(
            "fp",
            &[1; 16],
            7,
            &["10.0.0.1".parse().unwrap(), "100.64.0.9".parse().unwrap()],
        );
        assert_eq!(c, "CNST1|fp|AQEBAQEBAQEBAQEBAQEBAQ|7|10.0.0.1,100.64.0.9");
    }

    #[test]
    fn a_damaged_list_lets_nobody_in() {
        let dir = std::env::temp_dir().join(format!("cnst-devices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("devices.json");
        std::fs::write(&f, "[{\"id\":").unwrap();
        assert!(Devices::load(&f).list.is_empty());
        assert!(!f.exists() && dir.join("devices.unreadable.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
