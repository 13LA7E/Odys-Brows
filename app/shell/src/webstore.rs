//! The Chrome Web Store (N-11): which extension a package is, whether a newer version exists, and
//! when a package may be installed without asking.
//!
//! What is checked: an update's SHA-256 is the one Google's answer names, and every package's
//! signatures are verified before anything is unpacked, by the rules of Chromium's own verifier
//! (`components/crx_file/crx_verifier.cc`): CRX format 3, every proof in the header must be
//! right, one of them made with the key the extension's id comes from, and a package from the store
//! must also carry Google's signature.

use ring::signature::{self, UnparsedPublicKey};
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
    format!("{}.0.0.0", engine_cef::CHROMIUM)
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

/// SHA-256 of the key the Web Store signs every package with (`kPublisherKeyHash` in Chromium).
const GOOGLE_PUBLISHER: [u8; 32] = [
    0x61, 0xf7, 0xf2, 0xa6, 0xbf, 0xcf, 0x74, 0xcd, 0x0b, 0xc1, 0xfe, 0x24, 0x97, 0xcc, 0x9b, 0x04,
    0x25, 0x4c, 0x65, 0x8f, 0x79, 0xf2, 0x14, 0x53, 0x92, 0x86, 0x7e, 0xa8, 0x36, 0x63, 0x67, 0xcf,
];

/// Whose second signature a package from the store needs. None only for a debug build pointed at a
/// stand-in store by a check, which cannot sign as Google.
pub fn store_publisher() -> Option<&'static [u8; 32]> {
    let stand_in = cfg!(debug_assertions) && std::env::var_os("CONSTELLATIONS_WEBSTORE").is_some();
    (!stand_in).then_some(&GOOGLE_PUBLISHER)
}

/// A package whose signatures were checked.
#[derive(Debug)]
pub struct Package<'a> {
    pub id: String,
    /// The developer's public key, which the id comes from.
    pub key: &'a [u8],
    /// The zip archive: the bytes that were signed.
    pub zip: &'a [u8],
}

const BAD_SIGNATURE: &str = "the extension's signature does not check out.";
const DAMAGED: &str = "damaged extension file.";

/// The public key and the signature of one proof: DER `SubjectPublicKeyInfo`, and the signature.
fn proof(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let parts = fields(data);
    let part = |n| parts.iter().rfind(|f| f.0 == n).map(|f| f.1);
    Some((part(1)?, part(2)?))
}

/// The key inside a DER `SubjectPublicKeyInfo`, in the form `ring` reads.
fn bare_key(spki: &[u8]) -> Option<&[u8]> {
    /// The next DER value: (tag, contents, what follows).
    fn value(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
        let (&tag, rest) = data.split_first()?;
        let (&first, mut rest) = rest.split_first()?;
        let mut length = usize::from(first);
        if first >= 0x80 {
            let count = usize::from(first & 0x7F);
            if count == 0 || count > 3 {
                return None;
            }
            let (digits, after) = rest.split_at_checked(count)?;
            length = digits.iter().fold(0, |n, &d| n << 8 | usize::from(d));
            rest = after;
        }
        let (contents, after) = rest.split_at_checked(length)?;
        Some((tag, contents, after))
    }
    // SEQUENCE { SEQUENCE { algorithm ... }, BIT STRING { no unused bits, the key } }
    let (0x30, outer, []) = value(spki)? else {
        return None;
    };
    let (0x30, _, after) = value(outer)? else {
        return None;
    };
    let (0x03, bits, []) = value(after)? else {
        return None;
    };
    bits.split_first()
        .filter(|(unused, _)| **unused == 0)
        .map(|(_, key)| key)
}

/// Checks a `.crx` and says whose it is. With `publisher`, that key must have signed it too.
pub fn verify<'a>(
    crx: &'a [u8],
    publisher: Option<&[u8; 32]>,
) -> Result<Package<'a>, &'static str> {
    if crx.get(..4) != Some(b"Cr24") {
        return Err("that is not an extension file (.crx).");
    }
    if crx.get(4..8) != Some(&3u32.to_le_bytes()) {
        return Err("that is an old kind of extension file, which browsers no longer accept.");
    }
    let length = crx.get(8..12).ok_or(DAMAGED)?;
    let length = u32::from_le_bytes(length.try_into().map_err(|_| DAMAGED)?) as usize;
    let end = 12usize.checked_add(length).ok_or(DAMAGED)?;
    let header = fields(crx.get(12..end).ok_or(DAMAGED)?);
    let zip = &crx[end..];
    // CrxFileHeader: 2 = RSA proofs, 3 = ECDSA proofs, 10000 = signed data, whose field 1 is the
    // id's 16 bytes.
    let signed = header
        .iter()
        .rfind(|f| f.0 == 10000)
        .ok_or(BAD_SIGNATURE)?
        .1;
    let id_bytes = fields(signed)
        .iter()
        .rfind(|f| f.0 == 1)
        .map(|f| f.1)
        .filter(|id| id.len() == 16)
        .ok_or(BAD_SIGNATURE)?;
    let id = id_of(id_bytes);
    let proofs: Vec<_> = header.iter().filter(|f| f.0 == 2 || f.0 == 3).collect();
    // The store's packages carry two or three; a file with very many is only made to waste time.
    if proofs.is_empty() || proofs.len() > 8 {
        return Err(BAD_SIGNATURE);
    }

    // What every signature covers.
    let mut message = b"CRX3 SignedData\0".to_vec();
    message.extend(
        u32::try_from(signed.len())
            .map_err(|_| DAMAGED)?
            .to_le_bytes(),
    );
    message.extend_from_slice(signed);
    message.extend_from_slice(zip);

    let (mut developer, mut published) = (None, false);
    for &&(kind, data) in &proofs {
        let (spki, sig) = proof(data).ok_or(BAD_SIGNATURE)?;
        let algorithm: &dyn signature::VerificationAlgorithm = if kind == 2 {
            // Older extensions have 1024-bit keys, which Chromium still takes.
            &signature::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY
        } else {
            &signature::ECDSA_P256_SHA256_ASN1
        };
        UnparsedPublicKey::new(algorithm, bare_key(spki).ok_or(BAD_SIGNATURE)?)
            .verify(&message, sig)
            .map_err(|_| BAD_SIGNATURE)?;
        if id_from_key(spki) == id {
            developer = Some(spki);
        }
        published |= publisher.is_some_and(|hash| Sha256::digest(spki).as_slice() == hash);
    }
    let key = developer.ok_or(BAD_SIGNATURE)?;
    if publisher.is_some() && !published {
        return Err("it is not signed by the Web Store.");
    }
    Ok(Package { id, key, zip })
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
pub(crate) mod tests {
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

    use ring::signature::KeyPair;

    /// A developer's key, and packages signed with it (the helper the unpacking tests use too).
    pub(crate) struct Signer {
        pair: signature::EcdsaKeyPair,
        pub spki: Vec<u8>,
    }

    impl Signer {
        pub fn new() -> Self {
            let random = ring::rand::SystemRandom::new();
            let algorithm = &signature::ECDSA_P256_SHA256_ASN1_SIGNING;
            let document = signature::EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
            let pair =
                signature::EcdsaKeyPair::from_pkcs8(algorithm, document.as_ref(), &random).unwrap();
            // The DER in front of an uncompressed P-256 point.
            let mut spki = vec![
                0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01, 0x06,
                0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
            ];
            spki.extend_from_slice(pair.public_key().as_ref());
            Self { pair, spki }
        }

        /// A CRX3 of `zip` for the id of `id_key`, signed by each of `signers`.
        pub fn package(signers: &[&Signer], id_key: &[u8], zip: &[u8]) -> Vec<u8> {
            let signed = field(1, &Sha256::digest(id_key)[..16]);
            let mut message = b"CRX3 SignedData\0".to_vec();
            message.extend(u32::try_from(signed.len()).unwrap().to_le_bytes());
            message.extend(&signed);
            message.extend(zip);
            let random = ring::rand::SystemRandom::new();
            let mut header = Vec::new();
            for s in signers {
                let sig = s.pair.sign(&random, &message).unwrap();
                header.extend(field(
                    3,
                    &[field(1, &s.spki), field(2, sig.as_ref())].concat(),
                ));
            }
            header.extend(field(10000, &signed));
            let mut out = b"Cr24".to_vec();
            out.extend(3u32.to_le_bytes());
            out.extend(u32::try_from(header.len()).unwrap().to_le_bytes());
            out.extend(header);
            out.extend(zip);
            out
        }
    }

    #[test]
    fn takes_only_packages_whose_signatures_are_right() {
        let (dev, store, other) = (Signer::new(), Signer::new(), Signer::new());
        let publisher: [u8; 32] = Sha256::digest(&store.spki).into();
        let good = Signer::package(&[&dev], &dev.spki, b"PK zip");
        let package = verify(&good, None).unwrap();
        assert_eq!(package.id, id_from_key(&dev.spki));
        assert_eq!(package.key, dev.spki);
        assert_eq!(package.zip, b"PK zip");

        // From the store: its signature as well.
        let err = verify(&good, Some(&publisher)).unwrap_err();
        assert!(err.contains("Web Store"), "{err}");
        let both = Signer::package(&[&dev, &store], &dev.spki, b"PK zip");
        assert!(verify(&both, Some(&publisher)).is_ok());

        // One byte of the content changed after signing.
        let mut changed = good.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(verify(&changed, None).unwrap_err(), BAD_SIGNATURE);
        // Somebody else signs a package that claims this id.
        let posing = Signer::package(&[&other], &dev.spki, b"PK zip");
        assert_eq!(verify(&posing, None).unwrap_err(), BAD_SIGNATURE);
        // No signature at all, the old format, not a package, cut short.
        let unsigned = Signer::package(&[], &dev.spki, b"PK zip");
        assert_eq!(verify(&unsigned, None).unwrap_err(), BAD_SIGNATURE);
        let mut old = good.clone();
        old[4] = 2;
        assert!(verify(&old, None).unwrap_err().contains("old kind"));
        for short in [&b""[..], b"Cr24", b"Cr24\x03\0\0\0\xff\xff\xff\x7f"] {
            assert!(verify(short, None).is_err());
        }
        for cut in 0..good.len() {
            assert!(verify(&good[..cut], None).is_err(), "{cut}");
        }
    }

    #[test]
    fn the_store_needs_googles_key_except_for_a_stand_in() {
        // Unit tests run without a stand-in store.
        assert_eq!(store_publisher(), Some(&GOOGLE_PUBLISHER));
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
