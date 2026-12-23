//! Blocking lists for websites in your language (Q-15): the ones Brave's catalogue names, read
//! 23 Dec 2026. Only those for the languages of this computer are downloaded.

pub const LISTS: &[(&[&str], &str, &str)] = &[
    (
        &["ar"],
        "lang-ar",
        "https://easylist-downloads.adblockplus.org/Liste_AR.txt",
    ),
    (&["bg"], "lang-bg", "https://stanev.org/abp/adblock_bg.txt"),
    (
        &["zh"],
        "lang-zh",
        "https://filters.adtidy.org/extension/ublock/filters/224.txt",
    ),
    (
        &["cs", "sk"],
        "lang-cs",
        "https://raw.githubusercontent.com/tomasko126/easylistczechandslovak/master/filters.txt",
    ),
    (
        &["nl"],
        "lang-nl",
        "https://filters.adtidy.org/extension/ublock/filters/8.txt",
    ),
    (&["et"], "lang-et", "https://ubo-et.lepik.io/list.txt"),
    (
        &["fi"],
        "lang-fi",
        "https://raw.githubusercontent.com/finnish-easylist-addition/finnish-easylist-addition/gh-pages/Finland_adb.txt",
    ),
    (
        &["fr"],
        "lang-fr",
        "https://filters.adtidy.org/extension/ublock/filters/16.txt",
    ),
    (
        &["de"],
        "lang-de",
        "https://easylist-downloads.adblockplus.org/easylistgermany.txt",
    ),
    (
        &["el"],
        "lang-el",
        "https://raw.githubusercontent.com/kargig/greek-adblockplus-filter/master/void-gr-filters.txt",
    ),
    (
        &["he"],
        "lang-he",
        "https://raw.githubusercontent.com/easylist/EasyListHebrew/master/EasyListHebrew.txt",
    ),
    (
        &["hi", "bn", "ta", "te", "ml", "mr", "gu", "kn", "pa"],
        "lang-in",
        "https://easylist-downloads.adblockplus.org/indianlist.txt",
    ),
    (
        &["hu"],
        "lang-hu",
        "https://cdn.jsdelivr.net/gh/hufilter/hufilter@gh-pages/hufilter-ublock.txt",
    ),
    (
        &["id"],
        "lang-id",
        "https://raw.githubusercontent.com/heradhis/indonesianadblockrules/master/subscriptions/abpindo.txt",
    ),
    (
        &["it"],
        "lang-it",
        "https://easylist-downloads.adblockplus.org/easylistitaly.txt",
    ),
    (
        &["ja"],
        "lang-ja",
        "https://filters.adtidy.org/extension/ublock/filters/7.txt",
    ),
    (
        &["ko"],
        "lang-ko",
        "https://cdn.jsdelivr.net/npm/@filteringdev/filterslists-ko@latest/dist/filterslist-uBlockOrigin-classic.txt",
    ),
    (
        &["lv"],
        "lang-lv",
        "https://raw.githubusercontent.com/Latvian-List/adblock-latvian/master/lists/latvian-list.txt",
    ),
    (
        &["lt"],
        "lang-lt",
        "https://raw.githubusercontent.com/EasyList-Lithuania/easylist_lithuania/master/easylistlithuania.txt",
    ),
    (
        &["nb", "nn", "no", "da", "is"],
        "lang-nordic",
        "https://raw.githubusercontent.com/DandelionSprout/adfilt/master/NorwegianList.txt",
    ),
    (
        &["fa"],
        "lang-fa",
        "https://raw.githubusercontent.com/MasterKia/PersianBlocker/main/PersianBlockerAds.txt",
    ),
    (
        &["pl"],
        "lang-pl",
        "https://raw.githubusercontent.com/MajkiIT/polish-ads-filter/master/polish-adblock-filters/adblock.txt",
    ),
    (
        &["ro"],
        "lang-ro",
        "https://raw.githubusercontent.com/tcptomato/ROad-Block/master/road-block-filters-light.txt",
    ),
    (
        &["ru", "uk", "be"],
        "lang-ru",
        "https://easylist-downloads.adblockplus.org/advblock.txt",
    ),
    (
        &["sl"],
        "lang-sl",
        "https://raw.githubusercontent.com/betterwebleon/slovenian-list/master/filters.txt",
    ),
    (
        &["es"],
        "lang-es",
        "https://easylist-downloads.adblockplus.org/easylistspanish.txt",
    ),
    (
        &["es", "pt"],
        "lang-pt",
        "https://filters.adtidy.org/extension/ublock/filters/9.txt",
    ),
    (
        &["sv"],
        "lang-sv",
        "https://raw.githubusercontent.com/lassekongo83/Frellwits-filter-lists/master/Frellwits-Swedish-Filter.txt",
    ),
    (
        &["th"],
        "lang-th",
        "https://raw.githubusercontent.com/easylist-thailand/easylist-thailand/master/subscription/easylist-thailand.txt",
    ),
    (
        &["tr"],
        "lang-tr",
        "https://filters.adtidy.org/extension/ublock/filters/13.txt",
    ),
    (
        &["vi"],
        "lang-vi",
        "https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn_ublock.txt",
    ),
];

/// The languages this computer is set to, as two-letter codes.
pub fn of_this_computer() -> Vec<String> {
    #[cfg(windows)]
    let names = vec![windows_locale()];
    // gettext's order; LANGUAGE is a list with colons.
    #[cfg(not(windows))]
    let names: Vec<String> = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG", "LC_TIME"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .collect();
    codes(&names)
}

#[cfg(windows)]
fn windows_locale() -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    let mut buffer = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: the buffer is as long as we say, and the call writes no more than that.
    let n = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..(n - 1).max(0) as usize])
}

fn codes(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names.iter().flat_map(|n| n.split(':')) {
        let code: String = name
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect::<String>()
            .to_ascii_lowercase();
        if (2..=3).contains(&code.len()) && !out.contains(&code) {
            out.push(code);
        }
    }
    out
}

/// The lists for these languages: file name and address.
pub fn wanted(languages: &[String]) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
    LISTS
        .iter()
        .filter(|(codes, _, _)| languages.iter().any(|l| codes.contains(&l.as_str())))
        .map(|(_, name, url)| (*name, *url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_read_from_system_names() {
        let names = ["de_DE.UTF-8:en_US", "C", "pt-BR", "de"].map(String::from);
        assert_eq!(codes(&names), ["de", "en", "pt"]);
        let got: Vec<_> = wanted(&codes(&names)).map(|(name, _)| name).collect();
        assert_eq!(got, ["lang-de", "lang-pt"]);
        assert_eq!(wanted(&["en".into()]).count(), 0);
    }
}
