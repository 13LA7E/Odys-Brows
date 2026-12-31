//! "Match my system": while it is on, the look that all apps share goes over the user's own
//! settings, in the UI only. It is never put into the settings, so nothing of the user's own can
//! get lost. Linux, and never in a private window, which stays as it is and does not even connect.

use crate::bridge::ToUi;
use crate::to_ui;
use desktop::{Look, SharedLook};
use std::sync::{Mutex, MutexGuard, PoisonError};

static FOLLOWING: Mutex<Option<SharedLook>> = Mutex::new(None);
/// What the service said last. The outer `None`: it has not said anything yet.
static LOOK: Mutex<Option<Option<Look>>> = Mutex::new(None);

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For normal windows only: starts or stops following, as the switch says.
pub fn follow(on: bool) {
    let mut following = lock(&FOLLOWING);
    if on == following.is_some() {
        return;
    }
    // Once this is gone, nothing is told any more.
    *following = None;
    *lock(&LOOK) = None;
    if on {
        let heard = |look| {
            *lock(&LOOK) = Some(look);
            to_ui(message());
        };
        match desktop::shared_settings().map(|socket| SharedLook::follow(socket, heard)) {
            Some(Ok(new)) => *following = Some(new),
            // The browser works without it.
            Some(Err(_)) | None => *lock(&LOOK) = Some(None),
        }
    }
    to_ui(message());
}

/// For the UI. That it comes at all tells it to show the switch.
pub fn message() -> ToUi {
    let look = lock(&LOOK).clone();
    ToUi::SystemLook {
        missing: look == Some(None),
        look: look.flatten(),
    }
}

/// When the browser ends.
pub fn close() {
    *lock(&FOLLOWING) = None;
}

#[cfg(test)]
mod tests {
    use crate::settings;
    use desktop::learn;
    use serde_json::{Map, json};

    /// Both sides have to mean the same: each shared value is one that the settings accept, and
    /// all that the interface names are known.
    #[test]
    fn shared_values_are_the_browsers_own() {
        let interface =
            include_str!("../../../interfaces/io.github.13LA7E.Firmament.Settings1.varlink");
        for (name, values) in [
            ("accent", &["sea", "mint", "lilac", "amber", "rose"][..]),
            ("stars", &["off", "still", "drifting"]),
            ("shooting-stars", &["off", "on"]),
            ("reduced-motion", &["system", "off", "on"]),
        ] {
            let line = interface
                .lines()
                .find(|line| line.starts_with(&format!("#   {name} ")))
                .unwrap();
            let mut seen = Vec::new();
            for value in values {
                assert!(line.contains(value), "{name}: {value}");
                let mut look = Map::new();
                learn(&mut look, name, &json!(value));
                let (key, own) = look.iter().next().expect(value);
                assert_eq!(settings::normalize(&json!({ key: own }))[key], *own);
                assert!(!seen.contains(own), "{name}: {value} twice");
                seen.push(own.clone());
            }
        }
    }

    #[test]
    fn a_private_window_never_follows() {
        let private = settings::for_private(&json!({ "matchSystem": true, "accent": "Rose" }));
        assert_eq!(private["matchSystem"], false);
        assert_eq!(settings::defaults()["matchSystem"], false);
    }
}
