// The ad blocker of the phone app: a built-in extension of the engine. Only this page talks to the app
// (one port); the script in web pages (page.js) talks only to this page, and web pages talk to neither.
import { Filters, hostOf } from './match.js';
import { answerFor } from './calc.js';

const LISTS = [
  'https://easylist.to/easylist/easylist.txt',
  'https://easylist.to/easylist/easyprivacy.txt',
];
const MAX_AGE = 4 * 24 * 3600 * 1000;
/** The longest a page waits for the lists at the very start; without them only the basic rules hold. */
const PATIENCE = 2500;

let filters = new Filters();
let off = new Set(); // sites where the owner has switched the blocker off
let fetched = 0;
const pages = new Map(); // tab -> { url, count, free }

const pageOf = (tab) => pages.get(tab);
const offFor = (url) => { const h = hostOf(url); return off.has(h.replace(/^(www|m)\./, '')); };

async function build(texts) {
  const f = new Filters();
  f.add(await (await fetch('baseline.txt')).text());
  for (const t of texts) f.add(t);
  filters = f;
}

async function refresh() {
  const texts = [];
  for (const url of LISTS) {
    const r = await fetch(url, { credentials: 'omit', cache: 'no-cache' });
    const text = r.ok ? await r.text() : '';
    // An error page or half a file must not replace a good list.
    if (!/^\[Adblock/.test(text) || text.length < 100000) throw new Error('not a list');
    texts.push(text);
  }
  await build(texts);
  fetched = Date.now();
  await browser.storage.local.set({ texts, fetched });
}

async function keepFresh() {
  if (Date.now() - fetched < MAX_AGE) return;
  try { await refresh(); } catch { setTimeout(keepFresh, 60 * 1000); return; }
}

const ready = (async () => {
  const kept = await browser.storage.local.get({ off: [], texts: [], fetched: 0 });
  off = new Set(kept.off);
  fetched = kept.texts.length ? kept.fetched : 0;
  await build(kept.texts);
})().catch(() => {});
let waiting = true;
const start = Promise.race([ready, new Promise((r) => setTimeout(r, PATIENCE))]).then(() => { waiting = false; });
ready.then(keepFresh);
setInterval(keepFresh, 6 * 3600 * 1000);

function decide(d) {
  if (d.type === 'main_frame') {
    pages.set(d.tabId, { url: d.url, count: 0, free: offFor(d.url) || filters.freePage(d.url) });
    if (!pageOf(d.tabId).free) withoutVideoAds(d);
    return {};
  }
  // The first page can be on its way before this extension has started.
  if (!pageOf(d.tabId) && d.tabId >= 0) {
    const url = d.frameAncestors?.at(-1)?.url || d.documentUrl || d.originUrl || '';
    pages.set(d.tabId, { url, count: 0, free: offFor(url) || filters.freePage(url) });
  }
  const page = pageOf(d.tabId);
  if (page?.free) return {};
  if (!filters.blocks(d.url, d.type, d.documentUrl || d.originUrl || page?.url)) { withoutVideoAds(d); return {}; }
  if (page) page.count++;
  return { cancel: true };
}
browser.webRequest.onBeforeRequest.addListener((d) => (waiting ? start.then(() => decide(d)) : decide(d)), { urls: ['<all_urls>'] }, ['blocking']);
browser.tabs.onRemoved.addListener((id) => pages.delete(id));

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

const css = (selectors) => selectors.map((s) => `${s}{display:none!important}`).join('\n');

browser.runtime.onMessage.addListener(async (m, sender) => {
  const tab = sender.tab?.id;
  if (tab === undefined || !sender.url) return;
  if (waiting) await start;
  if (pageOf(tab)?.free || offFor(sender.url)) return false;
  const host = hostOf(sender.url);
  const hide = m.names ? filters.hidesNames(host, m.names.slice(0, 5000).map(String)) : filters.hides(host);
  if (hide.length) await browser.tabs.insertCSS(tab, { code: css(hide), frameId: sender.frameId, cssOrigin: 'user', runAt: 'document_start', matchAboutBlank: true });
  return true;
});

async function active() {
  const [tab] = await browser.tabs.query({ active: true });
  return tab && pageOf(tab.id);
}

const app = browser.runtime.connectNative('shields');
app.onMessage.addListener(async (m) => {
  const answer = (o) => app.postMessage({ id: m.id, ...o });
  if (m.ask === 'calc') {
    let a = null;
    try { a = answerFor(m.text, null); } catch { /* no answer */ }
    answer(a?.text ? { text: a.text, copy: a.copy, detail: a.detail } : {});
  } else if (m.ask === 'state') {
    const page = await active();
    answer({ count: page?.count || 0, off: offFor(m.url || ''), rules: filters.block.size, fetched });
  } else if (m.ask === 'switch') {
    const site = hostOf(m.url).replace(/^(www|m)\./, '');
    if (!site) return;
    if (m.on) off.delete(site); else off.add(site);
    await browser.storage.local.set({ off: [...off] });
    answer({ off: off.has(site) });
  }
});
