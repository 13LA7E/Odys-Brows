//! The shortcuts at the top of the trail (N-04): which service each one opens. The names are the
//! choices in Settings > Appearance; `settings.rs` accepts exactly these.

use serde_json::Value;

/// (service, address).
type Service = (&'static str, &'static str);

/// (slot, setting, services). The first service is the default.
const SLOTS: &[(&str, &str, &[Service])] = &[
    (
        "mail",
        "railMail",
        &[
            ("Gmail", "https://mail.google.com/"),
            ("Outlook", "https://outlook.live.com/mail/"),
            ("Yahoo", "https://mail.yahoo.com/"),
            ("Proton", "https://mail.proton.me/"),
            ("iCloud", "https://www.icloud.com/mail/"),
        ],
    ),
    (
        "calendar",
        "railCalendar",
        &[
            ("Google", "https://calendar.google.com/"),
            ("Outlook", "https://outlook.live.com/calendar/"),
            ("Proton", "https://calendar.proton.me/"),
            ("iCloud", "https://www.icloud.com/calendar/"),
        ],
    ),
    (
        "notes",
        "railNotes",
        &[
            ("Built-in", "constellations://notes"),
            ("Keep", "https://keep.google.com/"),
            ("Notion", "https://www.notion.so/"),
            ("OneNote", "https://www.onenote.com/"),
        ],
    ),
    (
        "maps",
        "railMaps",
        &[
            ("Google", "https://maps.google.com/"),
            ("OpenStreetMap", "https://www.openstreetmap.org/"),
            ("Bing", "https://www.bing.com/maps"),
        ],
    ),
    (
        "ai",
        "railAi",
        &[
            ("Claude", "https://claude.ai/"),
            ("ChatGPT", "https://chatgpt.com/"),
            ("Gemini", "https://gemini.google.com/"),
            ("Copilot", "https://copilot.microsoft.com/"),
            ("Perplexity", "https://www.perplexity.ai/"),
            ("Mistral", "https://chat.mistral.ai/"),
        ],
    ),
];

/// A web address a shortcut may open: http or https, no spaces or control characters.
pub fn web_address(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 300
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && url.split('/').nth(2).is_some_and(|host| !host.is_empty())
}

/// What the shortcut `name` opens with these settings.
pub fn address(name: &str, settings: &Value) -> String {
    let name = name.to_lowercase();
    let custom = settings["railCustom"][name.as_str()]
        .as_str()
        .filter(|u| web_address(u));
    // Odysseus is the owner's own server when an address is given, else the chat page.
    if name == "odysseus" {
        return custom.unwrap_or("constellations://ai").to_string();
    }
    if name == "files" {
        return "constellations://files".to_string();
    }
    let Some((_, setting, services)) = SLOTS.iter().find(|s| s.0 == name) else {
        return "constellations://pinned".to_string();
    };
    let chosen = settings[*setting].as_str().unwrap_or_default();
    if chosen == "Custom"
        && let Some(url) = custom
    {
        return url.to_string();
    }
    services
        .iter()
        .find(|s| s.0 == chosen)
        .unwrap_or(&services[0])
        .1
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_chosen_service_or_custom_address_opens() {
        let s = json!({ "railMail": "Yahoo", "railAi": "Custom",
                        "railCustom": { "ai": "https://ai.example/x", "odysseus": "http://10.0.0.2:7000/" } });
        assert_eq!(address("Mail", &s), "https://mail.yahoo.com/");
        assert_eq!(address("ai", &s), "https://ai.example/x");
        assert_eq!(address("odysseus", &s), "http://10.0.0.2:7000/");
        assert_eq!(address("notes", &s), "constellations://notes");
        assert_eq!(address("odysseus", &json!({})), "constellations://ai");
        // Custom chosen without a usable address falls back to the first service.
        let bad = json!({ "railAi": "Custom", "railCustom": { "ai": "javascript:alert(1)" } });
        assert_eq!(address("ai", &bad), "https://claude.ai/");
    }

    #[test]
    fn only_web_addresses() {
        assert!(web_address("https://a.example/"));
        for bad in [
            "ftp://a/",
            "https://",
            "https:///x",
            "https://a b/",
            "file:///etc/passwd",
        ] {
            assert!(!web_address(bad), "{bad}");
        }
    }
}
