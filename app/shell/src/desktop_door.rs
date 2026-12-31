//! The shell's side of the socket for other programs (S-03, S-04). The rules are in `app/desktop`;
//! here is only where the answers come from. Linux, and never in a private window.

use crate::bridge::FromUi;
use crate::{CefEngine, Shell, dirs, downloads, load_settings_or_default, on_shell, updater};
use desktop::{Allowed, Browser, Door, Downloaded, OpenTab, Visited};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

static DOOR: Mutex<Option<Door>> = Mutex::new(None);

/// How long a program waits for a browser that does not react.
const PATIENCE: Duration = Duration::from_secs(3);
/// Visits looked at in one go. The window waits for that long, so it is short.
const VISITS: usize = 1000;

/// Lets other programs in. Not in private windows and self-tests.
pub fn open() {
    let Some(path) = desktop::socket_path() else {
        eprintln!("No folder for a socket: other programs can't reach the browser.");
        return;
    };
    match Door::open(path, Arc::new(Asked)) {
        Ok(door) => *DOOR.lock().unwrap_or_else(PoisonError::into_inner) = Some(door),
        Err(e) => eprintln!("Other programs can't reach the browser: {e}"),
    }
}

pub fn close() {
    DOOR.lock().unwrap_or_else(PoisonError::into_inner).take();
}

struct Asked;

/// Runs `f` on the UI thread and waits for its answer. Never later than the caller waits: nothing
/// opens after they were told that it did not work.
fn ask<T: Send + 'static>(f: impl Fn(&mut Shell) -> T + Send + Sync + 'static) -> Option<T> {
    let f = Arc::new(f);
    let end = Instant::now() + PATIENCE;
    while !crate::CLOSING.load(Ordering::Relaxed) {
        let (send, answer) = channel();
        let f = f.clone();
        on_shell(move |shell| {
            if Instant::now() < end {
                let _ = send.send(f(shell));
            }
        });
        match answer.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(answer) => return Some(answer),
            Err(RecvTimeoutError::Timeout) => return None,
            // The shell was busy with something else in that moment.
            Err(RecvTimeoutError::Disconnected) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}

impl Browser for Asked {
    fn version(&self) -> String {
        updater::current_version()
    }

    fn allowed(&self) -> Allowed {
        let settings = load_settings_or_default(&dirs::config());
        // Off unless it clearly says on.
        let on = |name: &str| settings[name] == true;
        Allowed {
            tabs: on("programsSeeTabs"),
            history: on("programsSeeHistory"),
            downloads: on("programsSeeDownloads"),
        }
    }

    fn open(&self, url: String) -> Option<()> {
        ask(move |shell| {
            let url = url.clone();
            shell.handle(&mut CefEngine, FromUi::Open { url, opener: None });
            CefEngine.to_front();
        })
    }

    fn tabs(&self) -> Option<Vec<OpenTab>> {
        ask(|shell| {
            let tabs = shell.tabs.iter().map(|tab| OpenTab {
                id: tab.view,
                title: shell.tab_titles.get(&tab.view).cloned().unwrap_or_default(),
                url: shell.tab_urls.get(&tab.view).cloned().unwrap_or_default(),
            });
            tabs.collect()
        })
    }

    fn show(&self, tab: u64) -> Option<bool> {
        ask(move |shell| {
            let there = shell.tabs.iter().any(|t| t.view == tab);
            if there {
                shell.handle(&mut CefEngine, FromUi::Show { view: Some(tab) });
                CefEngine.to_front();
            }
            there
        })
    }

    fn history(&self, after: Option<(i64, i64)>) -> Option<Vec<Visited>> {
        ask(move |shell| {
            let visits = shell
                .history
                .as_ref()
                .and_then(|history| history.older_than(after, VISITS).ok())
                .unwrap_or_default();
            let visits = visits.into_iter().map(|visit| Visited {
                place: (visit.timestamp, visit.id),
                when: visit.timestamp,
                title: visit.title,
                url: visit.url,
            });
            visits.collect()
        })
    }

    fn downloads(&self) -> Option<Vec<Downloaded>> {
        ask(|shell| {
            let entries = shell.downloads.list().into_iter().map(|entry| Downloaded {
                name: entry.name,
                path: entry.path,
                url: entry.url,
                size: entry.size,
                when: entry.when,
                state: match entry.state {
                    downloads::State::Active => "running",
                    downloads::State::Paused => "paused",
                    downloads::State::Done => "done",
                    downloads::State::Failed => "failed",
                    downloads::State::Cancelled => "cancelled",
                    downloads::State::Infected => "harmful",
                },
            });
            entries.collect()
        })
    }
}
