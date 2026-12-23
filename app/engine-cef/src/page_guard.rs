//! What websites' scripts are told about this computer (Q-19, D-045): fingerprint protection, and
//! `navigator.globalPrivacyControl` next to the `Sec-GPC` header.
//!
//! The rules live in the browser process. Processes for web pages get them as they start (a switch)
//! and again whenever they change (a message), and run `page_guard.js` in every frame before the
//! page's own scripts. Websites whose Shields are off are only passed on as numbers.

use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// The switch of web page processes, and the name of the message.
pub const SWITCH: &str = "constellations-page-rules";
const SCRIPT: &str = include_str!("page_guard.js");

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub fingerprint: bool,
    pub gpc: bool,
    /// Another one each time the browser starts. Never leaves the browser's own processes.
    pub seed: u64,
    /// Websites left alone, as `number(seed, host)`.
    pub exempt: Vec<u64>,
}

impl Rules {
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "{},{},{:x}",
            u8::from(self.fingerprint),
            u8::from(self.gpc),
            self.seed
        );
        for e in &self.exempt {
            out.push_str(&format!(",{e:x}"));
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Rules> {
        let mut parts = text.split(',');
        let flag = |p: Option<&str>| match p {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        };
        Some(Rules {
            fingerprint: flag(parts.next())?,
            gpc: flag(parts.next())?,
            seed: u64::from_str_radix(parts.next()?, 16).ok()?,
            exempt: parts
                .map(|p| u64::from_str_radix(p, 16).ok())
                .collect::<Option<_>>()?,
        })
    }

    /// The script for a frame whose top page is `origin`; `None` when there is nothing to do.
    pub fn script_for(&self, origin: &str) -> Option<String> {
        let host = web_host(origin)?;
        let own = number(self.seed, &host);
        let seed = if self.fingerprint && !self.exempt.contains(&own) {
            // Never 0, which means "off", and small enough for JavaScript's 32-bit sums.
            (own >> 32) as u32 | 1 << 30
        } else {
            0
        };
        (self.gpc || seed != 0).then(|| format!("{SCRIPT}({}, {seed})", self.gpc))
    }
}

/// The host of a web origin, the way Shields' exceptions write it.
fn web_host(origin: &str) -> Option<String> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))?;
    let host = match rest.split_once(']') {
        Some((v6, _)) => v6.trim_start_matches('['),
        None => rest.split([':', '/']).next()?,
    };
    let host = host.trim_start_matches("www.").to_lowercase();
    (!host.is_empty()).then_some(host)
}

fn number(seed: u64, host: &str) -> u64 {
    // The same program on both sides, so the same function.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    h.write_u64(seed);
    h.write(host.as_bytes());
    h.finish()
}

static RULES: Mutex<Option<Rules>> = Mutex::new(None);

/// Browser process: the rules now, with this run's seed.
pub fn current() -> Rules {
    let mut rules = RULES.lock().unwrap_or_else(|e| e.into_inner());
    rules
        .get_or_insert_with(|| Rules {
            gpc: true,
            seed: std::hash::RandomState::new().build_hasher().finish(),
            ..Default::default()
        })
        .clone()
}

/// Browser process: change the rules. True when they are different now.
pub fn change(edit: impl FnOnce(&mut Rules)) -> bool {
    let before = current();
    let mut after = before.clone();
    edit(&mut after);
    let changed = after != before;
    *RULES.lock().unwrap_or_else(|e| e.into_inner()) = Some(after);
    changed
}

/// Browser process: the websites whose Shields are off.
pub fn set_exempt(hosts: &[String]) -> bool {
    change(|r| {
        r.exempt = hosts.iter().map(|h| number(r.seed, h)).collect();
        r.exempt.sort_unstable();
    })
}

/// Web page process: rules from the browser. The first message a process gets returns the rules it
/// had until then, from its switch.
pub fn receive(text: &str) -> Option<Rules> {
    static FIRST: AtomicBool = AtomicBool::new(true);
    let rules = Rules::from_text(text)?;
    let before = RULES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(rules);
    before.filter(|_| FIRST.swap(false, Ordering::Relaxed))
}

/// Web page process: the rules it has.
pub fn rules() -> Option<Rules> {
    RULES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Web page process: the rules, read from the switch the first time.
pub fn received(switch: impl FnOnce() -> String) -> Option<Rules> {
    static READ: OnceLock<()> = OnceLock::new();
    READ.get_or_init(|| {
        let mut rules = RULES.lock().unwrap_or_else(|e| e.into_inner());
        if rules.is_none() {
            *rules = Rules::from_text(&switch());
        }
    });
    rules()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules {
            fingerprint: true,
            gpc: true,
            seed: 0x1234_5678_9abc_def0,
            exempt: vec![number(0x1234_5678_9abc_def0, "bank.example")],
        }
    }

    #[test]
    fn rules_survive_the_way_to_another_process() {
        assert_eq!(Rules::from_text(&rules().to_text()), Some(rules()));
        let none = Rules::default();
        assert_eq!(Rules::from_text(&none.to_text()), Some(none));
        for bad in ["", "1", "1,1", "2,1,ff", "1,1,xyz", "1,1,ff,"] {
            assert_eq!(Rules::from_text(bad), None, "{bad:?}");
        }
        assert!(!rules().to_text().contains("bank"));
    }

    #[test]
    fn only_web_pages_that_are_not_exempt_get_noise() {
        let r = rules();
        let shop = r.script_for("https://shop.example").unwrap();
        assert!(!shop.ends_with("(true, 0)"));
        assert_ne!(Some(shop), r.script_for("https://other.example"));
        for off in ["https://bank.example", "https://www.bank.example:8443"] {
            assert!(r.script_for(off).unwrap().ends_with("(true, 0)"), "{off}");
        }
        for ours in [
            "constellations://ui",
            "chrome-extension://abc",
            "null",
            "",
            "https://",
        ] {
            assert_eq!(r.script_for(ours), None, "{ours}");
        }
        let off = Rules {
            fingerprint: false,
            gpc: false,
            ..rules()
        };
        assert_eq!(off.script_for("https://shop.example"), None);
    }

    #[test]
    fn another_run_gives_another_number() {
        assert_ne!(number(1, "a.example"), number(2, "a.example"));
        assert_ne!(number(1, "a.example"), number(1, "b.example"));
    }
}
