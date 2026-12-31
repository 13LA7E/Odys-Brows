//! Asks the desktop where this computer is, through the location portal (`org.freedesktop.portal.
//! Location`), which gets it from GeoClue. Runs for as long as the [`Locator`] is kept.
//!
//! <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Location.html>

use dbus::Path;
use dbus::arg::{PropMap, RefArg, Variant, prop_cast};
use dbus::blocking::Connection;
use dbus::message::MatchRule;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const LOCATION: &str = "org.freedesktop.portal.Location";

/// A call that is not answered by then never will be. A service that has to start first needs a moment.
const ANSWER: Duration = Duration::from_secs(10);
/// How long it may look for a place before the page is told there is none. It goes on looking.
const LOOK: Duration = Duration::from_secs(25);
/// Between two tries when the portal or GeoClue is missing or has ended.
const AGAIN: Duration = Duration::from_secs(10);

/// Degrees and metres; what the service does not know is `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
    pub altitude: Option<f64>,
    pub heading: Option<f64>,
    pub speed: Option<f64>,
}

/// Looks for the place until it is dropped.
#[derive(Debug)]
pub struct Locator(Arc<AtomicBool>);

impl Drop for Locator {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Locator {
    /// `heard` runs on a thread of its own, for each new place, and with `Err` (the reason, for the
    /// log) when there is none; a place can still follow.
    pub fn start(
        exact: bool,
        heard: impl Fn(Result<Position, String>) + Send + 'static,
    ) -> std::io::Result<Locator> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("location".into())
            .spawn(move || {
                let ended = || stopped.load(Ordering::Relaxed);
                while !ended() {
                    let why = match session(exact, &ended, &heard) {
                        Ok(()) => return,
                        Err(e) => e,
                    };
                    if ended() {
                        return;
                    }
                    heard(Err(why));
                    let since = Instant::now();
                    while !ended() && since.elapsed() < AGAIN {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            })?;
        Ok(Locator(stop))
    }
}

enum Signal {
    Place(Position),
    /// The answer to `Start`: 0 is yes, 1 no by the user, 2 anything else.
    Response(u32),
    Closed,
}

/// One session with the portal: until `ended` (`Ok`), or until it breaks.
fn session(
    exact: bool,
    ended: &impl Fn() -> bool,
    heard: &impl Fn(Result<Position, String>),
) -> Result<(), String> {
    let said = |what: &str, e: dbus::Error| {
        let name = e.name().unwrap_or("no name").to_string();
        format!("{what}: {name}")
    };
    let bus = Connection::new_session().map_err(|e| said("no session bus", e))?;
    let me = bus.unique_name().trim_start_matches(':').replace('.', "_");
    let request = format!("{OBJECT}/request/{me}/constellations");
    let (tell, listen) = std::sync::mpsc::channel::<(String, Signal)>();
    let from_portal = |interface: &'static str, name: &'static str| {
        MatchRule::new_signal(interface, name).with_sender(PORTAL)
    };
    let to = tell.clone();
    bus.add_match(
        from_portal(LOCATION, "LocationUpdated"),
        move |(session, place): (Path<'static>, PropMap), _, _| {
            if let Some(p) = position(&place) {
                let _ = to.send((session.to_string(), Signal::Place(p)));
            }
            true
        },
    )
    .map_err(|e| said("no signals", e))?;
    let to = tell.clone();
    bus.add_match(
        from_portal("org.freedesktop.portal.Request", "Response"),
        move |(code, _): (u32, PropMap), _, m| {
            let path = m.path().map(|p| p.to_string()).unwrap_or_default();
            let _ = to.send((path, Signal::Response(code)));
            true
        },
    )
    .map_err(|e| said("no signals", e))?;
    let to = tell.clone();
    bus.add_match(
        MatchRule::new_signal("org.freedesktop.portal.Session", "Closed").with_sender(PORTAL),
        move |(): (), _, m| {
            let path = m.path().map(|p| p.to_string()).unwrap_or_default();
            let _ = to.send((path, Signal::Closed));
            true
        },
    )
    .map_err(|e| said("no signals", e))?;
    let to = tell;
    bus.add_match(
        MatchRule::new_signal("org.freedesktop.DBus", "NameOwnerChanged"),
        move |(name, _old, new): (String, String, String), _, _| {
            if name == PORTAL && new.is_empty() {
                let _ = to.send((String::new(), Signal::Closed));
            }
            true
        },
    )
    .map_err(|e| said("no signals", e))?;

    let portal = bus.with_proxy(PORTAL, OBJECT, ANSWER);
    let word = |s: &str| Variant(Box::new(s.to_string()) as Box<dyn RefArg>);
    let mut options = PropMap::new();
    options.insert("session_handle_token".into(), word("constellations"));
    // 5 is the exact place, 2 the town.
    let accuracy: u32 = if exact { 5 } else { 2 };
    options.insert("accuracy".into(), Variant(Box::new(accuracy)));
    let (session,): (Path<'static>,) = portal
        .method_call(LOCATION, "CreateSession", (options,))
        .map_err(|e| said("no location portal", e))?;
    let close = || {
        let proxy = bus.with_proxy(PORTAL, session.clone(), Duration::from_secs(2));
        let _: Result<(), _> = proxy.method_call("org.freedesktop.portal.Session", "Close", ());
    };
    if ended() {
        close();
        return Ok(());
    }
    let mut options = PropMap::new();
    options.insert("handle_token".into(), word("constellations"));
    let started: Result<(Path<'static>,), _> =
        portal.method_call(LOCATION, "Start", (session.clone(), "", options));
    if let Err(e) = started {
        close();
        return Err(said("not started", e));
    }

    let since = Instant::now();
    let mut found = false;
    let mut slow = false;
    let ending = loop {
        if ended() {
            break Ok(());
        }
        if let Err(e) = bus.process(Duration::from_millis(100)) {
            return Err(said("the session bus ended", e));
        }
        let mut broken = None;
        for (path, signal) in listen.try_iter() {
            match signal {
                Signal::Place(p) if path == *session && !ended() => {
                    found = true;
                    heard(Ok(p));
                }
                Signal::Response(code) if path == request && code != 0 => {
                    broken = Some(format!("refused by the desktop ({code})"));
                }
                Signal::Closed if path.is_empty() || path == *session => {
                    broken = Some("ended by the desktop".to_string());
                }
                _ => {}
            }
        }
        if let Some(why) = broken {
            break Err(why);
        }
        if !found && !slow && since.elapsed() > LOOK {
            slow = true;
            heard(Err("no place found yet".into()));
        }
    };
    close();
    ending
}

/// A place that can be right, or nothing.
fn position(map: &PropMap) -> Option<Position> {
    let get = |key: &str| {
        prop_cast::<f64>(map, key)
            .copied()
            .filter(|n| n.is_finite())
    };
    let latitude = get("Latitude").filter(|n| (-90.0..=90.0).contains(n))?;
    let longitude = get("Longitude").filter(|n| (-180.0..=180.0).contains(n))?;
    Some(Position {
        latitude,
        longitude,
        // Without it nobody could say how good the place is.
        accuracy: get("Accuracy").filter(|n| *n >= 0.0)?,
        // GeoClue says the smallest number there is, or -1, for "not known".
        altitude: get("Altitude").filter(|n| (-20_000.0..=100_000.0).contains(n)),
        heading: get("Heading").filter(|n| (0.0..=360.0).contains(n)),
        speed: get("Speed").filter(|n| *n >= 0.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(items: &[(&str, f64)]) -> PropMap {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), Variant(Box::new(*v) as Box<dyn RefArg>)))
            .collect()
    }

    #[test]
    fn a_place_that_can_not_be_right_is_none() {
        let good = [("Latitude", 10.5), ("Longitude", 20.25), ("Accuracy", 37.0)];
        let p = position(&map(&good)).unwrap();
        assert_eq!((p.latitude, p.longitude, p.accuracy), (10.5, 20.25, 37.0));
        assert_eq!((p.altitude, p.heading, p.speed), (None, None, None));
        for bad in [
            ("Latitude", 91.0),
            ("Latitude", f64::NAN),
            ("Longitude", 180.5),
            ("Accuracy", -1.0),
            ("Accuracy", f64::INFINITY),
        ] {
            let mut items = map(&good);
            items.extend(map(&[bad]));
            assert_eq!(position(&items), None, "{bad:?}");
        }
        assert_eq!(position(&map(&good[..2])), None);
    }

    #[test]
    fn what_geoclue_does_not_know_is_left_out() {
        let p = position(&map(&[
            ("Latitude", 10.5),
            ("Longitude", 20.25),
            ("Accuracy", 5.0),
            ("Altitude", f64::MIN),
            ("Heading", -1.0),
            ("Speed", -1.0),
        ]))
        .unwrap();
        assert_eq!((p.altitude, p.heading, p.speed), (None, None, None));
    }
}
