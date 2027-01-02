//! The backup file (Q-11): settings, bookmarks, notes and saved passwords in one file, for another
//! computer, locked with a password you choose. AES-256-GCM, with the key made from the password by
//! PBKDF2-HMAC-SHA256. Everything before the encrypted part is checked with it, so a changed file
//! does not open.

use ring::rand::{SecureRandom, SystemRandom};
use ring::{aead, pbkdf2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

const MAGIC: &[u8; 8] = b"CNSTBKP1";
/// OWASP's advice for PBKDF2-HMAC-SHA256.
const ROUNDS: u32 = 600_000;
const SALT: usize = 16;
const HEAD: usize = MAGIC.len() + 4 + SALT + aead::NONCE_LEN;
pub const LARGEST: usize = 32 * 1024 * 1024;
pub const SHORTEST_PASSWORD: usize = 10;

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Backup {
    #[serde(default)]
    pub settings: serde_json::Value,
    #[serde(default)]
    pub bookmarks: Vec<crate::bookmarks::Bookmark>,
    /// The saved passwords, as the password export writes them. Absent if they were left out.
    #[serde(default)]
    pub passwords: Option<String>,
    /// Notes with their pictures, by name, in base64. The phone keeps them in the same form.
    #[serde(default)]
    pub notes: Vec<crate::notes::Note>,
    #[serde(default, rename = "notePictures")]
    pub note_pictures: BTreeMap<String, String>,
}

fn key(password: &str, salt: &[u8], rounds: NonZeroU32) -> Result<aead::LessSafeKey, String> {
    let mut bytes = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        salt,
        password.as_bytes(),
        &mut bytes,
    );
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &bytes);
    bytes.fill(0);
    key.map(aead::LessSafeKey::new)
        .map_err(|_| "The backup could not be locked.".to_string())
}

pub fn lock(backup: &Backup, password: &str) -> Result<Vec<u8>, String> {
    if password.chars().count() < SHORTEST_PASSWORD {
        return Err(format!(
            "Choose a password of at least {SHORTEST_PASSWORD} characters."
        ));
    }
    let mut head = Vec::with_capacity(HEAD);
    head.extend_from_slice(MAGIC);
    head.extend_from_slice(&ROUNDS.to_le_bytes());
    let mut random = [0u8; SALT + aead::NONCE_LEN];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| "The backup could not be locked.".to_string())?;
    head.extend_from_slice(&random);
    let (salt, nonce) = random.split_at(SALT);
    let nonce = aead::Nonce::try_assume_unique_for_key(nonce)
        .map_err(|_| "The backup could not be locked.".to_string())?;

    let mut text = serde_json::to_vec(backup).map_err(|e| e.to_string())?;
    // One that could not be opened again must not be made.
    if HEAD + text.len() + aead::MAX_TAG_LEN > LARGEST {
        return Err("Not saved: this is more than a backup file can hold.".into());
    }
    key(password, salt, NonZeroU32::new(ROUNDS).unwrap())?
        .seal_in_place_append_tag(nonce, aead::Aad::from(&head), &mut text)
        .map_err(|_| "The backup could not be locked.".to_string())?;
    head.append(&mut text);
    Ok(head)
}

pub fn unlock(file: &[u8], password: &str) -> Result<Backup, String> {
    if file.len() < HEAD || file.len() > LARGEST || !file.starts_with(MAGIC) {
        return Err("This is not a Constellations backup.".into());
    }
    let (head, locked) = file.split_at(HEAD);
    let rounds = u32::from_le_bytes(head[8..12].try_into().unwrap());
    // A made-up file must not keep the computer busy for hours.
    let rounds = NonZeroU32::new(rounds)
        .filter(|r| r.get() <= 10_000_000)
        .ok_or("This is not a Constellations backup.")?;
    let (salt, nonce) = head[12..].split_at(SALT);
    let wrong = || "Wrong password, or the file is damaged.".to_string();
    let nonce = aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| wrong())?;
    let mut text = locked.to_vec();
    let text = key(password, salt, rounds)?
        .open_in_place(nonce, aead::Aad::from(head), &mut text)
        .map_err(|_| wrong())?;
    serde_json::from_slice(text)
        .map_err(|_| "This backup is from a newer version of Constellations.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_password_opens_it() {
        let backup = Backup {
            settings: serde_json::json!({"accent": "Rose"}),
            bookmarks: vec![],
            passwords: Some(
                "name,url,username,password,note\r\nx,https://x.example,me,s3cret-word,\r\n".into(),
            ),
            ..Default::default()
        };
        assert!(lock(&backup, "short").is_err());
        let file = lock(&backup, "correct horse").unwrap();
        let has = |bytes: &[u8], word: &[u8]| bytes.windows(word.len()).any(|w| w == word);
        assert!(!has(&file, b"s3cret") && !has(&file, b"x.example") && !has(&file, b"Rose"));
        assert_eq!(unlock(&file, "correct horse").unwrap(), backup);
        assert!(
            unlock(&file, "correct horsf")
                .unwrap_err()
                .starts_with("Wrong password")
        );
        // The same things and password again: a different file.
        assert_ne!(
            lock(&backup, "correct horse").unwrap()[HEAD..],
            file[HEAD..]
        );
        // Changed anywhere, it does not open: here the salt, the text and the end.
        for at in [15, HEAD + 3, file.len() - 1] {
            let mut bad = file.clone();
            bad[at] ^= 1;
            assert!(unlock(&bad, "correct horse").is_err(), "byte {at}");
        }
    }

    #[test]
    fn one_too_large_to_open_is_not_made() {
        let backup = Backup {
            settings: "x".repeat(LARGEST).into(),
            ..Default::default()
        };
        assert!(lock(&backup, "correct horse").is_err());
    }

    #[test]
    fn a_backup_from_before_the_notes_still_opens() {
        let old: Backup = serde_json::from_str(r#"{"settings":{},"bookmarks":[]}"#).unwrap();
        assert!(old.notes.is_empty() && old.note_pictures.is_empty());
    }

    #[test]
    fn other_files_are_refused_at_once() {
        assert!(unlock(b"", "x").is_err());
        assert!(unlock(&[0; 200], "x").is_err());
        let mut endless = MAGIC.to_vec();
        endless.extend_from_slice(&u32::MAX.to_le_bytes());
        endless.extend_from_slice(&[0; 100]);
        let start = std::time::Instant::now();
        assert!(unlock(&endless, "x").is_err());
        assert!(start.elapsed().as_millis() < 500);
    }
}
