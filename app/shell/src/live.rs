//! What goes on in the tabs, for the Helm and its card. The pages' script says it
//! (`app/engine-cef/src/live_page.js`), and a page could say it too: only what is known here goes on to the
//! UI, cut to size, and it is only ever shown as plain text. Nothing of it is kept.

use crate::bridge::ToUi;
use crate::{translate, translate_language};
use engine_api::ViewId;
use serde::{Deserialize, Serialize};

/// What plays in one document of a tab.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Media {
    /// Seconds.
    pub at: f64,
    /// 0: not known.
    pub length: f64,
    pub live: bool,
    pub going: bool,
    pub ended: bool,
    pub rate: f64,
    pub film: bool,
    pub guarded: bool,
    pub weight: f64,
    pub title: String,
    pub artist: String,
    pub next: bool,
    pub previous: bool,
    #[serde(skip_serializing)]
    pub art: String,
}

#[derive(Deserialize)]
#[serde(default)]
struct Said {
    f: String,
    #[serde(deserialize_with = "some")]
    media: Option<Option<Media>>,
    read: Option<f64>,
    left: f64,
    sample: Option<String>,
    lang: String,
    passed: bool,
    uses: Option<u8>,
}
impl Default for Said {
    fn default() -> Self {
        Said {
            f: String::new(),
            media: None,
            read: None,
            left: 0.0,
            sample: None,
            lang: String::new(),
            passed: false,
            uses: None,
        }
    }
}
/// "Nothing plays any more" (`null`) is something else than nothing said of it.
fn some<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<Media>>, D::Error> {
    Option::<Media>::deserialize(d).map(Some)
}

fn cut(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect::<String>()
        .trim()
        .to_string()
}
fn number(x: f64, most: f64) -> f64 {
    if x.is_finite() {
        x.clamp(0.0, most)
    } else {
        0.0
    }
}

/// For the UI, and the address of a picture to fetch. `to`: the language pages are translated to, only asked when it matters.
pub fn read(
    view: ViewId,
    json: &str,
    to: impl FnOnce() -> String,
) -> Option<(ToUi, Option<String>)> {
    if json.is_empty() {
        return Some((ToUi::LiveGone { view }, None));
    }
    let said: Said = serde_json::from_str(json).ok()?;
    if let Some(sample) = said.sample {
        let from = translate_language::detect(&sample, &said.lang)?;
        let name = translate::foreign(&from, &to())?;
        return Some((ToUi::LiveLanguage { view, name }, None));
    }
    if said.passed {
        return Some((ToUi::LivePassed { view }, None));
    }
    if let Some(read) = said.read {
        let read = (read >= 0.0).then(|| number(read, 1.0));
        let left = number(said.left, 9999.0);
        return Some((ToUi::LiveRead { view, read, left }, None));
    }
    let frame = said.f;
    if frame.is_empty() || frame.len() > 16 || !frame.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    if let Some(uses) = said.uses {
        let uses = uses & 3;
        return Some((ToUi::LiveUses { view, frame, uses }, None));
    }
    let media = said.media?.map(|m| Media {
        at: number(m.at, 1e7),
        length: number(m.length, 1e7),
        rate: number(m.rate, 16.0),
        weight: number(m.weight, 200.0),
        title: cut(&m.title, 200),
        artist: cut(&m.artist, 200),
        ..m
    });
    let art = media
        .as_ref()
        .map(|m| m.art.clone())
        .filter(|a| a.len() <= 2000 && (a.starts_with("https://") || a.starts_with("http://")));
    Some((ToUi::LiveMedia { view, frame, media }, art))
}

/// What a button of the card may ask of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Press {
    Play,
    Pause,
    Next,
    Previous,
    /// On by some seconds, or back.
    Skip,
    /// The camera and the microphone.
    Stop,
    /// Say everything again.
    Again,
}

pub fn word(press: Press, frame: &str, by: i32) -> String {
    serde_json::json!({ "do": press, "f": frame, "by": by.clamp(-600, 600) }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(json: &str) -> Option<(ToUi, Option<String>)> {
        read(3, json, || "English".into())
    }

    #[test]
    fn what_plays() {
        let (to, art) = ui(r#"{"f":"abc1","media":{"at":4,"length":60,"going":true,"rate":1,"title":" A\nsong ","next":true,"art":"https://example.com/a.png"}}"#).unwrap();
        let ToUi::LiveMedia { frame, media, .. } = to else {
            panic!()
        };
        let media = media.unwrap();
        assert_eq!(
            (frame.as_str(), media.title.as_str(), media.next),
            ("abc1", "Asong", true)
        );
        assert_eq!(art.as_deref(), Some("https://example.com/a.png"));
        assert!(matches!(
            ui(r#"{"f":"abc1","media":null}"#).unwrap().0,
            ToUi::LiveMedia { media: None, .. }
        ));
        assert!(matches!(ui("").unwrap().0, ToUi::LiveGone { .. }));
    }

    /// A page can write into the console as well.
    #[test]
    fn what_a_page_makes_up() {
        for bad in [
            "x",
            "[]",
            r#"{"f":"","media":null}"#,
            r#"{"f":"../../x","media":null}"#,
            r#"{"f":"abcdefghijklmnopq","media":null}"#,
            r#"{"f":"a"}"#,
            r#"{"f":"a","media":{"at":"1"}}"#,
        ] {
            assert!(ui(bad).is_none(), "{bad}");
        }
        let long = format!(
            r#"{{"f":"a","media":{{"title":"{}","length":1e300,"at":-5,"art":"file:///etc/passwd"}}}}"#,
            "x".repeat(5000)
        );
        let (to, art) = ui(&long).unwrap();
        let ToUi::LiveMedia { media: Some(m), .. } = to else {
            panic!()
        };
        assert_eq!((m.title.len(), m.length, m.at), (200, 1e7, 0.0));
        assert!(art.is_none());
    }

    #[test]
    fn the_camera() {
        assert!(matches!(
            ui(r#"{"f":"a","uses":7}"#).unwrap().0,
            ToUi::LiveUses { uses: 3, .. }
        ));
        assert!(ui(r#"{"f":"","uses":1}"#).is_none());
    }

    #[test]
    fn reading_and_language() {
        assert!(
            matches!(ui(r#"{"f":"a","read":0.4,"left":3}"#).unwrap().0, ToUi::LiveRead { read: Some(r), .. } if r == 0.4)
        );
        assert!(matches!(
            ui(r#"{"f":"a","read":-1,"left":0}"#).unwrap().0,
            ToUi::LiveRead { read: None, .. }
        ));
        let french = "Les étoiles brillent dans la nuit et le voyageur regarde le ciel en silence pendant que la ville dort encore sous la lune. ".repeat(3);
        let said = serde_json::json!({ "f": "a", "sample": french, "lang": "fr" }).to_string();
        assert!(
            matches!(ui(&said).unwrap().0, ToUi::LiveLanguage { name, .. } if name == "French")
        );
        assert!(read(3, &said, || "French".into()).is_none());
    }

    #[test]
    fn a_button() {
        assert_eq!(
            word(Press::Skip, "abc", 10),
            r#"{"by":10,"do":"skip","f":"abc"}"#
        );
    }
}
