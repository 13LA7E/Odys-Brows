//! The list of downloads that survives a restart (N-09): `downloads.json` in the data folder.
//! A private window keeps its list in memory only.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The oldest entries go when the list is longer than this.
const KEEP: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Active,
    Done,
    Cancelled,
    Failed,
    /// Stopped, or left when the browser closed: what is there stays and it can go on (Q-33).
    Paused,
    /// Done, but ClamAV found something in it: never opened from here.
    Infected,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Ours, stable across restarts.
    pub key: u64,
    pub name: String,
    pub url: String,
    pub path: String,
    pub size: i64,
    /// Seconds since 1970.
    pub when: u64,
    pub state: State,
    /// Bytes that are there of one that can go on.
    #[serde(default, skip_deserializing)]
    pub received: u64,
    /// The number of the running download, as in its progress reports.
    #[serde(default, skip_deserializing)]
    pub id: Option<u32>,
    /// Whether the file is still there; worked out when the list is asked for.
    #[serde(default, skip_deserializing)]
    pub exists: bool,
    /// Where our page can play or show it, if it can.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub play: Option<String>,
    /// A video of a page: how to fetch it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film: Option<segdl::Film>,
    /// It goes into the private folder. Never written down.
    #[serde(default, skip_deserializing)]
    pub private: bool,
}

#[derive(Debug, Default)]
pub struct Downloads {
    /// Newest first.
    entries: Vec<Entry>,
    /// None: nothing is written.
    file: Option<PathBuf>,
}

impl Downloads {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut entries: Vec<Entry> = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        // What was still running when the browser closed did not finish; most of it can go on.
        for e in &mut entries {
            if e.state == State::Active && e.film.is_some() {
                segdl::forget_film(e.path.as_ref());
            }
            if matches!(e.state, State::Active | State::Paused) {
                let rest = segdl::unfinished(e.path.as_ref());
                e.state = rest.map_or(State::Failed, |_| State::Paused);
            }
        }
        Self { entries, file }
    }

    /// What may be written down.
    fn kept(&self) -> Vec<&Entry> {
        self.entries.iter().filter(|e| !e.private).collect()
    }

    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Ok(text) = serde_json::to_string(&self.kept()) {
            let part = file.with_extension("part");
            if std::fs::write(&part, text).is_ok() {
                let _ = std::fs::rename(part, file);
            }
        }
    }

    /// Adds a new download and returns its key.
    pub fn add(&mut self, mut entry: Entry) -> u64 {
        let newest = self.entries.iter().map(|e| e.key).max().unwrap_or(0);
        entry.key = newest + 1;
        let key = entry.key;
        self.entries.insert(0, entry);
        self.entries.truncate(KEEP);
        key
    }

    pub fn get(&self, key: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    pub fn get_mut(&mut self, key: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.key == key)
    }

    pub fn has(&self, path: &str) -> bool {
        self.entries.iter().any(|e| e.path == path)
    }

    /// Takes a file off the list, wherever it went. Says whether it was there.
    pub fn forget(&mut self, path: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.path != path);
        let was = self.entries.len() != before;
        if was {
            self.save();
        }
        was
    }

    /// Where a file came from that was away from the list for a time.
    pub fn came_from(&mut self, path: &str, url: &str) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.path == path) {
            e.url = url.into();
            self.save();
        }
    }

    pub fn infected(&self, path: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.path == path && e.state == State::Infected)
    }

    /// Takes it off the list; the file stays on disk, but not the parts of an unfinished one.
    pub fn remove(&mut self, key: u64) {
        if let Some(e) = self.get(key).filter(|e| e.state == State::Paused) {
            segdl::discard(e.path.as_ref());
        }
        self.entries.retain(|e| e.key != key);
        self.save();
    }

    /// Empties the list of everything that ended: not of what runs or can go on.
    pub fn clear(&mut self) {
        let stays = |e: &Entry| matches!(e.state, State::Active | State::Paused);
        self.entries.retain(stays);
        self.save();
    }

    pub fn list(&self) -> Vec<Entry> {
        self.entries
            .iter()
            .map(|e| Entry {
                exists: !e.path.is_empty() && std::path::Path::new(&e.path).is_file(),
                received: (e.state == State::Paused)
                    .then(|| segdl::unfinished(e.path.as_ref()))
                    .flatten()
                    .map_or(0, |u| u.received()),
                ..e.clone()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, state: State) -> Entry {
        Entry {
            name: name.into(),
            path: format!("/nowhere/{name}"),
            state,
            ..Entry::default()
        }
    }

    #[test]
    fn keeps_the_list_across_restarts() {
        let file = std::env::temp_dir().join(format!("downloads-test-{}.json", std::process::id()));
        let mut d = Downloads::load(Some(file.clone()));
        let a = d.add(entry("a", State::Done));
        let b = d.add(entry("b", State::Active));
        let c = d.add(entry("c", State::Infected));
        d.save();

        let mut d = Downloads::load(Some(file.clone()));
        assert_eq!(
            d.list().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
        // The one that was running did not finish.
        assert_eq!(d.get(b).unwrap().state, State::Failed);
        assert!(!d.get(a).unwrap().exists);
        assert!(d.infected("/nowhere/c") && !d.infected("/nowhere/a"));
        d.remove(c);
        assert_eq!(d.list().len(), 2);
        d.clear();
        assert!(Downloads::load(Some(file.clone())).list().is_empty());
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_private_window_writes_nothing() {
        let mut d = Downloads::load(None);
        d.add(entry("a", State::Done));
        d.save();
        assert_eq!(d.list().len(), 1);
    }
}
