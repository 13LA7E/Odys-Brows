//! Finding this computer again after its address changed. The phone asks the whole local network; only a computer that
//! was paired with it can read the question, and only its answer counts. To everyone else both look like noise, and
//! nobody gets an answer who doesn't hold a key.

use crate::Device;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ring::hmac;
use std::collections::VecDeque;

pub const ASK: usize = 8 + 16 + 32;
pub const ANSWER: usize = 32;
/// Two clocks may differ this much.
const APART: i64 = 3600;

fn sign(key: &[u8], what: &[u8], rest: &[u8]) -> [u8; 32] {
    let mut c = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
    c.update(what);
    c.update(rest);
    let mut out = [0u8; 32];
    out.copy_from_slice(c.sign().as_ref());
    out
}

/// The question: the time, something random, and a seal over both.
pub fn ask(find: &str, time: i64, random: [u8; 16]) -> Option<([u8; ASK], [u8; ANSWER])> {
    let key = B64.decode(find).ok()?;
    let mut out = [0u8; ASK];
    out[..8].copy_from_slice(&time.to_be_bytes());
    out[8..24].copy_from_slice(&random);
    let seal = sign(&key, b"ask", &out[..24]);
    out[24..].copy_from_slice(&seal);
    Some((out, sign(&key, b"here", &out[..24])))
}

/// The answer, if one of the devices asked and this very question was not heard before.
pub fn answer_to(
    data: &[u8],
    devices: &[Device],
    now: i64,
    heard: &mut VecDeque<[u8; 16]>,
) -> Option<[u8; ANSWER]> {
    if data.len() != ASK {
        return None;
    }
    let time = i64::from_be_bytes(data[..8].try_into().ok()?);
    let random: [u8; 16] = data[8..24].try_into().ok()?;
    if time.abs_diff(now) > APART as u64 || heard.contains(&random) {
        return None;
    }
    for d in devices {
        let Ok(key) = B64.decode(&d.find) else {
            continue;
        };
        if key.len() < 32 {
            continue;
        }
        let mut whole = b"ask".to_vec();
        whole.extend_from_slice(&data[..24]);
        if hmac::verify(
            &hmac::Key::new(hmac::HMAC_SHA256, &key),
            &whole,
            &data[24..],
        )
        .is_ok()
        {
            heard.push_back(random);
            if heard.len() > 512 {
                heard.pop_front();
            }
            return Some(sign(&key, b"here", &data[..24]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(find: &str) -> Device {
        Device {
            id: "x".into(),
            name: "x".into(),
            kind: String::new(),
            added: 0,
            seen: 0,
            find: find.into(),
        }
    }

    #[test]
    fn only_a_paired_device_is_answered_and_only_once() {
        let key = B64.encode([7u8; 32]);
        let list = [device(""), device("AAAA"), device(&key)];
        let mut heard = VecDeque::new();
        let (q, want) = ask(&key, 1000, [1; 16]).unwrap();
        assert_eq!(answer_to(&q, &list, 1010, &mut heard), Some(want));
        assert_eq!(answer_to(&q, &list, 1010, &mut heard), None, "heard before");
        let (q, _) = ask(&key, 1000, [2; 16]).unwrap();
        assert_eq!(answer_to(&q, &list, 9000, &mut heard), None, "too old");
        let (q, _) = ask(&B64.encode([8u8; 32]), 1000, [3; 16]).unwrap();
        assert_eq!(answer_to(&q, &list, 1000, &mut heard), None, "a stranger");
        let (q, _) = ask("AAAA", 1000, [4; 16]).unwrap();
        assert_eq!(
            answer_to(&q, &list, 1000, &mut heard),
            None,
            "a key too short"
        );
        assert_eq!(answer_to(b"hello", &list, 1000, &mut heard), None);
        assert_eq!(answer_to(&[], &list, i64::MIN, &mut heard), None);
    }

    /// The phone's program (Kotlin) checks the same numbers.
    #[test]
    fn the_same_as_on_the_phone() {
        let (q, a) = ask(&B64.encode([7u8; 32]), 1_800_000_000, [9; 16]).unwrap();
        assert_eq!(B64.encode(q), include_str!("../tests/ask.txt").trim());
        assert_eq!(B64.encode(a), include_str!("../tests/answer.txt").trim());
    }
}
