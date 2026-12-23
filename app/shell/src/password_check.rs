//! The password check-up (Q-05): which saved passwords are easy to guess, used on several sites, or
//! known from a leak. Everything but the last is worked out here. For leaks only the first five
//! characters of a password's SHA-1 are sent (Have I Been Pwned, "range" search); the answer lists
//! every known hash that starts so and the comparison is made here. Passwords never leave this file.

use ring::digest;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub id: String,
    pub weak: bool,
    /// On how many sites this password is used.
    pub sites: usize,
    /// How often it was seen in leaks; `None` when that was not looked up.
    pub leaked: Option<u64>,
}

/// One saved login without its password. Not `Debug`: the hash is as good as a weak password.
pub struct Checked {
    id: String,
    host: String,
    hash: String,
    weak: bool,
}

fn easy_to_guess(password: &str) -> bool {
    let count = password.chars().count();
    let kinds = [
        password.chars().any(char::is_lowercase),
        password.chars().any(char::is_uppercase),
        password.chars().any(char::is_numeric),
        password.chars().any(|c| !c.is_alphanumeric()),
    ]
    .into_iter()
    .filter(|k| *k)
    .count();
    let different = password.chars().collect::<HashSet<_>>().len();
    count < 8 || different < 5 || (count < 12 && kinds < 2)
}

fn sha1(text: &str) -> String {
    digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, text.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

pub fn checked(id: &str, origin: &str, password: &str) -> Checked {
    Checked {
        id: id.into(),
        host: vault::host_key(origin),
        hash: sha1(password),
        weak: easy_to_guess(password),
    }
}

/// The count for the hash ending in `rest` in an answer of the service.
fn count_in(answer: &str, rest: &str) -> u64 {
    answer
        .lines()
        .filter_map(|l| l.trim().split_once(':'))
        .find(|(hash, _)| hash.eq_ignore_ascii_case(rest))
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap_or(0)
}

/// Where the lookups go. Checks of ours use a server of their own (never in a release build).
fn service() -> String {
    if cfg!(debug_assertions)
        && let Ok(own) = std::env::var("CONSTELLATIONS_TEST_LEAKS")
    {
        return own;
    }
    "https://api.pwnedpasswords.com/range/".into()
}

async fn lookup(prefixes: HashSet<String>) -> Result<HashMap<String, String>, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .user_agent("password-check")
        .build()
        .map_err(|e| e.to_string())?;
    let mut waiting: Vec<String> = prefixes.into_iter().collect();
    let mut running = tokio::task::JoinSet::new();
    let mut out = HashMap::new();
    let base = service();
    loop {
        while running.len() < 6
            && let Some(prefix) = waiting.pop()
        {
            // Padding: the size of the answer does not tell which part was asked for.
            let ask = client
                .get(format!("{base}{prefix}"))
                .header("Add-Padding", "true");
            running.spawn(async move {
                let text = ask.send().await?.error_for_status()?.text().await?;
                Ok::<_, reqwest::Error>((prefix, text))
            });
        }
        match running.join_next().await {
            None => return Ok(out),
            Some(Ok(Ok((prefix, text)))) => {
                out.insert(prefix, text);
            }
            Some(_) => return Err("The leak list could not be reached.".into()),
        }
    }
}

/// The logins that need attention, and why the leaks are not known if they were asked for.
pub async fn findings(logins: Vec<Checked>, leaks: bool) -> (Vec<Finding>, Option<String>) {
    let mut hosts: HashMap<&str, HashSet<&str>> = HashMap::new();
    for l in &logins {
        hosts.entry(&l.hash).or_default().insert(&l.host);
    }
    let (known, problem) = if leaks {
        match lookup(logins.iter().map(|l| l.hash[..5].to_string()).collect()).await {
            Ok(answers) => (Some(answers), None),
            Err(e) => (None, Some(e)),
        }
    } else {
        (None, None)
    };
    let found = logins
        .iter()
        .map(|l| Finding {
            id: l.id.clone(),
            weak: l.weak,
            sites: hosts[l.hash.as_str()].len(),
            leaked: known
                .as_ref()
                .and_then(|k| k.get(&l.hash[..5]))
                .map(|answer| count_in(answer, &l.hash[5..])),
        })
        .filter(|f| f.weak || f.sites > 1 || f.leaked.unwrap_or(0) > 0)
        .collect();
    (found, problem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_plain_passwords_are_easy_to_guess() {
        for p in ["", "abc123!", "password", "1234567890", "aaaaaaaaaaaaaaa"] {
            assert!(easy_to_guess(p), "{p}");
        }
        for p in [
            "Tr0ub4dor&3",
            "correct horse battery staple",
            "zugspitzebahnhof",
        ] {
            assert!(!easy_to_guess(p), "{p}");
        }
    }

    #[test]
    fn a_hash_is_found_in_the_services_answer() {
        // SHA-1 of "password", the service's own example.
        let hash = sha1("password");
        assert_eq!(hash, "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
        let answer = "003D68EB55068C33ACE09247EE4C639306B:29\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:52\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD9:0\r\n";
        assert_eq!(count_in(answer, &hash[5..]), 52);
        assert_eq!(count_in(answer, "00000000000000000000000000000000000"), 0);
    }

    #[test]
    fn the_same_password_counts_once_per_site() {
        let good = "Tr0ub4dor&3";
        let logins = vec![
            checked("1", "https://a.org/login", good),
            checked("2", "a.org", good),
            checked("3", "https://b.org", good),
            checked("4", "https://c.org", "another G00d one"),
        ];
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (found, problem) = rt.block_on(findings(logins, false));
        assert_eq!(problem, None);
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|f| f.sites == 2 && !f.weak));
        assert!(found.iter().all(|f| f.leaked.is_none()));
    }
}
