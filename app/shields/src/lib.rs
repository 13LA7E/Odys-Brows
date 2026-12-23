//! Built-in ad and tracker blocking (Shields), powered by `adblock-rust`.
//!
//! Handles filter list caching and updating, network request interception,
//! per-site allowlist exceptions, and cosmetic filtering (P5-01 / EDGE_CASES §8).

mod detours;
mod disguised;
mod languages;
pub mod links;

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::Resource;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

pub const DEFAULT_FILTER_RULES: &str = r#"
! Built-in baseline rules for immediate startup protection
! Google's cookie page waits for this request before it moves on: "Reject all" did nothing without it.
@@||play.google.com/log^$domain=consent.google.com|consent.youtube.com
! YouTube's ads inside the page (the feed, search results, the side list), whatever list is loaded.
youtube.com##ytd-ad-slot-renderer
youtube.com##ytd-in-feed-ad-layout-renderer
youtube.com##ytd-display-ad-renderer
youtube.com##ytd-promoted-sparkles-web-renderer
youtube.com##ytd-promoted-video-renderer
youtube.com##ytd-banner-promo-renderer
youtube.com##ytd-rich-item-renderer:has(ytd-ad-slot-renderer)
youtube.com##ytd-rich-item-renderer:has(ytd-in-feed-ad-layout-renderer)
youtube.com###masthead-ad
||google-analytics.com^$third-party
||googletagmanager.com^$third-party
||doubleclick.net^$third-party
||adservice.google.com^$third-party
||adnxs.com^$third-party
||advertising.com^$third-party
||criteo.com^$third-party
||facebook.net^$third-party
||scorecardresearch.com^$third-party
||quantserve.com^$third-party
||adroll.com^$third-party
||outbrain.com^$third-party
||taboola.com^$third-party
||moatads.com^$third-party
||popads.net^$third-party
||smartadserver.com^$third-party
||rubiconproject.com^$third-party
||pubmatic.com^$third-party
||amazon-adsystem.com^$third-party
||adcolony.com^$third-party
||unityads.unity3d.com^$third-party
||applovin.com^$third-party
||vungle.com^$third-party
||chartboost.com^$third-party
||inmobi.com^$third-party
||ironsrc.com^$third-party
"#;

mod ubo;

/// One filter list. `trusted` lists may use uBlock's trusted scriptlets.
struct List {
    name: &'static str,
    url: &'static str,
    trusted: bool,
    /// Lists that change within the day are fetched twice a day, the rest every four days.
    daily: bool,
}

macro_rules! list {
    ($name:literal, $url:expr, $trusted:literal) => {
        List {
            name: $name,
            url: $url,
            trusted: $trusted,
            daily: false,
        }
    };
    ($name:literal, $url:expr, $trusted:literal, daily) => {
        List {
            name: $name,
            url: $url,
            trusted: $trusted,
            daily: true,
        }
    };
}

macro_rules! ubo_list {
    ($file:literal) => {
        concat!(
            "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/",
            $file
        )
    };
}

macro_rules! brave_list {
    ($file:literal) => {
        concat!(
            "https://raw.githubusercontent.com/brave/adblock-lists/master/",
            $file
        )
    };
}

/// What Brave ships as its default and privacy lists (its `list_catalog.json`, read 16 Dec 2026),
/// plus Peter Lowe's. Downloaded on this machine, never shipped with the app.
const LISTS: &[List] = &[
    list!(
        "easylist",
        "https://easylist.to/easylist/easylist.txt",
        false
    ),
    list!(
        "easyprivacy",
        "https://easylist.to/easylist/easyprivacy.txt",
        false
    ),
    list!("ubo-filters", ubo_list!("filters.txt"), true),
    list!("ubo-2020", ubo_list!("filters-2020.txt"), true),
    list!("ubo-2021", ubo_list!("filters-2021.txt"), true),
    list!("ubo-2022", ubo_list!("filters-2022.txt"), true),
    list!("ubo-2023", ubo_list!("filters-2023.txt"), true),
    list!("ubo-2024", ubo_list!("filters-2024.txt"), true),
    list!("ubo-2025", ubo_list!("filters-2025.txt"), true),
    list!("ubo-2026", ubo_list!("filters-2026.txt"), true),
    list!("ubo-general", ubo_list!("filters-general.txt"), true),
    list!("ubo-privacy", ubo_list!("privacy.txt"), true),
    list!("ubo-badware", ubo_list!("badware.txt"), true),
    list!("ubo-resource-abuse", ubo_list!("resource-abuse.txt"), true),
    list!("ubo-unbreak", ubo_list!("unbreak.txt"), true),
    list!("ubo-quick-fixes", ubo_list!("quick-fixes.txt"), true, daily),
    list!("brave-unbreak", brave_list!("brave-unbreak.txt"), true),
    list!(
        "brave-firstparty",
        brave_list!("brave-lists/brave-firstparty.txt"),
        true
    ),
    list!(
        "brave-specific",
        brave_list!("brave-lists/brave-specific.txt"),
        true
    ),
    list!(
        "brave-social",
        brave_list!("brave-lists/brave-social.txt"),
        true
    ),
    list!(
        "brave-unbreak-2",
        brave_list!("brave-lists/brave-unbreak.txt"),
        true
    ),
    list!(
        "urlhaus",
        "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-agh-online.txt",
        false,
        daily
    ),
    list!(
        "phishing",
        "https://malware-filter.gitlab.io/malware-filter/phishing-filter-agh.txt",
        false,
        daily
    ),
    list!(
        "peter-lowe",
        "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
        false
    ),
];

/// Banners that ask about cookies are hidden (Q-15), with the lists Brave has on by default. Their
/// rules that answer for you are taken out: see [`without_answers`].
const COOKIE_LISTS: &[List] = &[
    list!(
        "cookie-notices",
        "https://secure.fanboy.co.nz/fanboy-cookiemonster_ubo.txt",
        false
    ),
    list!(
        "ubo-cookie-notices",
        ubo_list!("annoyances-cookies.txt"),
        true
    ),
    list!(
        "brave-cookie-notices",
        brave_list!("brave-lists/brave-cookie-specific.txt"),
        true
    ),
    list!(
        "brave-cookie-exceptions",
        brave_list!("brave-lists/brave-cookie-notice-blocker-exceptions.txt"),
        true
    ),
];

/// The cookie lists also have rules that press a site's button or store its answer, and on many
/// sites that answer is "accept all". Agreeing to be tracked is yours to do: such rules are left
/// out, and where a site insists, its question stays.
fn without_answers(list: &str) -> String {
    const ANSWERS: &[&str] = &["click-element", "set-cookie", "storage-item"];
    list.lines()
        .filter(|l| !(l.contains("#+js(") && ANSWERS.iter().any(|a| l.contains(a))))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Files that are not filter lists: see `disguised` and `detours`.
const DISGUISED: &[(&str, &str)] = &[
    (
        "disguised-trackers.txt",
        "https://raw.githubusercontent.com/AdguardTeam/cname-trackers/master/data/combined_disguised_trackers.txt",
    ),
    (
        "disguised-ads.txt",
        "https://raw.githubusercontent.com/AdguardTeam/cname-trackers/master/data/combined_disguised_ads.txt",
    ),
];
const DETOURS: (&str, &str) = (
    "detours.json",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/debounce.json",
);
const FOLLOWERS: (&str, &str) = (
    "clean-urls.json",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/clean-urls.json",
);

/// uBlock's scriptlet sources at release 1.77.4. A commit, not a branch: what runs in pages is
/// exactly what was tried with this version of the browser.
const UBO_COMMIT: &str = "107ff911f2c091fb38ef9b3d3c7e84e2d0eb18fa";
const UBO_FILES: &[&str] = &[
    "resources/abort-current-script.js",
    "resources/attribute.js",
    "resources/base.js",
    "resources/cookie.js",
    "resources/create-html.js",
    "resources/href-sanitizer.js",
    "resources/json-edit.js",
    "resources/json-prune.js",
    "resources/localstorage.js",
    "resources/noeval.js",
    "resources/object-prune.js",
    "resources/parse-replace.js",
    "resources/prevent-addeventlistener.js",
    "resources/prevent-bab.js",
    "resources/prevent-clipboard-write.js",
    "resources/prevent-dialog.js",
    "resources/prevent-fetch.js",
    "resources/prevent-innerHTML.js",
    "resources/prevent-navigation.js",
    "resources/prevent-settimeout.js",
    "resources/prevent-xhr.js",
    "resources/proxy-apply.js",
    "resources/replace-argument.js",
    "resources/run-at.js",
    "resources/safe-self.js",
    "resources/scriptlets.js",
    "resources/set-constant.js",
    "resources/shared.js",
    "resources/spoof-css.js",
    "resources/stack-trace.js",
    "resources/utils.js",
    "resources/vod.js",
    "arglist-parser.js",
    "jsonpath.js",
    "urlskip.js",
];
/// Brave's own scriptlets, also at a fixed commit.
const BRAVE_COMMIT: &str = "b5bca2ff2c8f1ab34ca2c173a8f2ba44a5058b68";
/// Larger than any list or script file, so a broken server can't fill the memory.
const MAX_DOWNLOAD: usize = 32 * 1024 * 1024;

const REFRESH_AFTER: Duration = Duration::from_secs(4 * 24 * 3600);
const REFRESH_DAILY: Duration = Duration::from_secs(12 * 3600);
/// The names of disguised trackers are 10 MB and change little.
const REFRESH_SELDOM: Duration = Duration::from_secs(14 * 24 * 3600);
/// How often a running browser looks whether a list is old. It can stay open for weeks.
const LOOK_AGAIN: Duration = Duration::from_secs(3 * 3600);

/// What has to be put into one page: scripts to run before the page's own, and CSS that hides
/// what the lists name for it.
#[derive(Default)]
pub struct PageRules {
    pub script: String,
    pub css: String,
    /// The general hiding rules apply too (see [`Shields::generic_css`]).
    pub generic: bool,
    exceptions: HashSet<String>,
}

/// uBlock's own selector extensions. They are not CSS: a rule that names one never matches in
/// Chromium, and as part of a list it would drop the whole rule with it.
const PROCEDURAL: &[&str] = &[
    ":has-text(",
    ":-abp-has(",
    ":-abp-contains(",
    ":contains(",
    ":matches-css",
    ":matches-media(",
    ":matches-path(",
    ":matches-attr(",
    ":min-text-length(",
    ":not(:has-text",
    ":nth-ancestor(",
    ":others(",
    ":upward(",
    ":watch-attr(",
    ":xpath(",
    ":remove(",
    ":style(",
    ":-abp-properties(",
];

/// The rule that hides these elements. One rule per selector: a selector Chromium can't read
/// only takes its own rule with it (a list of them is dropped whole, which once left YouTube's
/// ad rules dead because one of its neighbours was a `:has-text()` rule).
fn hide(selectors: &[String]) -> String {
    selectors
        .iter()
        .filter(|s| !PROCEDURAL.iter().any(|p| s.contains(p)))
        .map(|s| format!("{s}{{display:none!important}}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn extract_host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_no_user = host_part.rsplit('@').next().unwrap_or("");
    let host_no_port = host_no_user.split(':').next().unwrap_or("");
    host_no_port.trim_start_matches("www.").to_lowercase()
}

/// The whole site a host belongs to: `example.co.uk` for `www.shop.example.co.uk`. Goes by the
/// public list of domain endings the blocker carries.
pub fn site_of(host: &str) -> String {
    let host = host.trim_end_matches('.').to_lowercase();
    if host.starts_with('[') || host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    let page = format!("https://{host}/");
    let mut site = host.as_str();
    while let Some((_, parent)) = site.split_once('.') {
        let same = Request::new(&page, &format!("https://{parent}/"), "other", "GET")
            .is_ok_and(|r| !r.is_third_party);
        if !same {
            break;
        }
        site = parent;
    }
    site.to_string()
}

/// Why a site is warned about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Danger {
    Malware,
    Phishing,
}

/// The downloaded lists that name dangerous sites (N-08).
const DANGER_LISTS: &[(Danger, &str)] = &[
    (Danger::Malware, "urlhaus.txt"),
    (Danger::Phishing, "phishing.txt"),
];

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ShieldsData {
    pub enabled: bool,
    pub allowlist: HashSet<String>,
}

pub struct Shields {
    engine: RwLock<Option<Arc<Engine>>>,
    enabled: AtomicBool,
    allowlist: RwLock<HashSet<String>>,
    total_blocked: AtomicU64,
    /// One engine for each of [`DANGER_LISTS`], apart from blocking: a warning does not depend on
    /// Shields being on for a site.
    dangers: RwLock<Vec<(Danger, Arc<Engine>)>>,
    /// Goes up each time a new set of lists takes over.
    generation: AtomicU64,
    per_tab: Mutex<HashMap<u64, u64>>,
    disguised: RwLock<Arc<disguised::Disguised>>,
    link_rules: RwLock<Arc<detours::LinkRules>>,
    cookie_notices: AtomicBool,
    /// The lists were read once, so a changed choice has to read them again.
    loaded: AtomicBool,
    /// One reading at a time.
    loading: Mutex<()>,
    languages: Vec<String>,
    /// Holds the list of allowed sites.
    data_dir: PathBuf,
    /// Holds the downloaded filter lists.
    lists_dir: PathBuf,
}

impl Default for Shields {
    fn default() -> Self {
        let dir = std::env::temp_dir().join("constellations-shields");
        Self::new(dir.clone(), dir)
    }
}

impl Shields {
    pub fn new(data_dir: PathBuf, lists_dir: PathBuf) -> Self {
        let mut filter_set = FilterSet::new(false);
        filter_set.add_filter_list(DEFAULT_FILTER_RULES.to_string(), ParseOptions::default());
        let engine = Engine::new_with_filter_set(filter_set);

        let shields = Self {
            engine: RwLock::new(Some(Arc::new(engine))),
            enabled: AtomicBool::new(true),
            allowlist: RwLock::new(HashSet::new()),
            total_blocked: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            dangers: RwLock::new(Vec::new()),
            per_tab: Mutex::new(HashMap::new()),
            disguised: RwLock::default(),
            link_rules: RwLock::default(),
            cookie_notices: AtomicBool::new(true),
            loaded: AtomicBool::new(false),
            loading: Mutex::new(()),
            languages: languages::of_this_computer(),
            data_dir,
            lists_dir,
        };
        shields.load_allowlist();
        shields
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, val: bool) {
        self.enabled.store(val, Ordering::Relaxed);
    }

    pub fn is_enabled_for_url(&self, url: &str) -> bool {
        if !self.is_enabled() {
            return false;
        }
        let host = extract_host(url);
        if host.is_empty() {
            return true;
        }
        !self.allowlist.read().unwrap().contains(&host)
    }

    pub fn toggle_exception(&self, host: &str) -> bool {
        let clean = host.trim_start_matches("www.").to_lowercase();
        let active = {
            let mut list = self.allowlist.write().unwrap();
            if list.contains(&clean) {
                list.remove(&clean);
                true // Shields now ON for this host
            } else {
                list.insert(clean);
                false // Shields now OFF for this host
            }
        };
        self.save_allowlist();
        active
    }

    /// The websites whose Shields are off.
    pub fn exempt_hosts(&self) -> Vec<String> {
        self.allowlist.read().unwrap().iter().cloned().collect()
    }

    pub fn is_host_exempt(&self, host: &str) -> bool {
        let clean = host.trim_start_matches("www.").to_lowercase();
        self.allowlist.read().unwrap().contains(&clean)
    }

    pub fn check_network_request(
        &self,
        url: &str,
        source_url: &str,
        resource_type: &str,
        method: &str,
        tab_id: u64,
    ) -> bool {
        // Things on this computer (a local server, Odysseus) are never blocked (EDGE_CASES §8).
        if !self.is_enabled_for_url(source_url) || is_this_computer(url) {
            return false;
        }

        let engine = match self.engine.read().unwrap().clone() {
            Some(e) => e,
            None => return false,
        };

        // Human-check services (Cloudflare, captchas) are never blocked: a blocked one leaves the
        // page stuck on "verifying" and the person cannot get in.
        if is_challenge_url(url) {
            return false;
        }

        let req = match Request::new(url, source_url, resource_type, method) {
            Ok(r) => r,
            Err(_) => return false,
        };

        let blocker = engine.check_network_request(&req);
        if blocker.should_block()
            || (blocker.exception.is_none() && self.is_disguised(url, source_url))
        {
            self.total_blocked.fetch_add(1, Ordering::Relaxed);
            let mut per_tab = self.per_tab.lock().unwrap();
            let count = per_tab.entry(tab_id).or_insert(0);
            *count += 1;
            true
        } else {
            false
        }
    }

    /// A tracker under a name of the site itself. Not when that name is the site you are on.
    fn is_disguised(&self, url: &str, source_url: &str) -> bool {
        let host = extract_host(url);
        host != extract_host(source_url) && self.disguised.read().unwrap().has(&host)
    }

    /// The address to load instead of `url`, which a page at `from` (or another program, or you)
    /// leads to: past a tracker's detour, and without the parts that only follow you.
    pub fn better_link(&self, url: &str, from: &str) -> Option<String> {
        if !(url.starts_with("https://") || url.starts_with("http://")) || is_this_computer(url) {
            return None;
        }
        let rules = self.link_rules.read().unwrap().clone();
        let direct = rules.direct(url);
        let at = direct.as_deref().unwrap_or(url);
        links::clean_for_load(at, from, &|name| rules.follows(at, name)).or(direct)
    }

    /// Settings > Shields: hide what asks about cookies.
    pub fn set_cookie_notices(self: &Arc<Self>, hide: bool) {
        if self.cookie_notices.swap(hide, Ordering::Relaxed) != hide
            && self.loaded.load(Ordering::Relaxed)
        {
            let me = self.clone();
            std::thread::spawn(move || {
                me.load_downloaded();
            });
        }
    }

    pub fn blocked_count_for_tab(&self, tab_id: u64) -> u64 {
        self.per_tab
            .lock()
            .unwrap()
            .get(&tab_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn reset_tab(&self, tab_id: u64) {
        self.per_tab.lock().unwrap().remove(&tab_id);
    }

    pub fn total_blocked(&self) -> u64 {
        self.total_blocked.load(Ordering::Relaxed)
    }

    /// What the danger lists say about a web address, if anything.
    pub fn danger(&self, url: &str) -> Option<Danger> {
        if !(url.starts_with("http://") || url.starts_with("https://")) || is_this_computer(url) {
            return None;
        }
        // Not as a "document": rules without a type don't apply to those.
        let request = Request::new(url, url, "other", "GET").ok()?;
        self.dangers
            .read()
            .unwrap()
            .iter()
            .find(|(_, engine)| engine.check_network_request(&request).should_block())
            .map(|(danger, _)| *danger)
    }

    fn load_dangers(&self) {
        let loaded = DANGER_LISTS
            .iter()
            .filter_map(|(danger, file)| {
                let text = std::fs::read_to_string(self.lists_dir.join(file)).ok()?;
                let mut set = FilterSet::new(false);
                set.add_filter_list(text, ParseOptions::default());
                Some((*danger, Arc::new(Engine::new_with_filter_set(set))))
            })
            .collect();
        *self.dangers.write().unwrap() = loaded;
    }

    pub fn page_rules(&self, page_url: &str) -> PageRules {
        let web = page_url.starts_with("http://") || page_url.starts_with("https://");
        if !web || !self.is_enabled_for_url(page_url) {
            return PageRules::default();
        }
        let Some(engine) = self.engine.read().unwrap().clone() else {
            return PageRules::default();
        };
        let resources = engine.url_cosmetic_resources(page_url);
        let script = if resources.injected_script.is_empty() {
            String::new()
        } else {
            // uBlock's scriptlets expect `scriptletGlobals`, and nothing may leak into the page.
            format!(
                "(function(){{const scriptletGlobals={{}};\n{}\n}})();",
                resources.injected_script
            )
        };
        let selectors: Vec<String> = resources.hide_selectors.into_iter().collect();
        PageRules {
            script,
            css: hide(&selectors),
            generic: !resources.generichide,
            exceptions: resources.exceptions,
        }
    }

    /// CSS for the general hiding rules that match classes and ids found on the page.
    pub fn generic_css(&self, rules: &PageRules, classes: &[String], ids: &[String]) -> String {
        let Some(engine) = self.engine.read().unwrap().clone() else {
            return String::new();
        };
        if !rules.generic {
            return String::new();
        }
        hide(&engine.hidden_class_id_selectors(classes, ids, &rules.exceptions))
    }

    fn allowlist_file(&self) -> PathBuf {
        self.data_dir.join("shields_allowlist.json")
    }

    fn load_allowlist(&self) {
        let path = self.allowlist_file();
        let Ok(data) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(parsed) = serde_json::from_str::<ShieldsData>(&data) else {
            return;
        };
        self.enabled.store(parsed.enabled, Ordering::Relaxed);
        *self.allowlist.write().unwrap() = parsed.allowlist;
    }

    fn save_allowlist(&self) {
        let _ = std::fs::create_dir_all(&self.data_dir);
        let data = ShieldsData {
            enabled: self.enabled.load(Ordering::Relaxed),
            allowlist: self.allowlist.read().unwrap().clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&data) {
            let tmp = self.data_dir.join("shields_allowlist.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, self.allowlist_file());
            }
        }
    }

    /// Loads the downloaded lists and scripts, then fetches what is missing or old and loads
    /// them again. Runs on its own thread.
    pub fn update_filters_background(self: Arc<Self>) {
        std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            let _ = std::fs::create_dir_all(&self.lists_dir);
            // Blocking starts at once with what is already here.
            self.load_downloaded();
            loop {
                if rt.block_on(self.download()) > 0 {
                    self.load_downloaded();
                }
                std::thread::sleep(LOOK_AGAIN);
            }
        });
    }

    fn script_file(&self, commit: &str, name: &str) -> PathBuf {
        let name = name.rsplit('/').next().unwrap_or(name);
        self.lists_dir
            .join(format!("scripts-{}", &commit[..8]))
            .join(name)
    }

    /// Returns how many files changed.
    async fn download(&self) -> usize {
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("Mozilla/5.0 Constellations")
            .build()
        else {
            return 0;
        };
        let mut wanted = Vec::new();
        let mut want = |name: String, url: &str, limit: Duration| {
            let file = self.lists_dir.join(name);
            let age = std::fs::metadata(&file)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok());
            if age.is_none_or(|age| age >= limit) {
                wanted.push((url.to_string(), file));
            }
        };
        for list in LISTS.iter().chain(COOKIE_LISTS) {
            let limit = if list.daily {
                REFRESH_DAILY
            } else {
                REFRESH_AFTER
            };
            want(format!("{}.txt", list.name), list.url, limit);
        }
        for (name, url) in languages::wanted(&self.languages) {
            want(format!("{name}.txt"), url, REFRESH_AFTER);
        }
        for (name, url) in DISGUISED {
            want(name.to_string(), url, REFRESH_SELDOM);
        }
        for (name, url) in [DETOURS, FOLLOWERS] {
            want(name.to_string(), url, REFRESH_AFTER);
        }
        // A file of a fixed commit never changes: fetched once.
        for name in UBO_FILES {
            let url = format!(
                "https://raw.githubusercontent.com/gorhill/uBlock/{UBO_COMMIT}/src/js/{name}"
            );
            wanted.push((url, self.script_file(UBO_COMMIT, name)));
        }
        let url = format!(
            "https://raw.githubusercontent.com/brave/adblock-resources/{BRAVE_COMMIT}/dist/resources.json"
        );
        wanted.push((url, self.script_file(BRAVE_COMMIT, "resources.json")));

        let mut jobs = tokio::task::JoinSet::new();
        let mut changed = 0;
        for (url, file) in wanted {
            let fixed = file.parent() != Some(self.lists_dir.as_path());
            if fixed && file.exists() {
                continue;
            }
            // A few at a time.
            while jobs.len() >= 6 {
                changed += usize::from(matches!(jobs.join_next().await, Some(Ok(true))));
            }
            jobs.spawn(fetch(client.clone(), url, file));
        }
        while let Some(done) = jobs.join_next().await {
            changed += usize::from(matches!(done, Ok(true)));
        }
        changed
    }

    fn load_downloaded(&self) {
        let _one = self.loading.lock().unwrap();
        self.loaded.store(true, Ordering::Relaxed);
        self.load_dangers();
        let read = |name: &str| std::fs::read_to_string(self.lists_dir.join(name)).ok();
        let names: Vec<String> = DISGUISED.iter().filter_map(|(n, _)| read(n)).collect();
        *self.disguised.write().unwrap() = Arc::new(disguised::Disguised::read(&names));
        drop(names);
        *self.link_rules.write().unwrap() = Arc::new(detours::LinkRules::read(
            &read(DETOURS.0).unwrap_or_default(),
            &read(FOLLOWERS.0).unwrap_or_default(),
        ));
        let mut set = FilterSet::new(false);
        set.add_filter_list(DEFAULT_FILTER_RULES.to_string(), ParseOptions::default());
        let mut found = 0;
        let hide_cookie_notices = self.cookie_notices.load(Ordering::Relaxed);
        let lists = LISTS
            .iter()
            .chain(COOKIE_LISTS.iter().filter(|_| hide_cookie_notices))
            .map(|l| (l.name, l.trusted))
            .chain(languages::wanted(&self.languages).map(|(name, _)| (name, false)));
        for (name, trusted) in lists {
            let file = self.lists_dir.join(format!("{name}.txt"));
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            let options = ParseOptions {
                permissions: if trusted {
                    ubo::trusted()
                } else {
                    Default::default()
                },
                ..ParseOptions::default()
            };
            let text = if COOKIE_LISTS.iter().any(|l| l.name == name) {
                without_answers(&text)
            } else {
                text
            };
            set.add_filter_list(ubo::preprocess(&text), options);
            found += 1;
        }
        // The person's own rules, in the folder of the allowed sites.
        if let Ok(own) = std::fs::read_to_string(self.data_dir.join(MY_FILTERS)) {
            set.add_filter_list(own, ParseOptions::default());
            found += 1;
        }
        if found == 0 {
            return;
        }
        let mut engine = Engine::new_with_filter_set(set);

        let mut resources: Vec<Resource> =
            std::fs::read_to_string(self.script_file(BRAVE_COMMIT, "resources.json"))
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
        let sources: Vec<String> = UBO_FILES
            .iter()
            .filter_map(|name| std::fs::read_to_string(self.script_file(UBO_COMMIT, name)).ok())
            .collect();
        resources.extend(ubo::scriptlets(&sources));
        engine.use_resources(resources);
        *self.engine.write().unwrap() = Some(Arc::new(engine));
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Changes when new lists were loaded.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }
}

/// The person's own filter rules (uBlock's syntax), in the profile's shields folder. Not `.txt`:
/// those are downloaded lists, which live in the cache folder.
pub const MY_FILTERS: &str = "my-filters.rules";

/// Downloads one file, keeping the old copy unless the new one arrived whole.
async fn fetch(client: reqwest::Client, url: String, file: PathBuf) -> bool {
    let Ok(response) = client.get(&url).send().await else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    let Ok(body) = response.bytes().await else {
        return false;
    };
    // Not an error page, and not absurdly large.
    if body.is_empty() || body.len() > MAX_DOWNLOAD || body.starts_with(b"<") {
        return false;
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let part = file.with_extension("part");
    std::fs::write(&part, &body).is_ok() && std::fs::rename(&part, &file).is_ok()
}

fn is_this_computer(url: &str) -> bool {
    let authority = url.split("://").nth(1).unwrap_or(url);
    let authority = authority.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = match host.find(']') {
        Some(end) => &host[..=end],
        None => host.split(':').next().unwrap_or(""),
    };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "[::1]"
}

/// Addresses of "are you human" checks that must always load.
pub fn is_challenge_url(url: &str) -> bool {
    let host = extract_host(url).to_lowercase();
    let host = host.trim_start_matches("www.");
    let is = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    is("challenges.cloudflare.com")
        || is("hcaptcha.com")
        || is("arkoselabs.com")
        || is("funcaptcha.com")
        || is("geetest.com")
        || is("recaptcha.net")
        || ((is("google.com") || is("gstatic.com")) && url.contains("/recaptcha/"))
        || (is("cloudflare.com") && url.contains("/cdn-cgi/challenge-platform/"))
        || url.contains("/cdn-cgi/challenge-platform/")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_host_belongs_to_its_whole_site() {
        for (host, site) in [
            ("www.shop.example.co.uk", "example.co.uk"),
            ("example.com", "example.com"),
            ("Mail.Example.com.", "example.com"),
            ("me.github.io", "me.github.io"),
            ("localhost", "localhost"),
            ("127.0.0.1", "127.0.0.1"),
            ("[::1]", "[::1]"),
        ] {
            assert_eq!(site_of(host), site, "{host}");
        }
    }

    #[test]
    fn human_checks_are_never_blocked() {
        assert!(is_challenge_url(
            "https://challenges.cloudflare.com/turnstile/v0/api.js"
        ));
        assert!(is_challenge_url(
            "https://newassets.hcaptcha.com/captcha/v1/x/hcaptcha.js"
        ));
        assert!(is_challenge_url(
            "https://www.google.com/recaptcha/api2/anchor?k=1"
        ));
        assert!(is_challenge_url(
            "https://www.gstatic.com/recaptcha/releases/x/recaptcha__en.js"
        ));
        assert!(is_challenge_url(
            "https://example.com/cdn-cgi/challenge-platform/h/b/orchestrate/jsch/v1"
        ));
        assert!(!is_challenge_url(
            "https://www.google.com/search?q=recaptcha"
        ));
        assert!(!is_challenge_url("https://doubleclick.net/ads.js"));
        assert!(!is_challenge_url("https://evilcloudflare.com/x"));
    }

    use super::*;

    #[test]
    fn one_unreadable_selector_does_not_take_the_others_with_it() {
        let css = hide(&[
            "ytd-rich-item-renderer:has(> #content > ytd-ad-slot-renderer)".to_string(),
            ".row:has-text(Ad)".to_string(),
            "#sticker-layer".to_string(),
        ]);
        assert!(!css.contains("has-text"), "{css}");
        let rules: Vec<&str> = css.lines().collect();
        assert_eq!(rules.len(), 2, "{css}");
        assert!(rules[0].starts_with("ytd-rich-item-renderer:has("));
        assert_eq!(rules[1], "#sticker-layer{display:none!important}");
    }

    #[test]
    fn danger_lists_name_hosts_and_single_addresses() {
        let dir = std::env::temp_dir().join(format!("shields-danger-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("urlhaus.txt"),
            "||bad.example^\n||files.example/x.exe\n",
        )
        .unwrap();
        std::fs::write(dir.join("phishing.txt"), "||fake-bank.example^\n").unwrap();
        let shields = Shields::new(dir.clone(), dir.clone());
        shields.load_dangers();
        // Warnings do not depend on Shields being on.
        shields.set_enabled(false);
        assert_eq!(
            shields.danger("https://bad.example/page"),
            Some(Danger::Malware)
        );
        assert_eq!(
            shields.danger("http://sub.bad.example/"),
            Some(Danger::Malware)
        );
        assert_eq!(
            shields.danger("https://files.example/x.exe"),
            Some(Danger::Malware)
        );
        assert_eq!(shields.danger("https://files.example/"), None);
        assert_eq!(
            shields.danger("https://fake-bank.example/login"),
            Some(Danger::Phishing)
        );
        assert_eq!(shields.danger("https://example.com/?u=bad.example"), None);
        assert_eq!(shields.danger("constellations://settings"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn googles_cookie_page_can_send_what_it_waits_for() {
        let dir = std::env::temp_dir().join(format!("shields-consent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("easyprivacy.txt"), "||play.google.com/log?\n").unwrap();
        let shields = Shields::new(dir.clone(), dir.clone());
        shields.load_downloaded();
        let blocked = |from: &str| {
            shields.check_network_request(
                "https://play.google.com/log?format=json",
                from,
                "xmlhttprequest",
                "POST",
                1,
            )
        };
        assert!(!blocked("https://consent.google.com/c/o"));
        assert!(!blocked("https://consent.youtube.com/m"));
        assert!(blocked("https://news.example/"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn this_computer_is_never_blocked() {
        for url in [
            "http://localhost:7000/x",
            "http://127.0.0.1/a",
            "http://[::1]:80/",
        ] {
            assert!(is_this_computer(url), "{url}");
        }
        assert!(!is_this_computer("http://localhost.example.com/"));
        assert!(!is_this_computer(
            "http://evil@doubleclick.net/?h=localhost"
        ));
    }

    #[test]
    fn extracts_host_correctly() {
        assert_eq!(
            extract_host("https://www.example.com/path?query"),
            "example.com"
        );
        assert_eq!(
            extract_host("http://ads.doubleclick.net:8080/foo"),
            "ads.doubleclick.net"
        );
        assert_eq!(extract_host("example.org"), "example.org");
    }

    #[test]
    fn baseline_rules_block_known_trackers() {
        let shields = Shields::default();
        let blocked = shields.check_network_request(
            "https://www.google-analytics.com/analytics.js",
            "https://news.ycombinator.com/",
            "script",
            "GET",
            1,
        );
        assert!(
            blocked,
            "Google Analytics should be blocked as a third-party tracker"
        );
        assert_eq!(shields.blocked_count_for_tab(1), 1);
        assert_eq!(shields.total_blocked(), 1);

        let allowed = shields.check_network_request(
            "https://news.ycombinator.com/hn.js",
            "https://news.ycombinator.com/",
            "script",
            "GET",
            1,
        );
        assert!(!allowed, "First-party script should not be blocked");
        assert_eq!(shields.blocked_count_for_tab(1), 1);
    }

    #[test]
    fn site_exception_toggles_and_persists() {
        let tmp = std::env::temp_dir().join(format!("shields-test-{}", std::process::id()));
        let shields = Shields::new(tmp.clone(), tmp.clone());

        assert!(shields.is_enabled_for_url("https://example.com/"));
        assert!(!shields.is_host_exempt("example.com"));

        // Toggle off
        let active = shields.toggle_exception("example.com");
        assert!(!active);
        assert!(shields.is_host_exempt("example.com"));
        assert!(!shields.is_enabled_for_url("https://example.com/page"));

        // Requests from this site are now allowed even if tracking
        let blocked = shields.check_network_request(
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/",
            "script",
            "GET",
            1,
        );
        assert!(!blocked);

        // Toggle back on
        let active2 = shields.toggle_exception("example.com");
        assert!(active2);
        assert!(!shields.is_host_exempt("example.com"));
        assert!(shields.is_enabled_for_url("https://example.com/page"));

        let _ = std::fs::remove_dir_all(tmp);
    }

    #[test]
    fn tab_counts_reset_cleanly() {
        let shields = Shields::default();
        shields.check_network_request(
            "https://doubleclick.net/ad.js",
            "https://example.com/",
            "script",
            "GET",
            42,
        );
        assert_eq!(shields.blocked_count_for_tab(42), 1);
        shields.reset_tab(42);
        assert_eq!(shields.blocked_count_for_tab(42), 0);
    }

    #[test]
    fn nothing_agrees_to_cookies_for_you() {
        let list = "a.example##+js(trusted-click-element, button[title=\"Accept all\"])\n\
            a.example##+js(set-cookie, consent, accept)\n\
            a.example##+js(trusted-set-local-storage-item, ok, 1)\n\
            a.example##+js(remove-class, modal-open, body)\n\
            a.example##.cookie-banner\n||consent.example^";
        assert_eq!(
            without_answers(list).lines().collect::<Vec<_>>(),
            [
                "a.example##+js(remove-class, modal-open, body)",
                "a.example##.cookie-banner",
                "||consent.example^"
            ]
        );
    }

    /// Not a check but a measurement (Q-15), run by hand:
    /// `SHIELDS_MEASURE=<folder> SHIELDS_HOSTS=<file> cargo test --release -p shields measure -- --ignored --nocapture`
    /// The folder gets the real lists; the file names one advertising or tracking server per line.
    #[test]
    #[ignore = "downloads the real lists"]
    fn measure() {
        let dir = PathBuf::from(std::env::var("SHIELDS_MEASURE").unwrap());
        let hosts = std::fs::read_to_string(std::env::var("SHIELDS_HOSTS").unwrap()).unwrap();
        let shields = Shields::new(dir.clone(), dir.clone());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        println!("fetched {} files", rt.block_on(shields.download()));
        let memory = || {
            std::fs::read_to_string("/proc/self/status")
                .unwrap_or_default()
                .lines()
                .find_map(|l| l.strip_prefix("VmRSS:").map(|v| v.trim().to_string()))
                .unwrap_or_default()
        };
        let before = memory();
        let start = std::time::Instant::now();
        shields.load_downloaded();
        println!(
            "read in {:?}, memory {before} -> {}, disguised names {}",
            start.elapsed(),
            memory(),
            shields.disguised.read().unwrap().len()
        );
        // The lists Brave has on by default that are about requests, with the same engine.
        let brave = |l: &&List| !["peter-lowe", "urlhaus", "phishing"].contains(&l.name);
        let mut set = FilterSet::new(false);
        for list in LISTS.iter().filter(brave).chain(COOKIE_LISTS) {
            let text = std::fs::read_to_string(dir.join(format!("{}.txt", list.name)));
            let options = ParseOptions {
                permissions: if list.trusted {
                    ubo::trusted()
                } else {
                    Default::default()
                },
                ..ParseOptions::default()
            };
            set.add_filter_list(ubo::preprocess(&text.unwrap_or_default()), options);
        }
        let brave = Engine::new_with_filter_set(set);
        let page = "https://news.example/";
        let (mut all, mut theirs, mut ours, mut left) = (0, 0, 0, Vec::new());
        for host in hosts
            .lines()
            .map(|l| l.trim().trim_start_matches("0.0.0.0 ").trim())
            .filter(|l| l.contains('.') && !l.starts_with(['#', '!']) && !l.contains(' '))
        {
            let url = format!("https://{host}/x.js");
            all += 1;
            let request = Request::new(&url, page, "script", "GET").unwrap();
            theirs += usize::from(brave.check_network_request(&request).should_block());
            if shields.check_network_request(&url, page, "script", "GET", 1) {
                ours += 1;
            } else {
                left.push(host);
            }
        }
        println!("servers {all}: Brave's default lists stop {theirs}, ours {ours}");
        println!("not stopped by ours: {left:?}");
        let start = std::time::Instant::now();
        for i in 0..20_000 {
            shields.check_network_request(
                &format!("https://cdn{i}.example/app.js"),
                page,
                "script",
                "GET",
                1,
            );
        }
        println!("one request: {:?}", start.elapsed() / 20_000);
    }
}
