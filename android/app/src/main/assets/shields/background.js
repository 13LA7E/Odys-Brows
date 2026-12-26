// Shields of the phone app: a built-in extension of the engine. Only this page talks to the app (one port);
// the script in web pages (page.js) talks only to this page, and web pages talk to neither.
import { Filters, hostOf, siteOf, sorted } from './match.js';
import { LISTS, COOKIES, DISGUISED, DETOURS, FOLLOWERS, AFTER, DAILY, SELDOM, forLanguages, withoutAnswers } from './lists.js';
import { Scriptlets, SOURCES, COMMITS } from './scriptlets.js';
import { Links, Disguised } from './links.js';
import { answerFor } from './calc.js';

/** The longest a page waits for the lists at the very start; without them only the basic rules hold. */
const PATIENCE = 4000;
const HEAD = 'list:';

let filters = new Filters();
let dangers = []; // [what, Filters]
let scriptlets = new Scriptlets();
let links = new Links();
let disguised = new Disguised();
let off = new Set(); // sites where the owner has switched the blocker off
let settings = { shields: true, cookies: true, clean: true, warn: true, languages: ['en'], own: '', player: true };
let newest = 0, total = 0;
const pages = new Map(); // tab -> { url, count, free, names }
const risky = new Set(); // dangerous hosts the owner went on to, until the app is closed

const store = browser.storage.local;
const pageOf = (tab) => pages.get(tab);
const plain = (host) => host.replace(/^(www|m)\./, '');
const offFor = (url) => !settings.shields || off.has(plain(hostOf(url)));
const breath = () => new Promise((r) => setTimeout(r));
const wanted = () => [...LISTS, ...(settings.cookies ? COOKIES : []), ...forLanguages(settings.languages)];

let building = Promise.resolve();
/** Reads everything that is in store anew. Between two lists others get their turn. */
const build = () => (building = building.then(async () => {
  const f = new Filters(), bad = [];
  f.add(await (await fetch('baseline.txt')).text());
  if (settings.own) f.add(settings.own);
  for (const l of wanted()) {
    const text = (await store.get(HEAD + l.name))[HEAD + l.name]?.text;
    if (!text) continue;
    f.add(l.cookies ? withoutAnswers(text) : text, !!l.trusted);
    if (l.danger) { const d = new Filters(); d.add(text); bad.push([l.danger, d]); }
    await breath();
  }
  filters = f; dangers = bad;
  const kept = await store.get({ scripts: null, disguised: null, detours: '[]', followers: '[]' });
  if (kept.scripts) scriptlets = new Scriptlets().read(kept.scripts);
  if (kept.disguised) disguised = new Disguised(kept.disguised);
  links = new Links(kept.detours, kept.followers);
  await forget();
}).catch((e) => console.error(e)));

async function text(url, least = 20) {
  const r = await fetch(url, { credentials: 'omit', cache: 'no-cache', signal: AbortSignal.timeout(60000) });
  const t = r.ok ? await r.text() : '';
  // An error page or half a file must not replace a good list.
  if (t.length < least || /^\s*<(!doctype|html)/i.test(t)) throw new Error('not a list');
  return t;
}

/** Fetches what is missing or old, a few at a time. Gives how many files changed, and how many failed. */
async function refresh() {
  const ages = await store.get({ ages: {} }).then((o) => o.ages), now = Date.now();
  const old = (name, limit) => !(now - (ages[name] || 0) < limit);
  const jobs = [];
  let changed = 0, failed = 0;
  for (const l of wanted()) if (old(l.name, l.daily ? DAILY : AFTER)) jobs.push(async () => {
    const t = await text(l.url, l.least);
    const before = (await store.get(HEAD + l.name))[HEAD + l.name]?.text;
    if (t !== before) { await store.set({ [HEAD + l.name]: { text: t } }); changed++; }
    ages[l.name] = now;
  });
  for (const [name, url] of [['detours', DETOURS], ['followers', FOLLOWERS]]) if (old(name, AFTER)) jobs.push(async () => { await store.set({ [name]: await text(url) }); ages[name] = now; changed++; });
  if (ages.commits !== COMMITS) jobs.push(async () => {
    const all = [];
    for (let i = 0; i < SOURCES.length; i += 6) all.push(...await Promise.all(SOURCES.slice(i, i + 6).map(async (s) => [s.name, await text(s.url)])));
    await store.set({ scripts: all }); ages.commits = COMMITS; changed++;
  });
  // The names of disguised trackers are 10 MB and change little: last.
  if (old('disguised', SELDOM)) jobs.push(async () => { const t = []; for (const u of DISGUISED) t.push(await text(u, 1000)); await store.set({ disguised: Disguised.read(t).all }); ages.disguised = now; changed++; });
  const worker = async () => { for (let j; (j = jobs.shift());) { try { await j(); } catch { failed++; } } };
  await Promise.all([worker(), worker(), worker(), worker(), worker()]);
  newest = Math.max(0, ...Object.values(ages).filter((x) => typeof x === 'number'));
  await store.set({ ages });
  return { changed, failed };
}

let refreshing = null, retry = 60 * 1000;
const keepFresh = () => (refreshing ??= (async () => {
  const { changed, failed } = await refresh();
  if (changed) await build();
  if (failed) { setTimeout(keepFresh, retry); retry = Math.min(retry * 2, 3600 * 1000); }
  refreshing = null;
  return failed;
})().catch(() => { refreshing = null; return 1; }));

const ready = (async () => {
  const kept = await store.get({ off: [], settings: {}, ages: {}, total: 0 });
  off = new Set(kept.off); settings = { ...settings, ...kept.settings }; total = kept.total;
  newest = Math.max(0, ...Object.values(kept.ages).filter((x) => typeof x === 'number'));
  await build();
})().catch(() => {});
let waiting = true;
const start = Promise.race([ready, new Promise((r) => setTimeout(r, PATIENCE))]).then(() => { waiting = false; });
// What is old is fetched when the first pages have had their turn.
ready.then(() => setTimeout(keepFresh, Object.keys(filters.block).length && newest ? 5000 : 0));
setInterval(keepFresh, 3 * 3600 * 1000);

// --- Requests ---

function newPage(url) {
  const free = filters.freedom(url);
  return { url, count: 0, free: offFor(url) || free.has('page'), names: free };
}

function dangerOf(url) {
  if (!/^https?:/i.test(url) || risky.has(hostOf(url))) return null;
  for (const [what, f] of dangers) if (f.blocks(url, 'other', url)) return what;
  return null;
}

/** For a whole page: a warning, a better address, or on with it once its page scripts are in place. */
function whole(d) {
  if (d.method === 'GET') {
    const what = settings.warn && dangerOf(d.url);
    if (what) return { redirectUrl: browser.runtime.getURL(`danger.html?w=${what}&u=${encodeURIComponent(d.url)}`) };
    const better = settings.clean && links.better(d.url, d.originUrl);
    if (better && better !== d.url) return { redirectUrl: better };
  }
  const page = newPage(d.url);
  pages.set(d.tabId, page);
  if (page.free) return {};
  const pruned = filters.pruned(filters.request(d.url, d.type, d.url));
  if (pruned && d.method === 'GET') return { redirectUrl: pruned };
  withoutVideoAds(d);
  return scriptsFor(d.url);
}

function decide(d) {
  if (d.type === 'main_frame') return whole(d);
  // The first page can be on its way before this extension has started.
  if (!pageOf(d.tabId) && d.tabId >= 0) pages.set(d.tabId, newPage(d.frameAncestors?.at(-1)?.url || d.documentUrl || d.originUrl || ''));
  const page = pageOf(d.tabId);
  if (page?.free) return {};
  const from = d.documentUrl || d.originUrl || page?.url;
  const req = filters.request(d.url, d.type, from, d.method);
  const hit = filters.decide(req);
  // A name of the site itself that is really a tracker's server.
  const masked = !hit && req && req.host !== req.from && disguised.has(req.host) && !filters.pass.find(req);
  if (hit || masked) {
    if (page) page.count++;
    count();
    const instead = hit?.instead && scriptlets.instead(hit.instead);
    return instead ? { redirectUrl: instead } : { cancel: true };
  }
  const pruned = d.method === 'GET' && filters.pruned(req);
  if (pruned) return { redirectUrl: pruned };
  withoutVideoAds(d);
  return d.type === 'sub_frame' ? scriptsFor(d.url) : {};
}
browser.webRequest.onBeforeRequest.addListener((d) => (waiting ? start.then(() => decide(d)) : decide(d)), { urls: ['<all_urls>'] }, ['blocking']);
browser.tabs.onRemoved.addListener((id) => { pages.delete(id); films.delete(id); });

browser.webRequest.onHeadersReceived.addListener((d) => {
  const page = pageOf(d.tabId);
  if (page?.free) return {};
  const csp = filters.policies(filters.request(d.url, d.type, d.type === 'main_frame' ? d.url : d.documentUrl || page?.url));
  if (!csp.length) return {};
  return { responseHeaders: [...d.responseHeaders, ...csp.map((value) => ({ name: 'Content-Security-Policy', value }))] };
}, { urls: ['<all_urls>'], types: ['main_frame', 'sub_frame'] }, ['blocking', 'responseHeaders']);

let saving = 0;
function count() { total++; if (!saving) saving = setTimeout(() => { saving = 0; store.set({ total }); }, 10000); }

// --- Page scripts: registered for a host before its first page begins ---

const registered = new Map(); // host -> a promise of what takes it back, or null

function scriptsFor(url) {
  const host = hostOf(url);
  if (!host || !/^https?:/i.test(url) || offFor(url)) return {};
  if (!registered.has(host)) {
    const code = scriptlets.script(filters.calls(host));
    registered.set(host, !code ? null : browser.contentScripts.register({ matches: [`*://${host}/*`], js: [{ code }], runAt: 'document_start', allFrames: true, matchAboutBlank: true, world: 'MAIN' }).catch((e) => { console.error(host, e); return null; }));
    if (registered.size > 400) { const [first] = registered.keys(); drop(first); }
  }
  const r = registered.get(host);
  return r ? r.then(() => ({})) : {};
}
async function drop(host) { const r = registered.get(host); registered.delete(host); (await r)?.unregister(); }
const forget = () => Promise.all([...registered.keys()].map(drop));

/** YouTube sends its video ads as a plan inside the page and the player's answers. Renamed, the player finds none. */
function withoutVideoAds(d) {
  if (!/^https:\/\/(www|m|music)\.youtube\.com\/(watch|shorts\/|youtubei\/v1\/(player|get_watch|reel\/))/.test(d.url)) return;
  const filter = browser.webRequest.filterResponseData(d.requestId);
  const parts = [];
  filter.ondata = (e) => parts.push(new Uint8Array(e.data));
  filter.onstop = () => {
    const all = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) { all.set(p, at); at += p.length; }
    let out = all;
    try {
      // "fatal": anything that is not text goes on exactly as it came.
      const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(all);
      out = new TextEncoder().encode(text.replace(/"(adPlacements|adSlots|playerAds)"(?=\s*:)/g, '"no_$1"').replace(/\\x22(adPlacements|adSlots|playerAds)\\x22(?=\s*:)/g, '\\x22no_$1\\x22'));
    } catch { /* as it came */ }
    filter.write(out);
    filter.close();
  };
}

// --- Hiding ---

browser.runtime.onMessage.addListener(async (m, sender) => {
  if (m.proceed) { if (sender.url?.startsWith(browser.runtime.getURL('danger.html')) && sender.frameId === 0) risky.add(hostOf(m.proceed)); return; }
  const tab = sender.tab?.id;
  if (m.video) return film(m.video, tab, sender.frameId);
  if (m.look) { if (reading.has(tab) && sender.frameId === 0) try { const l = JSON.parse(m.look); app.postMessage({ look: { size: +l.size || 0, light: l.light === true } }); } catch { /* nothing of ours */ } return; }
  if (tab === undefined || !sender.url) return;
  if (waiting) await start;
  if (pageOf(tab)?.free || offFor(sender.url)) return false;
  const host = hostOf(sender.url), free = sender.frameId === 0 ? pageOf(tab)?.names : filters.freedom(sender.url);
  const { css, work } = sorted(m.names ? filters.hidesNames(host, m.names.slice(0, 5000).map(String), free) : filters.hides(host, free));
  if (css.length) await browser.tabs.insertCSS(tab, { code: css.join('\n'), frameId: sender.frameId, cssOrigin: 'user', runAt: 'document_start', matchAboutBlank: true });
  return { work };
});

// --- The app's own player: what `video.js` in a page says, and what the app wants of it ---

const OVER_ALL = `[data-constellations-film] { ${Object.entries({
  position: 'fixed', inset: '0', width: '100%', height: '100%', 'min-width': '0', 'min-height': '0', 'max-width': 'none', 'max-height': 'none',
  margin: '0', padding: '0', border: '0', 'border-radius': '0', transform: 'none', translate: 'none', scale: 'none', rotate: 'none',
  'object-fit': 'contain', 'object-position': 'center', background: '#000', display: 'block', visibility: 'visible', opacity: '1',
  filter: 'none', 'clip-path': 'none', transition: 'none', animation: 'none',
}).map(([k, v]) => `${k}: ${v} !important`).join('; ')} } [data-constellations-film]::backdrop { background: #000 !important }`;
const films = new Map(); // tab -> the frame with the video
async function film(v, tab, frame) {
  if (tab === undefined) return;
  if (v.may) return settings.player;
  if (v.style) { await browser.tabs.insertCSS(tab, { code: OVER_ALL, frameId: frame, cssOrigin: 'user', runAt: 'document_start', matchAboutBlank: true }); return true; }
  if (v.here || v.on) films.set(tab, frame);
  // The part of the page that the video is in has to fill the page as well.
  if (v.raise) browser.tabs.sendMessage(tab, { player: 'raise', value: frame }).catch(() => {});
  if (v.on === false) browser.tabs.sendMessage(tab, { player: 'lower' }).catch(() => {});
  if (['on', 'text', 'subs', 'source'].some((k) => k in v) && tab === await front()) app.postMessage({ video: v });
}

// --- The app ---

async function active() {
  const [tab] = await browser.tabs.query({ active: true });
  return tab && pageOf(tab.id);
}

const reading = new Set(); // tabs where the reading view was opened
const front = async () => (await browser.tabs.query({ active: true }))[0]?.id;

const app = browser.runtime.connectNative('shields');
const asks = {
  calc(m) {
    let a = null;
    try { a = answerFor(m.text, m.rates || null); } catch { /* no answer */ }
    return a ? { text: a.text, copy: a.copy, detail: a.detail, needs: a.needs } : {};
  },
  async state(m) {
    const page = await active();
    return { count: page?.count || 0, off: offFor(m.url || ''), rules: filters.size, total, newest, scripts: scriptlets.named.size, disguised: disguised.all.length, ready: !waiting, skipped: filters.skipped };
  },
  async switch(m) {
    const site = plain(hostOf(m.url));
    if (!site) return {};
    if (m.on) off.delete(site); else off.add(site);
    await store.set({ off: [...off] });
    await forget();
    return { off: off.has(site) };
  },
  /** The desktop's reading view, on the page in front. */
  async read(m) {
    const target = { tabId: await front() };
    reading.add(target.tabId);
    await browser.scripting.executeScript({ target, world: 'MAIN', func: (look) => { Object.defineProperty(window, '__constellationsLook', { value: look, configurable: true }); }, args: [{ size: m.size, light: m.light }] });
    await browser.scripting.executeScript({ target, world: 'MAIN', files: ['reading.js'] });
    return { ok: true };
  },
  /** The whole page as a picture. Very long ones are cut, or their picture would not fit into memory. */
  async shot() {
    const tabId = await front();
    const [{ result: [w, h, dpr] }] = await browser.scripting.executeScript({ target: { tabId }, func: () => [document.documentElement.clientWidth, Math.max(document.documentElement.scrollHeight, innerHeight), devicePixelRatio] });
    const scale = Math.min(dpr, 2, Math.max(1, 16000 / h)), height = Math.min(h, 16000 / scale);
    return { picture: await browser.tabs.captureTab(tabId, { format: 'jpeg', quality: 90, rect: { x: 0, y: 0, width: w, height }, scale }), cut: height < h };
  },
  async player(m) {
    const tab = await front();
    if (tab === undefined) return {};
    if (m.to === 'leave') browser.tabs.sendMessage(tab, { player: 'lower' }).catch(() => {});
    browser.tabs.sendMessage(tab, { player: m.to, value: m.value }, { frameId: films.get(tab) ?? 0 }).catch(() => { if (m.to === 'take') app.postMessage({ video: { on: false, none: true } }); });
    return {};
  },
  off: () => ({ sites: [...off].sort() }),
  /** What a danger list says about an address, for files that are fetched without a page. */
  danger: (m) => ({ what: dangerOf(m.url) || '' }),
  clean: (m) => ({ url: links.better(m.url, '') || m.url }),
  async set(m) {
    await ready;
    const before = settings;
    settings = { ...settings, ...m.settings };
    if (JSON.stringify(before) === JSON.stringify(settings)) return {};
    await store.set({ settings });
    if (['cookies', 'own'].some((k) => before[k] !== settings[k]) || `${before.languages}` !== `${settings.languages}`) { build(); keepFresh(); } else await forget();
    return {};
  },
  async refresh() { await store.set({ ages: { commits: (await store.get({ ages: {} })).ages.commits } }); return { failed: await keepFresh(), newest }; },
};
app.onMessage.addListener(async (m) => { const f = Object.hasOwn(asks, m.ask) && asks[m.ask]; if (f) app.postMessage({ id: m.id, ...(await Promise.resolve(f(m)).catch((e) => { console.error(m.ask, e); return {}; })) }); });
app.postMessage({ hello: true, base: browser.runtime.getURL('') });
