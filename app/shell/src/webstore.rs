//! The Chrome Web Store (N-11): which extension a package is, whether a newer version exists, and
//! when a package may be installed without asking.
//!
//! What is checked: the package comes from Google over HTTPS, its SHA-256 is the one Google's
//! update answer names, and the public key in its header hashes to the extension's id. The
//! signature itself is **not** checked yet (that needs RSA, which this program has no library for).

use sha2::{Digest, Sha256};

/// Google's update service. A check can point it elsewhere.
fn service() -> String {
    std::env::var("CONSTELLATIONS_WEBSTORE")
        .unwrap_or_else(|_| "https://clients2.google.com".into())
}

/// An extension id: 32 letters from a to p.
pub fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

fn id_of(hash: &[u8]) -> String {
    hash.iter()
        .take(16)
        .flat_map(|b| [b >> 4, b & 0xF])
        .map(|n| (b'a' + n) as char)
        .collect()
}

/// The id a public key gives an extension.
pub fn id_from_key(public_key: &[u8]) -> String {
    id_of(&Sha256::digest(public_key))
}

/// Where the store hands out the newest package of `id`.
#[cfg(test)]
fn package_url(id: &str) -> String {
    format!(
        "{}/service/update2/crx?response=redirect&acceptformat=crx3&prodversion={}&x=id%3D{id}%26uc",
        service(),
        chromium_version()
    )
}

/// The id in a store download address, only for Google's own: the update service
/// (`...?x=id%3D<id>%26...`), or the file it forwards to (`.../crx/blobs/.../<ID>_<version>.crx`),
/// which is what "Add to Chrome" downloads.
pub fn id_from_url(url: &str) -> Option<String> {
    if let Some(rest) = url.strip_prefix("https://clients2.googleusercontent.com/crx/blobs/") {
        let name = rest.split(['?', '#']).next()?.rsplit('/').next()?;
        let id = name.get(..32)?.to_ascii_lowercase();
        return (name.ends_with(".crx") && is_id(&id)).then_some(id);
    }
    let rest = url.strip_prefix(&service())?;
    let (path, query) = rest.split_once('?')?;
    if path != "/service/update2/crx" {
        return None;
    }
    let id = query
        .split("id%3D")
        .nth(1)
        .or_else(|| query.split("id=").nth(1))?
        .get(..32)?;
    is_id(id).then(|| id.to_string())
}

/// Whether the tab a download came from shows the Web Store itself, where "Add to Chrome" has
/// already asked. Any other page gets asked by us.
pub fn is_store_page(url: &str) -> bool {
    url.starts_with("https://chromewebstore.google.com/")
}

fn chromium_version() -> String {
    "156.0.0.0".into()
}

/// The fields of a protobuf message that hold bytes: (field number, value). Stops at anything odd.
fn fields(mut data: &[u8]) -> Vec<(u64, &[u8])> {
    fn varint(data: &mut &[u8]) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = data.split_first()?;
            *data = rest;
            value |= u64::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
    let mut out = Vec::new();
    while !data.is_empty() {
        let Some(tag) = varint(&mut data) else { break };
        // Only length-delimited fields occur in a CRX header.
        if tag & 7 != 2 {
            break;
        }
        let Some(length) = varint(&mut data).and_then(|n| usize::try_from(n).ok()) else {
            break;
        };
        let Some((value, rest)) = data.split_at_checked(length) else {
            break;
        };
        out.push((tag >> 3, value));
        data = rest;
    }
    out
}

/// The extension's id and public key from a `.crx` (format 3). `None` when the header names no key
/// that matches its own id.
pub fn key_of(crx: &[u8]) -> Option<(String, Vec<u8>)> {
    if crx.get(..4)? != b"Cr24" || crx.get(4..8)? != 3u32.to_le_bytes() {
        return None;
    }
    let length = u32::from_le_bytes(crx.get(8..12)?.try_into().ok()?) as usize;
    let header = fields(crx.get(12..12usize.checked_add(length)?)?);
    // CrxFileHeader: 2 = RSA proofs, 10000 = signed data, whose field 1 is the id's 16 bytes.
    let signed = header.iter().find(|f| f.0 == 10000)?.1;
    let id = id_of(fields(signed).iter().find(|f| f.0 == 1)?.1);
    header
        .iter()
        .filter(|f| f.0 == 2 || f.0 == 3)
        .filter_map(|proof| fields(proof.1).into_iter().find(|f| f.0 == 1))
        .find(|key| id_from_key(key.1) == id)
        .map(|key| (id.clone(), key.1.to_vec()))
}

/// Whether version `a` is newer than `b` ("1.10" is newer than "1.9").
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        let mut p: Vec<u64> = v.split('.').map(|n| n.parse().unwrap_or(0)).collect();
        p.resize(4, 0);
        p
    };
    parts(a) > parts(b)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub sha256: String,
}

/// The value of `name="..."` in one XML element.
fn attribute(element: &str, name: &str) -> Option<String> {
    let start = element.find(&format!(" {name}=\""))? + name.len() + 3;
    let value = &element[start..];
    Some(value[..value.find('"')?].replace("&amp;", "&"))
}

/// Reads the answer to an update check: the newer version on offer, if any.
fn parse_answer(xml: &str, installed: &str) -> Option<Update> {
    let at = xml.find("<updatecheck")?;
    let element = &xml[at..at + xml[at..].find('>')?];
    if attribute(element, "status")? != "ok" {
        return None;
    }
    let update = Update {
        version: attribute(element, "version")?,
        url: attribute(element, "codebase")?,
        sha256: attribute(element, "hash_sha256")?.to_lowercase(),
    };
    newer(&update.version, installed).then_some(update)
}

/// Asks the store about one extension. Sends its id and version, as Chrome does.
pub async fn check(client: &reqwest::Client, id: &str, installed: &str) -> Option<Update> {
    if !is_id(id) || !installed.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    let url = format!(
        "{}/service/update2/crx?response=updatecheck&acceptformat=crx3&prodversion={}&x=id%3D{id}%26v%3D{installed}%26uc",
        service(),
        chromium_version()
    );
    let answer = client.get(url).send().await.ok()?.text().await.ok()?;
    let update = parse_answer(&answer, installed)?;
    // Only from Google (or wherever a check pointed us).
    let from_google = update
        .url
        .starts_with("https://clients2.googleusercontent.com/")
        || update.url.starts_with("https://clients2.google.com/")
        || update.url.starts_with(&format!("{}/", service()));
    from_google.then_some(update)
}

/// Whether `data` is the file the update answer named.
pub fn matches_hash(data: &[u8], sha256: &str) -> bool {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        == sha256
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(number: u64, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for mut n in [number << 3 | 2, value.len() as u64] {
            while n >= 0x80 {
                out.push((n & 0x7F) as u8 | 0x80);
                n >>= 7;
            }
            out.push(n as u8);
        }
        out.extend_from_slice(value);
        out
    }

    fn crx(key: &[u8], claimed: &[u8]) -> Vec<u8> {
        let mut header = field(2, &[field(1, key), field(2, b"signature")].concat());
        header.extend(field(10000, &field(1, &Sha256::digest(claimed)[..16])));
        let mut out = b"Cr24".to_vec();
        out.extend(3u32.to_le_bytes());
        out.extend(u32::try_from(header.len()).unwrap().to_le_bytes());
        out.extend(header);
        out.extend(b"PK zip");
        out
    }

    #[test]
    fn finds_the_key_that_makes_the_id() {
        let (id, key) = key_of(&crx(b"my key", b"my key")).unwrap();
        assert_eq!(id, id_from_key(b"my key"));
        assert!(is_id(&id));
        assert_eq!(key, b"my key");
        // A package claiming another extension's id has no key that gives it.
        assert_eq!(key_of(&crx(b"my key", b"their key")), None);
        for short in [&b""[..], b"Cr24", b"Cr24\x03\0\0\0\xff\xff\xff\x7f"] {
            assert_eq!(key_of(short), None);
        }
    }

    #[test]
    fn compares_versions_number_by_number() {
        assert!(newer("1.10", "1.9") && newer("2.2.1", "2.2") && newer("1.0.0.1", "1"));
        assert!(!newer("1.0", "1.0.0") && !newer("0.9", "1") && !newer("x", "1"));
    }

    #[test]
    fn reads_the_stores_answer() {
        let xml = r#"<?xml version="1.0"?><gupdate><app appid="a" status="ok"><updatecheck codebase="https://clients2.googleusercontent.com/crx/a.crx?x=1&amp;y=2" hash_sha256="AB12" size="1" status="ok" version="2.2.1"/></app></gupdate>"#;
        assert_eq!(
            parse_answer(xml, "2.2"),
            Some(Update {
                version: "2.2.1".into(),
                url: "https://clients2.googleusercontent.com/crx/a.crx?x=1&y=2".into(),
                sha256: "ab12".into(),
            })
        );
        assert_eq!(parse_answer(xml, "2.2.1"), None);
        assert_eq!(
            parse_answer(r#"<updatecheck status="noupdate"/>"#, "1"),
            None
        );
        assert_eq!(parse_answer("nonsense", "1"), None);
    }

    #[test]
    fn only_the_stores_own_addresses_name_an_id() {
        let id = "a".repeat(32);
        let good = package_url(&id);
        assert_eq!(id_from_url(&good), Some(id.clone()));
        for bad in [
            good.replace("clients2.google.com", "evil.example"),
            good.replace("/service/update2/crx", "/other"),
            format!("https://clients2.google.com.evil.example/service/update2/crx?x=id%3D{id}"),
            "https://clients2.google.com/service/update2/crx?x=id%3Dshort".into(),
        ] {
            assert_eq!(id_from_url(&bad), None, "{bad}");
        }
        // What the store's button really downloads (seen 16 Dec 2026).
        let blob = format!(
            "https://clients2.googleusercontent.com/crx/blobs/AVFY1/{}_4_9_135_0.crx",
            "EIMADPBCBFNMBKOPOOJFEKHNKHDBIEEH"
        );
        assert_eq!(
            id_from_url(&blob).as_deref(),
            Some("eimadpbcbfnmbkopoojfekhnkhdbieeh")
        );
        assert_eq!(
            id_from_url(&blob.replace("usercontent", "usercontent.evil")),
            None
        );
        assert!(is_store_page("https://chromewebstore.google.com/detail/x"));
        assert!(!is_store_page(
            "https://chromewebstore.google.com.evil.example/"
        ));
    }
}
