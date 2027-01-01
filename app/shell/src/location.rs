//! Asks the desktop for the location while a website that may have it wants it (Linux, G-02).

use crate::bridge::{self, ToUi};
use crate::on_shell;
use desktop::{Locator, Position};
use engine_cef::CefEngine;
use engine_cef::location::{Place, Source};

#[derive(Debug, Default)]
pub struct Location {
    /// As the engine was last told.
    pub source: Option<Source>,
    /// Tabs with a page that wants it now, and whether one asked for the exact place.
    wanted: (Vec<u64>, bool),
    /// The search, and whether it is for the exact place.
    running: Option<(Locator, bool)>,
    /// The last search found no place.
    trouble: bool,
    /// Which search it is: a late answer of an earlier one is dropped.
    turn: u64,
}

impl Location {
    pub fn wanted(&mut self, views: Vec<u64>, exact: bool) {
        let changed = self.wanted.0 != views;
        self.wanted = (views, exact);
        self.run();
        if changed {
            self.show();
        }
    }

    /// The sign in the window.
    fn show(&self) {
        CefEngine.send_to_ui(&bridge::to_json(&ToUi::LocationUse {
            views: self.wanted.0.clone(),
            trouble: self.trouble,
        }));
    }

    fn found(&mut self, place: Option<Place>) {
        if self.trouble != place.is_none() {
            self.trouble = place.is_none();
            self.show();
        }
        CefEngine.give_location(place);
    }

    pub fn set_source(&mut self, source: Source) {
        self.source = Some(source);
        self.running = None;
        if std::mem::take(&mut self.trouble) {
            self.show();
        }
        self.run();
    }

    /// Starts, changes or ends the search, as it is needed now.
    fn run(&mut self) {
        let (views, exact) = &self.wanted;
        if views.is_empty() || self.source != Some(Source::System) {
            self.running = None;
            return;
        }
        if self.running.as_ref().is_some_and(|(_, e)| e == exact) {
            return;
        }
        // The old one ends before the new one begins.
        self.running = None;
        self.turn += 1;
        let turn = self.turn;
        let heard = move |answer: Result<Position, String>| {
            on_shell(move |s| {
                if s.location.turn != turn || s.location.running.is_none() {
                    return;
                }
                if let Err(why) = &answer {
                    eprintln!("Location: {why}");
                }
                s.location.found(answer.ok().map(|p| Place {
                    latitude: p.latitude,
                    longitude: p.longitude,
                    accuracy: p.accuracy,
                    altitude: p.altitude,
                    heading: p.heading,
                    speed: p.speed,
                }));
            });
        };
        match Locator::start(*exact, heard) {
            Ok(new) => self.running = Some((new, *exact)),
            Err(e) => {
                eprintln!("Location: {e}");
                self.found(None);
            }
        }
    }
}

/// Where the location comes from that websites get. Without a place there is no fixed one.
pub fn source_in(s: &serde_json::Value) -> Source {
    let place = &s["locationPlace"];
    match s["locationSource"].as_str() {
        Some("Automatic") => Source::System,
        Some("Fixed place") => match (
            place["latitude"].as_f64(),
            place["longitude"].as_f64(),
            place["accuracy"].as_f64(),
        ) {
            (Some(latitude), Some(longitude), Some(accuracy)) => Source::Fixed(Place {
                latitude,
                longitude,
                accuracy,
                altitude: None,
                heading: None,
                speed: None,
            }),
            _ => Source::Off,
        },
        _ => Source::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;
    use serde_json::json;

    #[test]
    fn without_a_place_there_is_no_fixed_one() {
        let source = |v| source_in(&settings::normalize(&v));
        let place = json!({ "latitude": 10.5, "longitude": -20, "accuracy": 50 });
        assert_eq!(source(json!({})), Source::Off);
        assert_eq!(
            source(json!({ "locationSource": "Fixed place" })),
            Source::Off,
            "never \"then ask the system\""
        );
        assert_eq!(
            source(json!({ "locationSource": "Automatic", "locationPlace": place })),
            Source::System
        );
        let Source::Fixed(p) =
            source(json!({ "locationSource": "Fixed place", "locationPlace": place }))
        else {
            panic!("no fixed place")
        };
        assert_eq!((p.latitude, p.longitude, p.accuracy), (10.5, -20.0, 50.0));
    }
}
