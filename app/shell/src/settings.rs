//! The one schema for every user setting (Stage F, "STORE").
//!
//! Every option lives here once: its key, its allowed values and its default. Loading and saving
//! both go through [`normalize`], so whatever is in `settings.json` (an old version, a hand edit,
//! a half-written file) becomes a complete, valid settings object: unknown keys are dropped and an
//! invalid or missing value falls back to its default. It never fails and never panics.
//!
//! Adding an option = add one `Field` below, add its default to `DEFAULT_SETTINGS` in
//! `ui/settings.js` (a test checks the two agree), and use `state.settings.<key>` in the UI.

use serde_json::{Map, Value, json};

/// What values a setting may hold. `FloatRange` and `Text` are used by the later Stage F options
/// (sliders, names); they are tested here already.
#[allow(dead_code)]
pub enum Kind {
    /// One of these strings.
    Choice(&'static [&'static str]),
    Bool,
    /// One of these whole numbers.
    IntChoice(&'static [i64]),
    /// A whole number in this range (inclusive).
    IntRange(i64, i64),
    /// A number in this range (inclusive).
    FloatRange(f64, f64),
    /// Text up to this many characters.
    Text(usize),
    /// Anything else: returns the cleaned value, or `None` to use the default.
    Custom(fn(&Value) -> Option<Value>),
}

pub struct Field {
    pub key: &'static str,
    pub kind: Kind,
    pub default: fn() -> Value,
}

/// Search engines, by the name shown in Settings (and used as the value).
pub const SEARCH_ENGINES: &[&str] = &[
    "DuckDuckGo",
    "Google",
    "Brave",
    "Bing",
    "Startpage",
    "Ecosia",
    "Custom",
];

/// A custom engine: `{ name, url }`. The URL must be http(s) and contain `%s` or `{query}` where
/// the search words go; otherwise the whole thing is reset (never run anything from settings).
fn clean_custom_engine(v: &Value) -> Option<Value> {
    let o = v.as_object()?;
    let name: String = o
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(40)
        .collect();
    let url = o.get("url").and_then(Value::as_str).unwrap_or("").trim();
    if url.is_empty() {
        return Some(json!({ "name": name.trim(), "url": "" }));
    }
    let scheme_ok = url.starts_with("https://") || url.starts_with("http://");
    let placeholder = url.contains("%s") || url.contains("{query}");
    if url.len() > 400 || !scheme_ok || !placeholder || url.chars().any(char::is_control) {
        return None;
    }
    Some(json!({ "name": name.trim(), "url": url }))
}

/// Where the stars of the shortcuts stand, for those that were moved (G6).
fn clean_rail_places(v: &Value) -> Option<Value> {
    let o = v.as_object()?;
    let names = [
        "Mail", "Calendar", "Notes", "Files", "Maps", "AI", "Odysseus",
    ];
    let places = names.iter().filter_map(|name| {
        let place = o.get(*name)?.as_u64().filter(|p| *p < 600)?;
        Some((name.to_string(), json!(place)))
    });
    Some(Value::Object(places.collect()))
}

/// The place for "Fixed place": `{ name, latitude, longitude, accuracy }`, degrees and metres. `{}` when
/// there is none; one that can not be right is dropped as a whole.
fn clean_place(v: &Value) -> Option<Value> {
    let o = v.as_object()?;
    let number = |key: &str, from: f64, to: f64| {
        o.get(key)
            .and_then(Value::as_f64)
            .filter(|n| (from..=to).contains(n))
    };
    let name: String = o
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    Some(json!({
        "name": name.trim(),
        "latitude": number("latitude", -90.0, 90.0)?,
        "longitude": number("longitude", -180.0, 180.0)?,
        "accuracy": number("accuracy", 1.0, 100_000.0)?,
    }))
}

/// Colours of a theme, in the order the editor shows them.
pub const THEME_COLOURS: &[&str] = &["bg", "surface", "panel", "text", "accent", "star"];

fn is_hex6(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Your own themes: `{ id: { name, bg, surface, panel, text, accent, star } }` with `#rrggbb`
/// colours. At most 12; an entry with a bad id, name or colour is dropped (never trust a pasted file).
fn clean_custom_themes(v: &Value) -> Option<Value> {
    let o = v.as_object()?;
    let mut out = Map::new();
    for (id, t) in o {
        if out.len() >= 12 {
            break;
        }
        let id_ok = !id.is_empty()
            && id.len() <= 24
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        let Some(t) = t.as_object().filter(|_| id_ok) else {
            continue;
        };
        let name: String = t
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control())
            .take(30)
            .collect();
        let name = name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let mut clean = Map::new();
        clean.insert("name".into(), json!(name));
        let mut ok = true;
        for k in THEME_COLOURS {
            match t.get(*k).and_then(Value::as_str) {
                Some(c) if is_hex6(c) => {
                    clean.insert((*k).into(), json!(c.to_ascii_lowercase()));
                }
                _ => ok = false,
            }
        }
        if ok {
            out.insert(id.clone(), Value::Object(clean));
        }
    }
    Some(Value::Object(out))
}

/// The names of the accent colours (their values are in ui/tokens.css).
const ACCENTS: &[&str] = &["Sea", "Mint", "Lilac", "Amber", "Rose"];
const SPACES: [&str; 3] = ["Home", "Work", "Personal"];

/// Q-48: the name and look of each space. An empty accent or theme means "as everywhere".
fn clean_spaces(v: &Value) -> Option<Value> {
    let list = v.as_array()?;
    let spaces = SPACES.iter().enumerate().map(|(i, standard)| {
        let text = |key: &str, max: usize| -> String {
            let given = list.get(i).and_then(|s| s.get(key)).and_then(Value::as_str);
            let plain = given.unwrap_or("").chars().filter(|c| !c.is_control());
            let short: String = plain.take(max).collect();
            short.trim().to_string()
        };
        let name = Some(text("name", 20)).filter(|n| !n.is_empty());
        let accent = Some(text("accent", 20)).filter(|a| ACCENTS.contains(&a.as_str()));
        json!({
            "name": name.unwrap_or_else(|| standard.to_string()),
            "accent": accent.unwrap_or_default(),
            "theme": text("theme", 40),
        })
    });
    Some(Value::Array(spaces.collect()))
}

/// Ids of the extensions pinned to the notch: at most 24 short plain strings.
fn clean_pinned(v: &Value) -> Option<Value> {
    let list = v.as_array()?;
    let mut out: Vec<Value> = Vec::new();
    for item in list {
        let Some(id) = item.as_str() else { continue };
        if id.is_empty() || id.chars().count() > 64 || id.chars().any(char::is_control) {
            continue;
        }
        if out.len() < 24 && !out.iter().any(|x| x == id) {
            out.push(json!(id));
        }
    }
    Some(Value::Array(out))
}

fn fields() -> Vec<Field> {
    vec![
        // --- Sky (AUDIT-36 adds more)
        Field {
            key: "stars",
            kind: Kind::Choice(&["Off", "Still", "Drifting"]),
            default: || json!("Still"),
        },
        Field {
            key: "shootingStars",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "starsFollowCursor",
            kind: Kind::Bool,
            default: || json!(true),
        },
        // The look that all apps share goes over the four above and the accent, and is never
        // saved here (`system_look`). Linux only; elsewhere this does nothing.
        Field {
            key: "matchSystem",
            kind: Kind::Bool,
            default: || json!(false),
        },
        // --- Location (G-02; Linux only, elsewhere Chromium asks the system's own service and
        // this does nothing)
        Field {
            key: "locationSource",
            kind: Kind::Choice(&["Off", "Automatic", "Fixed place"]),
            default: || json!("Off"),
        },
        Field {
            key: "locationPlace",
            kind: Kind::Custom(clean_place),
            default: || json!({}),
        },
        // --- Updates
        Field {
            key: "autoUpdateCheck",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "updateUrl",
            kind: Kind::Text(300),
            default: || json!(""),
        },
        // --- Assistant
        Field {
            key: "aiTools",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "aiControl",
            kind: Kind::Bool,
            default: || json!(true),
        },
        // --- Extensions pinned to the notch
        Field {
            key: "pinnedExtensions",
            kind: Kind::Custom(clean_pinned),
            default: || json!([]),
        },
        // --- Motion (AUDIT-42)
        Field {
            key: "reduceMotion",
            kind: Kind::Choice(&["Auto", "On", "Off"]),
            default: || json!("Auto"),
        },
        Field {
            key: "glass",
            kind: Kind::Choice(&["Full", "Light", "Off"]),
            default: || json!("Light"),
        },
        // --- Interface options (AUDIT-39)
        Field {
            key: "radius",
            kind: Kind::Choice(&["Sharp", "Default", "Round"]),
            default: || json!("Default"),
        },
        Field {
            key: "uiScale",
            kind: Kind::Choice(&["90%", "100%", "110%", "125%"]),
            default: || json!("100%"),
        },
        Field {
            key: "showNavButtons",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "showReload",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "showGuideBar",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "floatingRail",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "answerFont",
            kind: Kind::Choice(&["Sans", "Serif", "Mono"]),
            default: || json!("Sans"),
        },
        Field {
            key: "answerSize",
            kind: Kind::Choice(&["Small", "Default", "Large"]),
            default: || json!("Default"),
        },
        Field {
            key: "answerWidth",
            kind: Kind::Choice(&["Narrow", "Default", "Wide"]),
            default: || json!("Default"),
        },
        // --- Sky options (AUDIT-36)
        Field {
            key: "skyDensity",
            kind: Kind::Choice(&["25%", "50%", "75%", "100%"]),
            default: || json!("100%"),
        },
        Field {
            key: "skySpeed",
            kind: Kind::Choice(&["Slow", "Normal", "Fast"]),
            default: || json!("Normal"),
        },
        Field {
            key: "cometRate",
            kind: Kind::Choice(&["Rare", "Normal", "Often"]),
            default: || json!("Normal"),
        },
        Field {
            key: "lowPower",
            kind: Kind::Bool,
            default: || json!(false),
        },
        // --- Appearance
        Field {
            key: "accent",
            kind: Kind::Choice(ACCENTS),
            default: || json!("Sea"),
        },
        Field {
            key: "spaces",
            kind: Kind::Custom(clean_spaces),
            default: || clean_spaces(&json!([])).unwrap_or_default(),
        },
        // --- Shortcuts at the top of the trail (N-04; the services are listed in rail.rs)
        Field {
            key: "railMail",
            kind: Kind::Choice(&[
                "Gmail", "Outlook", "Yahoo", "Proton", "iCloud", "Custom", "Off",
            ]),
            default: || json!("Gmail"),
        },
        Field {
            key: "railCalendar",
            kind: Kind::Choice(&["Google", "Outlook", "Proton", "iCloud", "Custom", "Off"]),
            default: || json!("Google"),
        },
        Field {
            key: "railNotes",
            kind: Kind::Choice(&["Built-in", "Keep", "Notion", "OneNote", "Custom", "Off"]),
            default: || json!("Built-in"),
        },
        Field {
            key: "railMaps",
            kind: Kind::Choice(&["Google", "OpenStreetMap", "Bing", "Custom", "Off"]),
            default: || json!("Google"),
        },
        Field {
            key: "railAi",
            kind: Kind::Choice(&[
                "Claude",
                "ChatGPT",
                "Gemini",
                "Copilot",
                "Perplexity",
                "Mistral",
                "Custom",
                "Off",
            ]),
            default: || json!("Claude"),
        },
        Field {
            key: "railOdysseus",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "railCustom",
            kind: Kind::Custom(clean_rail_custom),
            default: || json!({}),
        },
        Field {
            key: "railPlaces",
            kind: Kind::Custom(clean_rail_places),
            default: || json!({}),
        },
        Field {
            key: "translateTo",
            kind: Kind::Choice(crate::translate::LANGUAGES),
            default: || json!("English"),
        },
        Field {
            key: "translateWith",
            kind: Kind::Choice(&["Built-in", "Local AI"]),
            default: || json!("Built-in"),
        },
        Field {
            key: "readingSize",
            kind: Kind::IntRange(0, 5),
            default: || json!(1),
        },
        Field {
            key: "readingLight",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "helmPosition",
            kind: Kind::Choice(&["Bottom", "Bottom left", "Bottom right", "Top", "Top left"]),
            default: || json!("Bottom"),
        },
        Field {
            key: "windowButtons",
            kind: Kind::Choice(&["Default", "Windows", "Breeze", "Circles"]),
            default: || json!("Default"),
        },
        Field {
            key: "tabIcons",
            kind: Kind::Choice(&["Stars", "Site icons"]),
            default: || json!("Stars"),
        },
        Field {
            key: "trail",
            kind: Kind::Choice(&["Narrow", "Wide"]),
            default: || json!("Narrow"),
        },
        // --- Themes (AUDIT-35): the preset name or the id of one of your own themes
        Field {
            key: "theme",
            kind: Kind::Text(40),
            default: || json!("Default"),
        },
        Field {
            key: "customThemes",
            kind: Kind::Custom(clean_custom_themes),
            default: || json!({}),
        },
        // --- New tab (AUDIT-37)
        Field {
            key: "showClock",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "clockFormat",
            kind: Kind::Choice(&["24-hour", "12-hour"]),
            default: || json!("24-hour"),
        },
        Field {
            key: "showGreeting",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "greetingName",
            kind: Kind::Text(30),
            default: || json!(""),
        },
        Field {
            key: "showTrailHint",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "wallpaperDim",
            kind: Kind::Choice(&["0%", "20%", "40%", "60%", "80%"]),
            default: || json!("40%"),
        },
        Field {
            key: "wallpaperBlur",
            kind: Kind::Choice(&["Off", "Light", "Medium", "Strong"]),
            default: || json!("Off"),
        },
        // --- General (AUDIT-38)
        Field {
            key: "searchEngine",
            kind: Kind::Choice(SEARCH_ENGINES),
            default: || json!("DuckDuckGo"),
        },
        Field {
            key: "customEngine",
            kind: Kind::Custom(clean_custom_engine),
            default: || json!({ "name": "", "url": "" }),
        },
        Field {
            key: "windowStart",
            kind: Kind::Choice(&["Maximised", "Normal size"]),
            default: || json!("Maximised"),
        },
        Field {
            key: "startup",
            kind: Kind::Choice(&["Restore tabs", "New tab"]),
            default: || json!("Restore tabs"),
        },
        Field {
            key: "linkTarget",
            kind: Kind::Choice(&["New tab", "Same tab"]),
            default: || json!("New tab"),
        },
        Field {
            key: "connections",
            // 0 decides by itself. 8 was the fixed number until 0.1.7 and falls back to that.
            kind: Kind::IntChoice(&[0, 1, 4, 16, 32]),
            default: || json!(0),
        },
        // --- Downloads (Q-31, Q-33)
        Field {
            key: "webpToJpg",
            kind: Kind::Bool,
            default: || json!(true),
        },
        // Empty: the system's folder. Only the shell writes it, from the system's window.
        Field {
            key: "downloadFolder",
            kind: Kind::Text(1000),
            default: || json!(""),
        },
        Field {
            key: "askWhereToSave",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "sortDownloads",
            kind: Kind::Bool,
            default: || json!(false),
        },
        // Kilobytes a second for all large files together; 0 is no limit.
        Field {
            key: "downloadLimit",
            kind: Kind::IntChoice(&[0, 256, 512, 1024, 2048, 5120, 10240, 25600]),
            default: || json!(0),
        },
        // Large files fetched at the same time; 0 is all of them.
        Field {
            key: "downloadsAtOnce",
            kind: Kind::IntChoice(&[0, 1, 2, 3, 5]),
            default: || json!(0),
        },
        // --- Extensions (N-11)
        Field {
            key: "updateExtensions",
            kind: Kind::Bool,
            default: || json!(true),
        },
        // --- What other programs may ask (S-04). Never on by itself.
        Field {
            key: "programsSeeTabs",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "programsSeeHistory",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "programsSeeDownloads",
            kind: Kind::Bool,
            default: || json!(false),
        },
        // --- Devices (M-03b): open tabs are shown on, and sent to, the paired ones.
        Field {
            key: "syncTabs",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "syncBookmarks",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "syncHistory",
            kind: Kind::Bool,
            default: || json!(true),
        },
        // --- Performance (N-10)
        Field {
            key: "batterySaver",
            kind: Kind::Choice(&["Off", "On battery", "Always"]),
            default: || json!("On battery"),
        },
        Field {
            key: "memoryLimit",
            kind: Kind::IntChoice(&[0, 1024, 2048, 4096, 8192]),
            default: || json!(0),
        },
        Field {
            key: "cpuCores",
            kind: Kind::IntRange(0, 256),
            default: || json!(0),
        },
        // --- Tabs
        Field {
            key: "sleepMinutes",
            kind: Kind::IntRange(0, 1440),
            default: || json!(10),
        },
        // --- Keyboard shortcuts (AUDIT-41): { command id: [combo, ...] }, only the ones you changed
        Field {
            key: "shortcuts",
            kind: Kind::Custom(crate::shortcuts::sanitize_custom),
            default: || json!({}),
        },
        // --- Privacy (AUDIT-40)
        Field {
            key: "shieldsEnabled",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "hideCookieNotices",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "warnDangerousSites",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "globalPrivacyControl",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "httpsOnly",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "blockThirdPartyCookies",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "cleanLinks",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "hideLocalAddress",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "fingerprintProtection",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "secureDns",
            kind: Kind::Choice(&["Automatic", "Cloudflare", "Quad9", "Mullvad", "Off"]),
            default: || json!("Automatic"),
        },
        Field {
            key: "clearHistoryOnExit",
            kind: Kind::Bool,
            default: || json!(false),
        },
        Field {
            key: "clearSiteDataOnExit",
            kind: Kind::Bool,
            default: || json!(false),
        },
        // --- Passwords
        Field {
            key: "offerSavePasswords",
            kind: Kind::Bool,
            default: || json!(true),
        },
        Field {
            key: "autofillPasswords",
            kind: Kind::Bool,
            default: || json!(true),
        },
    ]
}

/// The custom addresses of the trail's shortcuts: known slots and web addresses only.
fn clean_rail_custom(v: &Value) -> Option<Value> {
    let mut out = Map::new();
    for slot in ["mail", "calendar", "notes", "maps", "ai", "odysseus"] {
        if let Some(url) = v.get(slot).and_then(Value::as_str)
            && crate::rail::web_address(url)
        {
            out.insert(slot.to_string(), json!(url));
        }
    }
    v.is_object().then_some(Value::Object(out))
}

/// The default value of every setting.
pub fn defaults() -> Value {
    let mut m = Map::new();
    for f in fields() {
        m.insert(f.key.to_string(), (f.default)());
    }
    Value::Object(m)
}

/// The options that protect the user. A private window keeps nothing and otherwise starts from the
/// defaults, but it must never protect less than the normal one.
const PROTECTION: &[&str] = &[
    "globalPrivacyControl",
    "httpsOnly",
    "blockThirdPartyCookies",
    "cleanLinks",
    "hideLocalAddress",
    "fingerprintProtection",
    "secureDns",
    "warnDangerousSites",
    "hideCookieNotices",
];

/// How files are fetched and where they go, and how the window opens: the same in a private window.
const SAME_IN_PRIVATE: &[&str] = &[
    "windowStart",
    "connections",
    "webpToJpg",
    "downloadFolder",
    "askWhereToSave",
    "sortDownloads",
    "downloadLimit",
    "downloadsAtOnce",
    "locationSource",
    "locationPlace",
];

/// A private window's settings: the defaults with the user's own protection and download options.
pub fn for_private(saved: &Value) -> Value {
    let mut out = defaults();
    let saved = normalize(saved);
    for key in PROTECTION.iter().chain(SAME_IN_PRIVATE) {
        out[*key] = saved[*key].clone();
    }
    out
}

/// Whether the window opens maximised. `--window=normal` or `--window=maximised` goes before the
/// setting (the live checks measure a window of a known size).
pub fn opens_maximised(mut args: impl Iterator<Item = String>, s: &Value) -> bool {
    match args.find_map(|a| a.strip_prefix("--window=").map(str::to_string)) {
        Some(size) => size != "normal",
        None => s["windowStart"] != "Normal size",
    }
}

/// What the engine is told about privacy.
pub fn privacy_options(s: &Value) -> engine_cef::PrivacyOptions {
    engine_cef::PrivacyOptions {
        https_only: s["httpsOnly"] == true,
        block_third_party_cookies: s["blockThirdPartyCookies"] == true,
        hide_local_address: s["hideLocalAddress"] == true,
        do_not_track: s["globalPrivacyControl"] != false,
        secure_dns: match s["secureDns"].as_str().unwrap_or("Automatic") {
            // Addresses from the services' own pages; the same ones Chromium lists.
            "Cloudflare" => Some("https://chrome.cloudflare-dns.com/dns-query".into()),
            "Quad9" => Some("https://dns.quad9.net/dns-query".into()),
            "Mullvad" => Some("https://dns.mullvad.net/dns-query".into()),
            "Off" => Some(String::new()),
            _ => None,
        },
    }
}

/// The keys of the schema (for the test that compares them with the UI's defaults).
#[cfg(test)]
pub fn keys() -> Vec<&'static str> {
    fields().iter().map(|f| f.key).collect()
}

fn valid(kind: &Kind, v: &Value) -> Option<Value> {
    match kind {
        Kind::Choice(opts) => v.as_str().filter(|s| opts.contains(s)).map(|s| json!(s)),
        Kind::Bool => v.as_bool().map(|b| json!(b)),
        Kind::IntChoice(opts) => v.as_i64().filter(|n| opts.contains(n)).map(|n| json!(n)),
        Kind::IntRange(lo, hi) => v
            .as_i64()
            .filter(|n| (lo..=hi).contains(&n))
            .map(|n| json!(n)),
        Kind::FloatRange(lo, hi) => v
            .as_f64()
            .filter(|n| n.is_finite() && *n >= *lo && *n <= *hi)
            .map(|n| json!(n)),
        Kind::Text(max) => v
            .as_str()
            .filter(|s| s.chars().count() <= *max && !s.chars().any(char::is_control))
            .map(|s| json!(s)),
        Kind::Custom(f) => f(v),
    }
}

/// Turns anything into a complete, valid settings object.
pub fn normalize(input: &Value) -> Value {
    let given = input.as_object();
    let mut out = Map::new();
    for f in fields() {
        let v = given
            .and_then(|o| o.get(f.key))
            .and_then(|v| valid(&f.kind, v))
            .unwrap_or_else(|| (f.default)());
        out.insert(f.key.to_string(), v);
    }
    // A custom engine without a usable URL can't be the chosen engine.
    let custom_ok = out["customEngine"]["url"]
        .as_str()
        .is_some_and(|u| !u.is_empty());
    if out["searchEngine"] == "Custom" && !custom_ok {
        out.insert("searchEngine".into(), json!("DuckDuckGo"));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_complete() {
        let d = defaults();
        assert_eq!(normalize(&d), d, "defaults must normalise to themselves");
        for k in keys() {
            assert!(d.get(k).is_some(), "{k} has a default");
        }
    }

    #[test]
    fn the_window_opens_maximised_unless_told_otherwise() {
        let opens = |args: &[&str], s: Value| {
            opens_maximised(args.iter().map(|a| a.to_string()), &normalize(&s))
        };
        let normal = json!({ "windowStart": "Normal size" });
        assert!(opens(&[], json!({})));
        assert!(!opens(&[], normal.clone()));
        assert!(!opens(&["x", "--window=normal"], json!({})));
        assert!(opens(&["--window=maximised"], normal));
    }

    #[test]
    fn spaces_are_cleaned_one_by_one() {
        let given = json!({ "spaces": [
            { "name": "  Study\n ", "accent": "Mint", "theme": "Ember", "extra": 1 },
            { "name": " ", "accent": "red; x", "theme": 5 },
        ] });
        let standard = |name: &str| json!({ "name": name, "accent": "", "theme": "" });
        assert_eq!(
            normalize(&given)["spaces"],
            json!([
                { "name": "Study", "accent": "Mint", "theme": "Ember" },
                standard("Work"),
                standard("Personal"),
            ])
        );
        let long = json!({ "spaces": [{ "name": "x".repeat(99) }] });
        assert_eq!(normalize(&long)["spaces"][0]["name"], "x".repeat(20));
    }

    #[test]
    fn anything_becomes_valid_settings() {
        for junk in [json!(null), json!(42), json!("x"), json!([1, 2]), json!({})] {
            assert_eq!(normalize(&junk), defaults());
        }
    }

    #[test]
    fn every_value_round_trips_through_save_and_reload() {
        let custom = json!({
            "stars": "Drifting", "shootingStars": true, "starsFollowCursor": false, "matchSystem": true, "locationSource": "Fixed place", "locationPlace": { "name": "Harbour", "latitude": 10.5, "longitude": -20.25, "accuracy": 5000.0 },
            "accent": "Rose", "spaces": [{ "name": "Home", "accent": "", "theme": "" }, { "name": "Study", "accent": "Mint", "theme": "Ember" }, { "name": "Personal", "accent": "", "theme": "Default" }], "tabIcons": "Site icons", "windowButtons": "Breeze", "helmPosition": "Top left", "translateTo": "German", "translateWith": "Local AI", "readingSize": 3, "readingLight": true, "railMail": "Yahoo", "railCalendar": "Off", "railNotes": "Notion", "railMaps": "OpenStreetMap", "railAi": "Custom", "railOdysseus": false, "railCustom": { "ai": "https://example.com/ai" }, "railPlaces": { "Mail": 9, "AI": 0 }, "trail": "Wide", "searchEngine": "Custom",
            "customEngine": { "name": "Mine", "url": "https://example.com/?q=%s" },
            "programsSeeTabs": true, "programsSeeHistory": true, "programsSeeDownloads": true,
            "syncTabs": false, "syncBookmarks": false, "syncHistory": false,
            "startup": "New tab", "windowStart": "Normal size", "linkTarget": "Same tab", "connections": 16, "webpToJpg": false, "downloadFolder": "/data/files", "askWhereToSave": true, "sortDownloads": true, "downloadLimit": 2048, "downloadsAtOnce": 3,
            "sleepMinutes": 0, "globalPrivacyControl": false, "httpsOnly": true, "blockThirdPartyCookies": true, "cleanLinks": false, "hideLocalAddress": true, "fingerprintProtection": true, "secureDns": "Quad9", "shieldsEnabled": false, "warnDangerousSites": false, "hideCookieNotices": false, "clearHistoryOnExit": true,
            "clearSiteDataOnExit": true, "updateExtensions": false, "batterySaver": "Always", "memoryLimit": 2048, "cpuCores": 4, "showClock": false, "clockFormat": "12-hour", "showGreeting": false, "greetingName": "Sam", "showTrailHint": false, "wallpaperDim": "60%", "wallpaperBlur": "Light", "reduceMotion": "On", "glass": "Full", "pinnedExtensions": ["abc"], "autoUpdateCheck": false, "updateUrl": "https://example.com/latest.json", "aiTools": false, "aiControl": false, "radius": "Round", "uiScale": "110%", "showNavButtons": false, "showReload": false, "showGuideBar": false, "floatingRail": true, "answerFont": "Mono", "answerSize": "Large", "answerWidth": "Wide", "skyDensity": "50%", "skySpeed": "Fast", "cometRate": "Rare", "lowPower": true, "theme": "Void", "customThemes": { "mine": { "name": "Mine", "bg": "#000000", "surface": "#111111", "panel": "#0a0a0a", "text": "#eeeeee", "accent": "#ff8800", "star": "#ffffff" } }, "shortcuts": { "reload": ["Ctrl+K"] }, "offerSavePasswords": false, "autofillPasswords": false
        });
        let once = normalize(&custom);
        assert_eq!(once, custom);
        let text = serde_json::to_string(&once).unwrap();
        assert_eq!(normalize(&serde_json::from_str(&text).unwrap()), custom);
    }

    #[test]
    fn a_private_window_keeps_the_protection_and_nothing_else() {
        let p = for_private(&json!({
            "httpsOnly": true, "secureDns": "Quad9", "cleanLinks": false,
            "accent": "Rose", "greetingName": "Sam", "shieldsEnabled": false
        }));
        assert_eq!(p["httpsOnly"], true);
        assert_eq!(p["secureDns"], "Quad9");
        assert_eq!(p["cleanLinks"], false);
        assert_eq!(p["accent"], "Sea");
        assert_eq!(p["greetingName"], "");
        assert_eq!(p["shieldsEnabled"], true, "Shields are always on there");
        assert_eq!(for_private(&json!("junk")), defaults());
    }

    #[test]
    fn invalid_values_fall_back_to_the_default_one_by_one() {
        let bad = json!({
            "stars": "Sparkly", "shootingStars": "yes", "accent": 7, "trail": null,
            "searchEngine": "Nope", "startup": "NewTab", "linkTarget": "Both",
            "connections": 3, "sleepMinutes": 99999, "offerSavePasswords": 1,
            "starsFollowCursor": false, "unknownKey": "dropped"
        });
        let n = normalize(&bad);
        let d = defaults();
        for k in [
            "stars",
            "shootingStars",
            "accent",
            "trail",
            "searchEngine",
            "startup",
            "linkTarget",
            "connections",
            "sleepMinutes",
            "offerSavePasswords",
        ] {
            assert_eq!(n[k], d[k], "{k} falls back");
        }
        assert_eq!(
            n["starsFollowCursor"],
            json!(false),
            "a valid value next to bad ones is kept"
        );
        assert!(n.get("unknownKey").is_none(), "unknown keys are dropped");
    }

    #[test]
    fn custom_search_engine_is_checked() {
        let ok = |url: &str| {
            normalize(
                &json!({ "searchEngine": "Custom", "customEngine": { "name": "X", "url": url } }),
            )
        };
        assert_eq!(ok("https://e.test/search?q=%s")["searchEngine"], "Custom");
        assert_eq!(ok("http://e.test/?q={query}")["searchEngine"], "Custom");
        for bad in [
            "javascript:alert(1)%s",
            "ftp://e.test/?q=%s",
            "https://e.test/?q=",
            "file:///c:/%s",
            "https://e.test/\n%s",
        ] {
            let n = ok(bad);
            assert_eq!(n["searchEngine"], "DuckDuckGo", "{bad} is rejected");
            assert_eq!(n["customEngine"]["url"], "", "{bad} is cleared");
        }
        // Custom chosen but no URL at all
        assert_eq!(
            normalize(&json!({ "searchEngine": "Custom" }))["searchEngine"],
            "DuckDuckGo"
        );
    }

    #[test]
    fn custom_themes_are_checked() {
        let good = json!({ "name": " Dusk ", "bg": "#000000", "surface": "#111111", "panel": "#0A0A0A",
            "text": "#EEEEEE", "accent": "#ff8800", "star": "#ffffff" });
        let mut bad_colour = good.clone();
        bad_colour["accent"] = json!("red; background:url(x)");
        let mut missing = good.clone();
        missing.as_object_mut().unwrap().remove("star");
        let mut no_name = good.clone();
        no_name["name"] = json!("  ");
        let n = normalize(&json!({ "customThemes": {
            "dusk": good, "Bad Id!": good, "c1": bad_colour, "c2": missing, "c3": no_name, "c4": 5 } }));
        let t = n["customThemes"].as_object().unwrap();
        assert_eq!(t.len(), 1, "{t:?}");
        assert_eq!(t["dusk"]["name"], "Dusk");
        assert_eq!(t["dusk"]["panel"], "#0a0a0a", "colours are lower-cased");
        let many: serde_json::Map<String, Value> =
            (0..20).map(|i| (format!("t{i}"), good.clone())).collect();
        assert_eq!(
            normalize(&json!({ "customThemes": many }))["customThemes"]
                .as_object()
                .unwrap()
                .len(),
            12
        );
        assert_eq!(
            normalize(&json!({ "customThemes": "x" }))["customThemes"],
            json!({})
        );
    }

    #[test]
    fn the_ui_defaults_match_the_schema() {
        // ui/settings.js DEFAULT_SETTINGS must list every key with the same simple default.
        let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/settings.js");
        let src = std::fs::read_to_string(ui).unwrap();
        let start = src
            .find("export const DEFAULT_SETTINGS = {")
            .expect("DEFAULT_SETTINGS");
        let block = &src[start..start + src[start..].find("};").unwrap()];
        let d = defaults();
        for k in keys() {
            let line = block
                .lines()
                .find(|l| l.trim_start().starts_with(&format!("{k}:")))
                .unwrap_or_else(|| panic!("{k} missing from DEFAULT_SETTINGS in ui/settings.js"));
            if let Some(expected) = d[k].as_str() {
                assert!(
                    line.contains(&format!("'{expected}'")),
                    "{k}: UI default differs ({line})"
                );
            } else if d[k].is_boolean() || d[k].is_number() {
                let lit = d[k].to_string();
                assert!(
                    line.split(':')
                        .nth(1)
                        .unwrap()
                        .trim_start()
                        .starts_with(&lit),
                    "{k}: UI default differs ({line})"
                );
            }
        }
    }

    #[test]
    fn a_fixed_place_is_right_or_there_is_none() {
        let good = json!({ "name": " Harbour\n", "latitude": 10.5, "longitude": -20, "accuracy": 50, "more": 1 });
        assert_eq!(
            normalize(&json!({ "locationPlace": good }))["locationPlace"],
            json!({ "name": "Harbour", "latitude": 10.5, "longitude": -20.0, "accuracy": 50.0 })
        );
        for (key, value) in [
            ("latitude", json!(90.1)),
            ("latitude", json!("10")),
            ("longitude", json!(-181)),
            ("accuracy", json!(0)),
            ("accuracy", json!(null)),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert_eq!(
                normalize(&json!({ "locationPlace": bad }))["locationPlace"],
                json!({})
            );
        }
    }
}
