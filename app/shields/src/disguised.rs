//! Trackers in disguise (Q-15): a name of the site you are on (`metrics.shop.example`) that is
//! really the tracker's own server. No rule that looks for a tracker's name finds these, so
//! AdGuard keeps a list of them (MIT). About 300,000 names, kept here as sorted hashes: 2.4 MB
//! instead of the tens the blocker's own rules would take.

use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default)]
pub struct Disguised(Vec<u64>);

fn hash(host: &str) -> u64 {
    let mut h = DefaultHasher::new();
    host.hash(&mut h);
    h.finish()
}

impl Disguised {
    /// Reads `||name^` lines; anything else is not for us.
    pub fn read(lists: &[String]) -> Self {
        let mut all: Vec<u64> = lists
            .iter()
            .flat_map(|text| text.lines())
            .filter_map(|line| line.trim().strip_prefix("||")?.strip_suffix('^'))
            .filter(|name| name.contains('.') && !name.contains(['*', '/', '$', '^']))
            .map(hash)
            .collect();
        all.sort_unstable();
        all.dedup();
        all.shrink_to_fit();
        Self(all)
    }

    /// Whether this host, or one it belongs to, is on the list.
    pub fn has(&self, host: &str) -> bool {
        let mut name = host;
        loop {
            if self.0.binary_search(&hash(name)).is_ok() {
                return true;
            }
            match name.split_once('.') {
                Some((_, parent)) if parent.contains('.') => name = parent,
                _ => return false,
            }
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_listed_names_and_what_belongs_to_them() {
        let d = Disguised::read(&[
            "! comment\n||metrics.shop.example^\n||*.wild.example^\n".into(),
            "||t.news.example^\n||metrics.shop.example^".into(),
        ]);
        assert_eq!(d.len(), 2);
        assert!(d.has("metrics.shop.example") && d.has("eu.metrics.shop.example"));
        assert!(!d.has("shop.example") && !d.has("www.shop.example"));
        assert!(!d.has("example") && !d.has("") && !d.has("wild.example"));
    }
}
