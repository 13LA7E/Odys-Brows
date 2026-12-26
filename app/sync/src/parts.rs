//! How two devices bring each other up to date (M-03c). Every store numbers its changes. Each side says how far it has
//! read the other's numbers and gets what came after. Who receives keeps that number together with what it received, so
//! a break in between loses nothing and repeats at most one part. The phone's half is `Merge.kt`.

use serde_json::{Value, json};

/// Changes in one message, and roughly how many characters of text they may have.
pub const MOST: usize = 400;
pub const MOST_TEXT: usize = 1_500_000;
/// Clocks that differ by more (in milliseconds) are not synced: "the later change wins" would mean nothing.
pub const CLOCKS: i64 = 86_400_000;

/// Something with numbered changes. `epoch` names the numbering: a store that was lost and began anew has another one,
/// and is then told everything again.
pub trait Store {
    fn epoch(&self) -> String;
    fn top(&self) -> u64;
    /// How far `peer` was read: its epoch and number.
    fn have(&self, peer: &str) -> (String, u64);
    /// The changes after `from` and up to which number they go; without those that came from the epoch `via`.
    fn since(&self, from: u64, via: &str) -> (Vec<Value>, u64);
    /// Writes down what came from `peer` and how far that goes, both or neither. True: something is different now.
    fn take(&mut self, peer: &str, epoch: &str, upto: u64, items: &[Value])
    -> Result<bool, String>;
}

/// An id or epoch from elsewhere.
pub(crate) fn plain(v: &Value) -> Option<&str> {
    let s = v.as_str()?;
    let ok = (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(s)
}

/// One message of the other side, and the answer in the same form. True: something is different here now.
pub fn answer(store: &mut dyn Store, peer: &str, part: &Value) -> (Value, bool) {
    let Some(epoch) = plain(&part["epoch"]) else {
        return (Value::Null, false);
    };
    let read = |store: &dyn Store| match store.have(peer) {
        (e, n) if e == epoch => Some(n),
        _ => None,
    };
    let mut new = false;
    if let (Some(items), Some(from), Some(upto)) = (
        part["items"].as_array().filter(|i| i.len() <= MOST),
        part["from"].as_u64(),
        part["upto"].as_u64(),
    ) {
        let before = read(store);
        // Nothing may be skipped, and nothing old needs to be read again.
        if from <= before.unwrap_or(0) && before.is_none_or(|n| n < upto) {
            match store.take(peer, epoch, upto, items) {
                Ok(n) => new = n,
                Err(e) => eprintln!("Not synced: {e}"),
            }
        }
    }
    let mine = store.epoch();
    let from = match (part["have"][0].as_str(), part["have"][1].as_u64()) {
        (Some(e), Some(n)) if e == mine => n.min(store.top()),
        _ => 0,
    };
    let (items, upto) = store.since(from, epoch);
    let have = read(store);
    (
        json!({
            "epoch": mine,
            "have": [if have.is_some() { epoch } else { "" }, have.unwrap_or(0)],
            "from": from, "upto": upto, "items": items,
        }),
        new,
    )
}
