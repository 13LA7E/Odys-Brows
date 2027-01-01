// Shields of the phone app: a built-in extension of the engine. Only this page talks to the app (one port);
// the script in web pages (page.js) talks only to this page, and web pages talk to neither.
import { Filters, hostOf, siteOf, sorted } from './match.js';
import { LISTS, COOKIES, DISGUISED, DETOURS, FOLLOWERS, AFTER, DAILY, SELDOM, forLanguages } from './lists.js';
import { Scriptlets, SOURCES, COMMITS } from './scriptlets.js';
import { Links, Disguised } from './links.js';
import { answerFor } from './calc.js';

/** The longest a page waits at the very start; until the lists are there only the basic rules hold. */
const PATIENCE = 1500;
const HEAD = 'list:';
/** To be raised when match.js, compile.js or baseline.txt change: what was made of the lists is then made anew. */
const EDITION = 1;

let filters = new Filters();
let dangers = []; // [what, Filters]
let scriptlets = null; // read when the first page needs one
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
const wanted = () => [...LISTS, ...(settings.cookies ? COOKIES : []), ...forLanguages(settings.languages)];

// What is large lies in a store of its own. The browser's `storage.local` would send every change of it, old and new,
// through the app's main process, which keeps the memory.
const shelf = new Promise((ok, no) => { const r = indexedDB.open('shields', 1); r.onupgradeneeded = () => r.result.createObjectStore('big'); r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
const big = async (mode, does) => { const db = await shelf; return new Promise((ok, no) => { const t = db.transaction('big', mode), r = does(t.objectStore('big')); t.oncomplete = () => ok(r?.result); t.onerror = t.onabort = () => no(t.error); }); };
const fetched = (name) => big('readonly', (o) => o.get(name));
const keep = (name, what) => big('readwrite', (o) => { o.put(what, name); });
/** Versions before 0.0.8 kept it all in the other one. */
async function moveOver() {
  const old = await store.get(null), names = Object.keys(old).filter((k) => k.startsWith(HEAD) || k === 'scripts' || k === 'disguised');
  for (const k of names) await keep(k, k.startsWith(HEAD) ? old[k].text : old[k]);
  if (names.length) await store.remove(names);
}

/** What the lists in use are, as one line: when it changes they are read anew. */
const wish = () => JSON.stringify([EDITION, settings.own, wanted().map((l) => l.name)]);
const take = (p) => { filters = new Filters(p.main); dangers = p.dangers.map(([what, kept]) => [what, new Filters(kept)]); };

let building = Promise.resolve();
/** Reads the lists that are in store anew, in a thread of its own; until it is done the old ones hold. */
const build = () => (building = building.then(async () => {
  const want = wish(), worker = new Worker('compile.js', { type: 'module' });
  try {
    const made = new Promise((ok, no) => { worker.onmessage = (e) => ok(e.data); worker.onerror = (e) => no(new Error(e.message)); });
    worker.postMessage({ text: await (await fetch('baseline.txt')).text() });
    if (settings.own) worker.postMessage({ text: settings.own });
    let some = false;
    for (const l of wanted()) { const text = await fetched(HEAD + l.name); if (text) { some = true; worker.postMessage({ text, trusted: l.trusted, cookies: l.cookies, danger: l.danger }); } }
    worker.postMessage({ done: true });
    const pack = await made;
    take(pack);
    if (some) await keep('pack', { ...pack, wish: want });
  } finally { worker.terminate(); }
  await aside();
  await forget();
}).catch((e) => console.error(e)));

/** The smaller things beside the lists. */
async function aside() {
  scriptlets = null;
  disguised = new Disguised(await fetched('disguised'));
  const kept = await store.get({ detours: '[]', followers: '[]' });
  links = new Links(kept.detours, kept.followers);
}
let unpacking = null;
/** The page scripts: a megabyte of text, for which few sites have a use. */
const scripts = () => (scriptlets ? Promise.resolve(scriptlets) : (unpacking ??= fetched('scripts').then((all) => { unpacking = null; return (scriptlets ??= new Scriptlets().read(all || [])); })));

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
  let changed = 0, aids = 0, failed = 0;
  for (const l of wanted()) if (old(l.name, l.daily ? DAILY : AFTER)) jobs.push(async () => {
    const t = await text(l.url, l.least);
    if (t !== await fetched(HEAD + l.name)) { await keep(HEAD + l.name, t); changed++; }
    ages[l.name] = now;
  });
  for (const [name, url] of [['detours', DETOURS], ['followers', FOLLOWERS]]) if (old(name, AFTER)) jobs.push(async () => { await store.set({ [name]: await text(url) }); ages[name] = now; aids++; });
  if (ages.commits !== COMMITS) jobs.push(async () => {
    const all = [];
    for (let i = 0; i < SOURCES.length; i += 6) all.push(...await Promise.all(SOURCES.slice(i, i + 6).map(async (s) => [s.name, await text(s.url)])));
    await keep('scripts', all); ages.commits = COMMITS; aids++;
  });
  // The names of disguised trackers are 10 MB and change little: last.
  if (old('disguised', SELDOM)) jobs.push(async () => { const t = []; for (const u of DISGUISED) t.push(await text(u, 1000)); await keep('disguised', await names(t)); ages.disguised = now; aids++; });
  const worker = async () => { for (let j; (j = jobs.shift());) { try { await j(); } catch { failed++; } } };
  await Promise.all([worker(), worker(), worker(), worker(), worker()]);
  newest = Math.max(0, ...Object.values(ages).filter((x) => typeof x === 'number'));
  await store.set({ ages });
  return { changed, aids, failed };
}

/** Ten megabytes of names, read elsewhere too. */
const names = (texts) => new Promise((ok, no) => { const w = new Worker('disguised.js', { type: 'module' }); const end = (f) => (e) => { w.terminate(); f(e.data ?? e); }; w.onmessage = end(ok); w.onerror = end(no); w.postMessage(texts); });

let refreshing = null, retry = 60 * 1000;
const keepFresh = () => (refreshing ??= (async () => {
  const { changed, aids, failed } = await refresh();
  if (changed) await build(); else if (aids) { await aside(); await forget(); }
  if (failed) { setTimeout(keepFresh, retry); retry = Math.min(retry * 2, 3600 * 1000); }
  refreshing = null;
  return failed;
})().catch(() => { refreshing = null; return 1; }));

const ready = (async () => {
  const kept = await store.get({ off: [], settings: {}, ages: {}, total: 0 });
  off = new Set(kept.off); settings = { ...settings, ...kept.settings }; total = kept.total;
  newest = Math.max(0, ...Object.values(kept.ages).filter((x) => typeof x === 'number'));
  let pack = await fetched('pack');
  if (!pack) await moveOver();
  if (pack) take(pack);
  await aside();
  // Nothing waits for this one.
  if (pack?.wish !== wish()) build();
})().catch((e) => console.error(e));
let waiting = true;
const start = Promise.race([ready, new Promise((r) => setTimeout(r, PATIENCE))]).then(() => { waiting = false; });
// What is old is fetched when the first pages have had their turn.
ready.then(() => setTimeout(keepFresh, newest ? 20000 : 0));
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
  heard.delete(d.tabId);
  frames.delete(d.tabId); tellFilm(d.tabId);
  feet.delete(d.tabId);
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
    const stop = (all) => { const instead = all.instead(hit.instead); return instead ? { redirectUrl: instead } : { cancel: true }; };
    return !hit?.instead ? { cancel: true } : scriptlets ? stop(scriptlets) : scripts().then(stop);
  }
  const pruned = d.method === 'GET' && filters.pruned(req);
  if (pruned) return { redirectUrl: pruned };
  withoutVideoAds(d);
  return d.type === 'sub_frame' ? scriptsFor(d.url) : {};
}
browser.webRequest.onBeforeRequest.addListener((d) => (waiting ? start.then(() => decide(d)) : decide(d)), { urls: ['<all_urls>'] }, ['blocking']);
browser.tabs.onRemoved.addListener((id) => { pages.delete(id); frames.delete(id); feet.delete(id); heldIn.delete(id); heard.delete(id); });

// --- What a page plays, so that it can be kept: whole files, and lists of pieces ---

const heard = new Map(); // tab -> address -> what it is
const sent = new Map(); // a request that was sent on to another address -> the one it began with
browser.webRequest.onBeforeRedirect.addListener((d) => { if (!sent.has(d.requestId)) sent.set(d.requestId, d.url); if (sent.size > 60) sent.delete(sent.keys().next().value); }, { urls: ['<all_urls>'], types: ['media', 'xmlhttprequest'] });
const headOf = (d, name) => d.responseHeaders?.find((h) => h.name.toLowerCase() === name)?.value || '';
browser.webRequest.onResponseStarted.addListener((d) => {
  if (d.tabId < 0 || d.statusCode >= 400 || /(^|\.)googlevideo\.com$/.test(hostOf(d.url))) return;
  const type = headOf(d, 'content-type').split(';')[0].trim().toLowerCase(), path = d.url.split(/[?#]/)[0];
  let kind = '', size = 0;
  if (/mpegurl/.test(type) || /\.m3u8$/i.test(path)) kind = 'list';
  else if (/^video\//.test(type) || (d.type === 'media' && /octet-stream|mp4/.test(type))) {
    size = +(/\/(\d+)\s*$/.exec(headOf(d, 'content-range'))?.[1] || headOf(d, 'content-length')) || 0;
    // Pieces of a film are no film.
    if (/mp2t|iso\.segment/.test(type) || /\.(m4s|ts|cmfv|cmfa)$/i.test(path) || (d.type !== 'media' && size < 3e6)) return;
    kind = 'file';
  }
  if (!kind) return;
  if (!heard.has(d.tabId)) heard.set(d.tabId, new Map());
  const all = heard.get(d.tabId);
  all.delete(d.url); all.set(d.url, { url: d.url, kind, type, size, asked: sent.get(d.requestId) || d.url, frame: d.frameId, media: d.type === 'media' });
  // A list with many previews must not push the film out: what a <video> asked for goes first.
  if (all.size > 40) all.delete([...all.values()].find((x) => x.media)?.url ?? all.keys().next().value);
}, { urls: ['<all_urls>'], types: ['media', 'xmlhttprequest', 'object', 'other'] }, ['responseHeaders']);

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
    const calls = filters.calls(host);
    registered.set(host, !calls.length ? null : scripts().then((all) => all.script(calls)).then((code) => (code ? browser.contentScripts.register({ matches: [`*://${host}/*`], js: [{ code }], runAt: 'document_start', allFrames: true, matchAboutBlank: true, world: 'MAIN' }) : null)).catch((e) => { console.error(host, e); return null; }));
    if (registered.size > 400) { const [first] = registered.keys(); drop(first); }
  }
  const r = registered.get(host);
  return r ? r.then(() => ({})) : {};
}
async function drop(host) { const r = registered.get(host); registered.delete(host); (await r)?.unregister(); }
const forget = () => Promise.all([...registered.keys()].map(drop));

/**
 * YouTube sends its video ads as a plan inside the page and the player's answers. Renamed, the player finds none. It goes
 * on piece by piece, cut at a comma: no name has one in it, and none is ever a part of a letter.
 */
const PLAN = /"(adPlacements|adSlots|playerAds)"(?=\s*:)/g, PLAN_WRITTEN = /\\x22(adPlacements|adSlots|playerAds)\\x22(?=\s*:)/g;
function withoutVideoAds(d) {
  if (!/^https:\/\/(www|m|music)\.youtube\.com\/(watch|shorts\/|youtubei\/v1\/(player|get_watch|reel\/))/.test(d.url)) return;
  const filter = browser.webRequest.filterResponseData(d.requestId);
  let rest = new Uint8Array(0);
  const send = (bytes) => {
    if (!bytes.length) return;
    let out = bytes;
    try {
      // "fatal": anything that is not text goes on exactly as it came.
      const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
      if (/adPlacements|adSlots|playerAds/.test(text)) out = new TextEncoder().encode(text.replace(PLAN, '"no_$1"').replace(PLAN_WRITTEN, '\\x22no_$1\\x22'));
    } catch { /* as it came */ }
    filter.write(out);
  };
  filter.ondata = (e) => {
    const all = new Uint8Array(rest.length + e.data.byteLength);
    all.set(rest); all.set(new Uint8Array(e.data), rest.length);
    const cut = all.lastIndexOf(0x2c) + 1;
    send(all.subarray(0, cut));
    rest = all.slice(cut);
  };
  filter.onstop = () => { send(rest); filter.close(); };
}

// --- Hiding ---

/** Tab -> the name typed last to sign in with. Only in memory, and only for some minutes. */
const named = new Map();
const capturing = new Set(); // tabs that were given the camera or the microphone
browser.tabs.onRemoved.addListener((tab) => { named.delete(tab); capturing.delete(tab); });
browser.runtime.onMessage.addListener(async (m, sender) => {
  if (m.proceed) { if (sender.url?.startsWith(browser.runtime.getURL('danger.html')) && sender.frameId === 0) risky.add(hostOf(m.proceed)); return; }
  const tab = sender.tab?.id;
  if (m.video) return film(m.video, tab, sender.frameId);
  if ('foot' in m) { if (sender.frameId === 0) { feet.set(tab, { foot: +m.foot || 0, colour: +m.colour }); tellFoot(tab); } return; }
  if (m.capture) { capturing.add(tab); return; }
  if ('read' in m) { if (sender.frameId === 0 && tab === await front()) app.postMessage({ read: +m.read, left: +m.left || 0, url: sender.url }); return; }
  if (m.look) { if (reading.has(tab) && sender.frameId === 0) try { const l = JSON.parse(m.look); app.postMessage({ look: { size: +l.size || 0, light: l.light === true } }); } catch { /* nothing of ours */ } return; }
  if (tab === undefined || !sender.url) return;
  if (m.named) { if (!sender.tab.incognito) named.set(tab, { name: String(m.named).slice(0, 200), host: hostOf(sender.url), at: Date.now() }); return; }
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
}).map(([k, v]) => `${k}: ${v} !important`).join('; ')} } [data-constellations-fill] [data-constellations-film] { object-fit: cover !important } [data-constellations-film]::backdrop { background: #000 !important }`;
const { LEAST, files } = globalThis.constellationsFilm; // film.js
/** Tab -> part of the page -> what plays there. A page can have videos in frames; the one that weighs most is its film. */
const frames = new Map();
const filmOf = (tab) => { let top = null; for (const [frame, f] of frames.get(tab) || []) if (!top || f.weight > top.weight) top = { ...f, frame }; return top; };
const heldIn = new Map(); // tab -> the part of the page with the video that the owner held last
const feet = new Map(); // tab -> how high the bar at its lower edge is (foot.js)
async function tellFoot(tab) { if (tab !== await front()) return; const url = await pageAt(tab); app.postMessage({ foot: 0, colour: -1, ...feet.get(tab), url }); }
const taken = new Map(); // tab -> the frame whose video our player has
const frameOf = (tab) => taken.get(tab) ?? filmOf(tab)?.frame ?? 0;
// Both say which page they are about: by the time they arrive another tab may be in front.
const pageAt = async (tab) => (await browser.tabs.get(tab).catch(() => null))?.url || '';
async function tellFilm(tab) { if (tab !== await front()) return; const url = await pageAt(tab), f = filmOf(tab); app.postMessage({ film: f && f.weight >= LEAST ? f : {}, url }); }
async function film(v, tab, frame) {
  if (tab === undefined) return;
  if (v.may) return settings.player;
  if (v.style) { await browser.tabs.insertCSS(tab, { code: OVER_ALL, frameId: frame, cssOrigin: 'user', runAt: 'document_start', matchAboutBlank: true }); return true; }
  if (v.film) { if (!frames.has(tab)) frames.set(tab, new Map()); frames.get(tab).set(frame, v.film); return tellFilm(tab); }
  if (v.held) { heldIn.set(tab, frame); if (tab === await front()) app.postMessage({ video: v }); return; }
  if (v.on) taken.set(tab, frame); else if (v.on === false) taken.delete(tab);
  // The part of the page that the video is in has to fill the page as well.
  if (v.raise) browser.tabs.sendMessage(tab, { player: 'raise', value: frame }).catch(() => {});
  if (v.on === false) browser.tabs.sendMessage(tab, { player: 'lower' }).catch(() => {});
  if (['on', 'text', 'subs', 'sizes', 'refused'].some((k) => k in v) && tab === await front()) app.postMessage({ video: v });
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
    return { count: page?.count || 0, films: heard.get(await front())?.size || 0, off: offFor(m.url || ''), rules: filters.size, total, newest, scripts: (await scripts()).named.size, disguised: disguised.all.length, ready: !waiting, skipped: filters.skipped };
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
    // Something plays that no part of the page has told of.
    if (m.to === 'look') { browser.tabs.sendMessage(tab, { player: 'look' }).catch(() => {}); return {}; }
    if (m.to === 'leave') browser.tabs.sendMessage(tab, { player: 'lower' }).catch(() => {});
    browser.tabs.sendMessage(tab, { player: m.to, value: m.value }, { frameId: m.value === 'held' ? heldIn.get(tab) ?? 0 : frameOf(tab) }).catch(() => { if (m.to === 'take') app.postMessage({ video: { on: false, none: true } }); });
    if (m.to === 'leave') taken.delete(tab);
    return {};
  },
  /** The page's film, or the video that was held (`held`), as files (`mine`), and what else it loaded, the newest first. */
  async films(m) {
    const tab = await front(), frame = m.held ? heldIn.get(tab) ?? 0 : frameOf(tab);
    const v = await browser.tabs.sendMessage(tab, { player: 'source', value: m.held ? 'held' : '' }, { frameId: frame }).catch(() => null);
    const { mine, rest } = files([...(heard.get(tab)?.values() || [])].reverse(), v && { ...v, frame });
    return { mine, rest, length: v?.length || 0, page: v?.page || '', title: (await browser.tabs.get(tab)).title || '', guarded: !!v?.guarded };
  },
  /** The page in front was changed: what does it play? */
  async film() { const tab = await front(); tellFilm(tab); tellFoot(tab); browser.tabs.sendMessage(tab, { read: 'again' }, { frameId: 0 }).catch(() => {}); return {}; },
  /** The camera and the microphone of the page at `url` are let go of. */
  async capture(m) { for (const tab of capturing) if (capturing.size === 1 || await pageAt(tab) === m.url) browser.tabs.sendMessage(tab, { capture: 'stop' }).catch(() => {}); return {}; },
  /** The icons that the page in front names, the largest first. */
  async icons() {
    const [r] = await browser.scripting.executeScript({ target: { tabId: await front() }, func: () => [...document.querySelectorAll('link[rel~="icon"], link[rel^="apple-touch-icon"]')].filter((l) => !/svg/.test(l.type + l.href.split('?')[0].slice(-4))).map((l) => [Math.max(...String(l.sizes || '').match(/\d+/g)?.map(Number) || [/apple/.test(l.rel) ? 180 : 32]), l.href]).sort((a, b) => b[0] - a[0]).map((l) => l[1]).concat(`${location.origin}/apple-touch-icon.png`, `${location.origin}/favicon.ico`).slice(0, 8) });
    return { icons: r.result };
  },
  /** Whose password it may be that was just typed in the page in front. */
  async named() { const n = named.get(await front()); return n && Date.now() - n.at < 180000 ? { name: n.name, host: n.host } : {}; },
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
