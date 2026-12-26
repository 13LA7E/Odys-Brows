// Which lists the blocker reads: the desktop's (app/shields/src/lib.rs and languages.rs), fetched from where
// they are published and never shipped with the app. android/test/test_match.js compares the two.
const ubo = (f) => `https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/${f}`;
const brave = (f) => `https://raw.githubusercontent.com/brave/adblock-lists/master/${f}`;

const DAY = 24 * 3600 * 1000;
export const AFTER = 4 * DAY, DAILY = DAY / 2, SELDOM = 14 * DAY;

export const LISTS = [
  { name: 'easylist', url: 'https://easylist.to/easylist/easylist.txt', least: 100000 },
  { name: 'easyprivacy', url: 'https://easylist.to/easylist/easyprivacy.txt', least: 100000 },
  ...['filters', '2020', '2021', '2022', '2023', '2024', '2025', '2026', 'general'].map((n) => ({ name: `ubo-${n}`, url: ubo(n === 'filters' ? 'filters.txt' : `filters-${n}.txt`), trusted: true })),
  { name: 'ubo-privacy', url: ubo('privacy.txt'), trusted: true },
  { name: 'ubo-badware', url: ubo('badware.txt'), trusted: true },
  { name: 'ubo-resource-abuse', url: ubo('resource-abuse.txt'), trusted: true },
  { name: 'ubo-unbreak', url: ubo('unbreak.txt'), trusted: true },
  { name: 'ubo-quick-fixes', url: ubo('quick-fixes.txt'), trusted: true, daily: true },
  { name: 'brave-unbreak', url: brave('brave-unbreak.txt'), trusted: true },
  { name: 'brave-firstparty', url: brave('brave-lists/brave-firstparty.txt'), trusted: true },
  { name: 'brave-specific', url: brave('brave-lists/brave-specific.txt'), trusted: true },
  { name: 'brave-social', url: brave('brave-lists/brave-social.txt'), trusted: true },
  { name: 'brave-unbreak-2', url: brave('brave-lists/brave-unbreak.txt'), trusted: true },
  { name: 'urlhaus', url: 'https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-agh-online.txt', daily: true, danger: 'malware' },
  { name: 'phishing', url: 'https://malware-filter.gitlab.io/malware-filter/phishing-filter-agh.txt', daily: true, danger: 'phishing' },
  { name: 'peter-lowe', url: 'https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext' },
];

export const COOKIES = [
  { name: 'cookie-notices', url: 'https://secure.fanboy.co.nz/fanboy-cookiemonster_ubo.txt', cookies: true },
  { name: 'ubo-cookie-notices', url: ubo('annoyances-cookies.txt'), trusted: true, cookies: true },
  { name: 'brave-cookie-notices', url: brave('brave-lists/brave-cookie-specific.txt'), trusted: true, cookies: true },
  { name: 'brave-cookie-exceptions', url: brave('brave-lists/brave-cookie-notice-blocker-exceptions.txt'), trusted: true, cookies: true },
];

/** Rules that press "accept all" for you are taken out: agreeing to be tracked is yours to do. */
export const withoutAnswers = (text) => text.split('\n').filter((l) => !(l.includes('#+js(') && /click-element|set-cookie|storage-item/.test(l))).join('\n');

export const DISGUISED = ['trackers', 'ads'].map((n) => `https://raw.githubusercontent.com/AdguardTeam/cname-trackers/master/data/combined_disguised_${n}.txt`);
export const DETOURS = brave('brave-lists/debounce.json');
export const FOLLOWERS = brave('brave-lists/clean-urls.json');

const LANGUAGES = `
  lang-ar ar https://easylist-downloads.adblockplus.org/Liste_AR.txt
  lang-bg bg https://stanev.org/abp/adblock_bg.txt
  lang-zh zh https://filters.adtidy.org/extension/ublock/filters/224.txt
  lang-cs cs,sk https://raw.githubusercontent.com/tomasko126/easylistczechandslovak/master/filters.txt
  lang-nl nl https://filters.adtidy.org/extension/ublock/filters/8.txt
  lang-et et https://ubo-et.lepik.io/list.txt
  lang-fi fi https://raw.githubusercontent.com/finnish-easylist-addition/finnish-easylist-addition/gh-pages/Finland_adb.txt
  lang-fr fr https://filters.adtidy.org/extension/ublock/filters/16.txt
  lang-de de https://easylist-downloads.adblockplus.org/easylistgermany.txt
  lang-el el https://raw.githubusercontent.com/kargig/greek-adblockplus-filter/master/void-gr-filters.txt
  lang-he he https://raw.githubusercontent.com/easylist/EasyListHebrew/master/EasyListHebrew.txt
  lang-in hi,bn,ta,te,ml,mr,gu,kn,pa https://easylist-downloads.adblockplus.org/indianlist.txt
  lang-hu hu https://cdn.jsdelivr.net/gh/hufilter/hufilter@gh-pages/hufilter-ublock.txt
  lang-id id https://raw.githubusercontent.com/heradhis/indonesianadblockrules/master/subscriptions/abpindo.txt
  lang-it it https://easylist-downloads.adblockplus.org/easylistitaly.txt
  lang-ja ja https://filters.adtidy.org/extension/ublock/filters/7.txt
  lang-ko ko https://cdn.jsdelivr.net/npm/@filteringdev/filterslists-ko@latest/dist/filterslist-uBlockOrigin-classic.txt
  lang-lv lv https://raw.githubusercontent.com/Latvian-List/adblock-latvian/master/lists/latvian-list.txt
  lang-lt lt https://raw.githubusercontent.com/EasyList-Lithuania/easylist_lithuania/master/easylistlithuania.txt
  lang-nordic nb,nn,no,da,is https://raw.githubusercontent.com/DandelionSprout/adfilt/master/NorwegianList.txt
  lang-fa fa https://raw.githubusercontent.com/MasterKia/PersianBlocker/main/PersianBlockerAds.txt
  lang-pl pl https://raw.githubusercontent.com/MajkiIT/polish-ads-filter/master/polish-adblock-filters/adblock.txt
  lang-ro ro https://raw.githubusercontent.com/tcptomato/ROad-Block/master/road-block-filters-light.txt
  lang-ru ru,uk,be https://easylist-downloads.adblockplus.org/advblock.txt
  lang-sl sl https://raw.githubusercontent.com/betterwebleon/slovenian-list/master/filters.txt
  lang-es es https://easylist-downloads.adblockplus.org/easylistspanish.txt
  lang-pt es,pt https://filters.adtidy.org/extension/ublock/filters/9.txt
  lang-sv sv https://raw.githubusercontent.com/lassekongo83/Frellwits-filter-lists/master/Frellwits-Swedish-Filter.txt
  lang-th th https://raw.githubusercontent.com/easylist-thailand/easylist-thailand/master/subscription/easylist-thailand.txt
  lang-tr tr https://filters.adtidy.org/extension/ublock/filters/13.txt
  lang-vi vi https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn_ublock.txt
`;

/** The lists for websites in these languages (two letters each). */
export const forLanguages = (codes) => LANGUAGES.trim().split('\n').map((l) => l.trim().split(' ')).filter(([, langs]) => langs.split(',').some((c) => codes.includes(c))).map(([name, , url]) => ({ name, url }));
export const LANGUAGE_COUNT = LANGUAGES.trim().split('\n').length;
