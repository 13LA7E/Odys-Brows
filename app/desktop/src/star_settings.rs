//! Follows the look that all apps of the user share, kept by `star-settings`, a service of its own:
//! `interfaces/io.github.13LA7E.Firmament.Settings1.varlink`. Only listens, never changes it.

use crate::varlink::{Messages, connect, own_folder};
use serde_json::{Map, Value, json};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const WATCH: &str = "io.github.13LA7E.Firmament.Settings1.Watch";
/// For the first answer, and to finish one that has begun.
const PATIENCE: Duration = Duration::from_secs(3);
const LONGEST_ANSWER: usize = 64 << 10;
/// The pause before connecting again grows from the first to the second.
const PAUSES: (Duration, Duration) = (Duration::from_millis(50), Duration::from_secs(10));
/// A service that is started again is not missing: the look stays for that long.
const GRACE: Duration = Duration::from_secs(2);
/// A connection that has lasted this long was a good one.
const GOOD: Duration = Duration::from_secs(10);

/// The browser's own names and values. What the service says and the browser does not know is not
/// in it, so the browser's own setting counts there.
pub type Look = Map<String, Value>;

/// Where the service is. `None` if there is no folder that is closed to others.
pub fn shared_settings() -> Option<PathBuf> {
    // For trying it out and the live checks, as with `CONSTELLATIONS_STAR_INDEX`.
    match std::env::var_os("CONSTELLATIONS_STAR_SETTINGS") {
        Some(other) => Some(other.into()),
        None => own_folder().map(|folder| folder.join("star-settings/socket")),
    }
}

/// Follows the service until it is dropped. After that, nothing is told any more.
pub struct SharedLook {
    shared: Arc<Shared>,
}

struct Shared {
    socket: PathBuf,
    state: Mutex<State>,
    ended: Condvar,
}

#[derive(Default)]
struct State {
    ended: bool,
    /// To wake up the thread, which sleeps until something arrives.
    connection: Option<UnixStream>,
}

impl SharedLook {
    /// `tell` is called on a thread of its own with each new look, and with `None` if the service
    /// is missing or broken. It must not drop this.
    pub fn follow(
        socket: PathBuf,
        tell: impl FnMut(Option<Look>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            socket,
            state: Mutex::default(),
            ended: Condvar::new(),
        });
        let there = shared.clone();
        thread::Builder::new()
            .name("shared look".into())
            .spawn(move || {
                Follower {
                    shared: there,
                    tell,
                    told: None,
                    lost: None,
                }
                .run();
            })?;
        Ok(Self { shared })
    }
}

impl Drop for SharedLook {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        state.ended = true;
        if let Some(connection) = state.connection.take() {
            let _ = connection.shutdown(Shutdown::Both);
        }
        self.shared.ended.notify_one();
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// False if it is over.
    fn sleep(&self, pause: Duration) -> bool {
        let state = self.state();
        let waited = self
            .ended
            .wait_timeout_while(state, pause, |state| !state.ended);
        !waited.unwrap_or_else(PoisonError::into_inner).0.ended
    }
}

struct Follower<F> {
    shared: Arc<Shared>,
    tell: F,
    /// What was told last.
    told: Option<Option<Look>>,
    /// Since when nothing sensible has come.
    lost: Option<Instant>,
}

impl<F: FnMut(Option<Look>)> Follower<F> {
    fn run(mut self) {
        let mut pause = PAUSES.0;
        loop {
            let begun = Instant::now();
            // However it ends, the next connection starts with the whole look.
            let _ = self.listen();
            let lost = *self.lost.get_or_insert_with(Instant::now);
            if !matches!(self.told, Some(Some(_))) || lost.elapsed() >= GRACE {
                self.say(None);
            }
            if begun.elapsed() >= GOOD {
                pause = PAUSES.0;
            }
            if !self.shared.sleep(pause) {
                return;
            }
            pause = (pause * 2).min(PAUSES.1);
        }
    }

    /// `None` when the connection has ended or makes no sense.
    fn listen(&mut self) -> Option<()> {
        let socket = connect(&self.shared.socket).ok()?;
        {
            let mut state = self.shared.state();
            if state.ended {
                return None;
            }
            state.connection = Some(socket.try_clone().ok()?);
        }
        let mut messages = Messages::new(socket, LONGEST_ANSWER);
        let call = json!({ "method": WATCH, "parameters": {}, "more": true });
        messages.write(&call, PATIENCE).ok()?;
        let mut look = Look::new();
        let mut first = true;
        // Without a limit after the first answer: the thread sleeps until something changes.
        while first || messages.wait().ok()? {
            let message = messages.read(Instant::now() + PATIENCE, &|| true).ok()??;
            let answer: Value = serde_json::from_slice(&message).ok()?;
            if answer.get("error").is_some() {
                return None;
            }
            for (name, value) in answer["parameters"]["values"].as_object()? {
                learn(&mut look, name, value);
            }
            first = false;
            self.lost = None;
            self.say(Some(look.clone()));
        }
        None
    }

    fn say(&mut self, look: Option<Look>) {
        // Held while telling, so that nothing comes after the end.
        let state = self.shared.state();
        if !state.ended && self.told.as_ref() != Some(&look) {
            (self.tell)(look.clone());
            self.told = Some(look);
        }
    }
}

/// Takes over one setting, in the browser's words. Settings that it does not know are left out.
pub fn learn(look: &mut Look, name: &str, value: &Value) {
    let value = value.as_str().unwrap_or_default();
    let (key, known) = match name {
        "accent" => (
            "accent",
            match value {
                "sea" => json!("Sea"),
                "mint" => json!("Mint"),
                "lilac" => json!("Lilac"),
                "amber" => json!("Amber"),
                "rose" => json!("Rose"),
                _ => Value::Null,
            },
        ),
        "stars" => (
            "stars",
            match value {
                "off" => json!("Off"),
                "still" => json!("Still"),
                "drifting" => json!("Drifting"),
                _ => Value::Null,
            },
        ),
        "shooting-stars" => (
            "shootingStars",
            match value {
                "off" => json!(false),
                "on" => json!(true),
                _ => Value::Null,
            },
        ),
        "reduced-motion" => (
            "reduceMotion",
            match value {
                "system" => json!("Auto"),
                "off" => json!("Off"),
                "on" => json!("On"),
                _ => Value::Null,
            },
        ),
        _ => return,
    };
    if known.is_null() {
        // A value from a newer version: the browser's own counts.
        look.remove(key);
    } else {
        look.insert(key.into(), known);
    }
}
