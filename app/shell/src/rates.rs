//! Exchange rates for the address bar (Q-53, `ui/calc.js`). Two small public tables of all
//! currencies at once, fetched when you type a currency; what you typed is not part of it. Kept in
//! memory only, so a private window leaves nothing behind.

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One day's rates of one source: how much of each currency one euro is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Table {
    pub source: String,
    /// The day they are of, as YYYY-MM-DD.
    pub date: String,
    pub rates: BTreeMap<String, f64>,
}

/// Official, on working days, about 30 currencies.
const ECB: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
/// Every day, all others (github.com/fawazahmed0/exchange-api, CC0), and where else it is.
const WIDE: [&str; 2] = [
    "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/eur.min.json",
    "https://latest.currency-api.pages.dev/v1/currencies/eur.min.json",
];
/// Both change once a day.
const FRESH: Duration = Duration::from_secs(6 * 3600);
const MOST_BYTES: usize = 256 * 1024;

static KNOWN: Mutex<Option<(Instant, Vec<Table>)>> = Mutex::new(None);

/// A rate that can be calculated with.
fn usable(rate: f64) -> bool {
    rate.is_finite() && rate > 0.0
}

fn is_date(text: &str) -> bool {
    text.len() == 10 && text.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// The bank's file: `<Cube time='2026-12-24'>`, then `<Cube currency='USD' rate='1.0695'/>`s.
fn read_ecb(xml: &str) -> Option<Table> {
    let value = |part: &str, name: &str| {
        let rest = part.split_once(&format!("{name}="))?.1;
        let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        Some(rest[1..].split_once(quote)?.0.to_string())
    };
    let mut date = None;
    let mut rates = BTreeMap::from([("EUR".to_string(), 1.0)]);
    for part in xml.split("<Cube").skip(1) {
        date = date.or_else(|| value(part, "time"));
        if let (Some(code), Some(rate)) = (value(part, "currency"), value(part, "rate"))
            && let Ok(rate) = rate.parse()
            && usable(rate)
        {
            rates.insert(code, rate);
        }
    }
    (rates.len() > 1).then_some(Table {
        source: "European Central Bank".into(),
        date: date.filter(|d| is_date(d))?,
        rates,
    })
}

/// The other file: `{"date": "2026-12-25", "eur": {"aed": 3.93, …}}`.
fn read_wide(json: &str) -> Option<Table> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let rates: BTreeMap<String, f64> = v["eur"]
        .as_object()?
        .iter()
        .filter_map(|(code, rate)| Some((code.to_uppercase(), rate.as_f64()?)))
        .filter(|(_, rate)| usable(*rate))
        .collect();
    (rates.len() > 1).then_some(Table {
        source: "Daily rates".into(),
        date: v["date"].as_str().filter(|d| is_date(d))?.into(),
        rates,
    })
}

async fn text_of(client: &reqwest::Client, url: &str) -> Option<String> {
    let mut answer = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut out = Vec::new();
    while let Some(part) = answer.chunk().await.ok()? {
        out.extend_from_slice(&part);
        if out.len() > MOST_BYTES {
            return None;
        }
    }
    String::from_utf8(out).ok()
}

async fn fetch() -> Vec<Table> {
    // Checks of ours use a server of their own (never in a release build).
    let test = cfg!(debug_assertions)
        .then(|| std::env::var("CONSTELLATIONS_TEST_RATES").ok())
        .flatten();
    let (ecb, wide) = match test {
        Some(base) => (format!("{base}ecb.xml"), vec![format!("{base}eur.json")]),
        None => (ECB.to_string(), WIDE.map(String::from).to_vec()),
    };
    let Ok(client) = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .user_agent("exchange-rates")
        .build()
    else {
        return Vec::new();
    };
    let official = async { read_ecb(&text_of(&client, &ecb).await?) };
    let others = async {
        for url in &wide {
            if let Some(table) = text_of(&client, url).await.and_then(|t| read_wide(&t)) {
                return Some(table);
            }
        }
        None
    };
    let (official, others) = tokio::join!(official, others);
    official.into_iter().chain(others).collect()
}

/// The tables, the official one first; none if there is no internet. Not for the UI thread.
pub fn latest() -> Vec<Table> {
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, tables)) = known.as_ref()
        && at.elapsed() < FRESH
    {
        return tables.clone();
    }
    let tables = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|rt| rt.block_on(fetch()))
        .unwrap_or_default();
    match (tables.is_empty(), known.as_ref()) {
        // Yesterday's are better than none: they say of which day they are.
        (true, Some((_, old))) => old.clone(),
        (true, None) => tables,
        _ => {
            *known = Some((Instant::now(), tables.clone()));
            tables
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banks_file_is_read() {
        let xml = "<gesmes:Envelope><Cube><Cube time='2026-12-24'><Cube currency='USD' rate='1.0695'/>\
                   <Cube currency='JPY' rate='173.21'/><Cube currency='XXX' rate='0'/><Cube currency='YYY' rate='N/A'/></Cube></Cube>";
        let t = read_ecb(xml).unwrap();
        assert_eq!((t.date.as_str(), t.rates.len()), ("2026-12-24", 3));
        assert_eq!((t.rates["EUR"], t.rates["USD"]), (1.0, 1.0695));
    }

    #[test]
    fn the_other_file_is_read() {
        let t = read_wide(r#"{"date":"2026-12-25","eur":{"eur":1,"aed":3.93,"bad":-1,"no":"x"}}"#);
        let t = t.unwrap();
        assert_eq!((t.date.as_str(), t.rates.len()), ("2026-12-25", 2));
        assert_eq!(t.rates["AED"], 3.93);
    }

    #[test]
    fn anything_else_is_no_table() {
        for text in [
            "",
            "<html>Not found</html>",
            "<Cube time='soon'><Cube currency='USD' rate='1'/>",
        ] {
            assert_eq!(read_ecb(text), None, "{text}");
        }
        for text in [
            "",
            "[]",
            r#"{"eur":{"usd":1,"aed":4}}"#,
            r#"{"date":"<b>","eur":{"usd":1,"aed":4}}"#,
        ] {
            assert_eq!(read_wide(text), None, "{text}");
        }
    }
}
