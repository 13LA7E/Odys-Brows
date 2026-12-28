// Reads filter lists in Adblock syntax (with uBlock's additions) and decides about requests. A rule it does
// not fully understand is left out: better an ad too many than a broken page. Checked by android/test/test_match.js.

const TYPES = {
  script: 'script', image: 'image', stylesheet: 'stylesheet', css: 'stylesheet', object: 'object', xmlhttprequest: 'xhr', xhr: 'xhr',
  subdocument: 'frame', frame: 'frame', ping: 'ping', beacon: 'ping', media: 'media', font: 'font', websocket: 'websocket', other: 'other',
};
/** What the engine calls a request, in the words of the lists. */
const KIND = {
  script: 'script', image: 'image', imageset: 'image', stylesheet: 'stylesheet', object: 'object', xmlhttprequest: 'xhr',
  sub_frame: 'frame', ping: 'ping', beacon: 'ping', csp_report: 'ping', media: 'media', font: 'font', websocket: 'websocket', main_frame: 'doc',
};
// Words that are in so many addresses that looking under them is no help.
const COMMON = new Set(['http', 'https', 'www', 'com', 'net', 'org', 'html', 'js', 'php', 'jpg', 'png', 'gif', 'css']);

export function hostOf(url) {
  const m = /^[a-z][a-z0-9+.-]*:\/\/(?:[^/?#@]*@)?(\[[^\]]*\]|[^/?#:]*)/i.exec(url);
  return m ? m[1].toLowerCase().replace(/\.$/, '') : '';
}

// The endings under which people register names, as far as needed here: "example.co.uk" is one site.
const SECOND = new Set(['co', 'com', 'org', 'net', 'gov', 'edu', 'ac', 'or', 'ne', 'go', 'gob', 'nom', 'mil']);

export function siteOf(host) {
  if (/^[\d.]+$/.test(host) || host.startsWith('[')) return host;
  const p = host.split('.');
  if (p.length <= 2) return host;
  const two = p[p.length - 1].length === 2 && SECOND.has(p[p.length - 2]);
  return p.slice(two ? -3 : -2).join('.');
}

/** `host` and everything above it: a.b.com, b.com, com. */
function* above(host) {
  for (let h = host; h;) {
    yield h;
    const dot = h.indexOf('.');
    if (dot < 0) return;
    h = h.slice(dot + 1);
  }
}

/** Under which names a rule can mean this host, longest first; "google.*" is google with any ending. */
function names(host) {
  const out = [...above(host)];
  const site = siteOf(host);
  const end = site.indexOf('.');
  if (end > 0 && !/^[\d.]+$/.test(host)) for (const h of above(host.slice(0, host.length - site.length + end))) out.push(`${h}.*`);
  return out;
}

function domains(text, split) {
  const on = [], off = [];
  for (const d of text.toLowerCase().split(split)) {
    const name = d[0] === '~' ? d.slice(1) : d;
    if (!name || name.includes('/') || /\*(?!$)|[^.]\*$/.test(name)) return null;
    (d[0] === '~' ? off : on).push(name);
  }
  return { on: on.length ? new Set(on) : null, off: off.length ? new Set(off) : null };
}

/** The longest name that is listed decides: "domain=a.com|~shop.a.com". */
function allowed(list, all) {
  if (!list) return true;
  for (const h of all) {
    if (list.off?.has(h)) return false;
    if (list.on?.has(h)) return true;
  }
  return !list.on;
}

const escape = (s) => s.replace(/[.+?${}()|[\]\\/]/g, '\\$&');

function pattern(text) {
  let t = text, start = '', end = '';
  if (t.startsWith('||')) { start = '^[a-z][a-z0-9+.-]*:\\/\\/(?:[^/?#]*\\.)?'; t = t.slice(2); } else if (t[0] === '|') { start = '^'; t = t.slice(1); }
  if (t.endsWith('|')) { end = '$'; t = t.slice(0, -1); }
  const body = escape(t.replace(/^\*+|\*+$/g, '')).replace(/\*+/g, '.*').replace(/\^/g, '(?:[^\\w.%-]|$)');
  return start + body + end;
}

/** Whole words that every address a rule fits must have. */
function needs(text) {
  const out = [], t = text.toLowerCase();
  for (const m of t.matchAll(/[a-z0-9%]{2,}/g)) {
    const before = t[m.index - 1], after = t[m.index + m[0].length];
    // Next to a star, or at an open end, it can be a part of a longer word.
    if (before === '*' || after === '*' || before === undefined || after === undefined || COMMON.has(m[0])) continue;
    out.push(m[0]);
  }
  return out;
}

const words = (url) => url.toLowerCase().match(/[a-z0-9%]{2,}/g) || [];

/** 53 bits of a name: enough to tell a million of them apart. */
export function hash(s) {
  let a = 0xdeadbeef, b = 0x41c6ce57;
  for (let i = 0; i < s.length; i++) { const c = s.charCodeAt(i); a = Math.imul(a ^ c, 2654435761); b = Math.imul(b ^ c, 1597334677); }
  a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909);
  b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909);
  return 4294967296 * (2097151 & b) + (a >>> 0);
}
/** Names are looked up as numbers: 49 bits of the name, and above them what kind of thing it is. */
const ROOM = 2 ** 49;
const number = (name) => hash(name) % ROOM;

const HOST_RULE = /^\|\|([a-z0-9][a-z0-9.-]*)\^(\$third-party|\$3p)?$/;
const ANY = { text: '||host^', whole: true }, THIRD = { text: '||host^$third-party', whole: true, third: true };
const NONE = [];

/**
 * What the lists say, as sorted numbers and one long text instead of half a million small objects: it comes back from
 * the disk in one piece, and a rule is only taken apart when a request comes near it. Every thing kept has a number;
 * `keys` are the names it is found under (as `number`, after their kind), `refs` the numbers that belong to them. 0 and 1 are ANY and THIRD.
 */
class Store {
  constructor(kept) {
    this.keys = kept?.keys || new Float64Array(0); this.refs = kept?.refs || new Uint32Array(0);
    this.at = kept?.at || new Uint32Array(1); this.text = kept?.text || new Uint8Array(0);
    this.counts = kept?.counts || {};
    this.names = []; this.numbers = []; this.values = []; this.gone = new Set(); this.fresh = false; // while lists are read
    this.open = new Map();
  }

  keep(value) { return this.values.push(value) + 1; }
  put(kind, name, n) { this.names.push(kind * ROOM + number(name)); this.numbers.push(n); this.fresh = true; }
  drop(kind, name) { this.gone.add(kind * ROOM + number(name)); this.fresh = true; }
  count(kind) { this.counts[kind] = (this.counts[kind] || 0) + 1; }

  /** Puts what was read into its final shape. */
  seal() {
    if (!this.fresh) return;
    this.fresh = false;
    const { names, numbers } = this;
    const order = Uint32Array.from(names.keys()).filter((i) => !this.gone.has(names[i])).sort((a, b) => names[a] - names[b] || a - b);
    this.keys = Float64Array.from(order, (i) => names[i]);
    this.refs = Uint32Array.from(order, (i) => numbers[i]);
    this.at = new Uint32Array(this.values.length + 1);
    const pen = new TextEncoder();
    let page = new Uint8Array(this.values.reduce((n, v) => n + v.length, 0) + 4096), end = 0;
    this.values.forEach((v, i) => {
      // A letter takes three bytes at most.
      if (page.length - end < v.length * 3) { const more = new Uint8Array(page.length * 2 + v.length * 3); more.set(page); page = more; }
      end += pen.encodeInto(v, page.subarray(end)).written;
      this.at[i + 1] = end;
    });
    this.text = page.slice(0, end);
    this.open.clear();
  }

  /** The numbers of what is kept under a name. */
  under(kind, name) { return this.find(kind * ROOM + number(name)); }
  find(x) {
    if (this.fresh) this.seal();
    const k = this.keys;
    let lo = 0, hi = k.length;
    while (lo < hi) { const mid = (lo + hi) >>> 1; if (k[mid] < x) lo = mid + 1; else hi = mid; }
    if (k[lo] !== x) return NONE;
    const out = [];
    for (; k[lo] === x; lo++) out.push(this.refs[lo]);
    return out;
  }

  value(n) { return READ.decode(this.text.subarray(this.at[n - 2], this.at[n - 1])); }
  all(kind, name) { return this.under(kind, name).map((n) => this.value(n)); }

  rule(n) {
    if (n < 2) return n ? THIRD : ANY;
    let r = this.open.get(n);
    if (!r) {
      r = parse(this.value(n));
      if (hostOnly(r)) r.whole = true;
      if (this.open.size > 4000) this.open.clear();
      this.open.set(n, r);
    }
    return r;
  }
}
const READ = new TextDecoder();
const hostOnly = (rule) => !rule.regex && /^\|\|([a-z0-9][a-z0-9.-]*)\^$/.exec(rule.text)?.[1];

/** The rules of one kind. */
class Rules {
  constructor(store, kind) { this.store = store; this.kind = kind; this.known = new Set(); this.often = new Map(); this.loose = null; }
  get size() { return this.store.counts[this.kind] || 0; }

  add(rule, line) {
    const { store, kind, often } = this, n = store.keep(line), host = hostOnly(rule);
    store.count(kind); this.loose = null;
    if (host) { store.put(kind, `|${host}`, n); return; }
    // Under the word that the fewest others are kept under.
    let word = '', least = Infinity;
    if (!rule.regex) for (const w of needs(rule.text)) { const c = often.get(w) || 0; if (c < least || (c === least && w.length > word.length)) { word = w; least = c; } }
    // Without a word of its own, or with one that many have, it is looked for under the sites it is meant for.
    if (rule.from?.on && (!word || (least > 30 && rule.from.on.size < 6))) { for (const h of rule.from.on) store.put(kind, `@${h}`, n); store.counts[`${kind}@`] = 1; } else if (word) { often.set(word, least + 1); store.put(kind, ` ${word}`, n); } else store.put(kind, '*', n);
  }

  addHost(host, n) {
    if (this.known.has(host + n)) return;
    this.known.add(host + n);
    this.store.count(this.kind);
    this.store.put(this.kind, `|${host}`, n);
  }

  /** The first rule that fits, or with `all` a list of every one. */
  find(req, all = null) {
    if (!this.size) return all;
    const { store, kind } = this, base = kind * ROOM;
    const see = (r) => { if (!fits(r, req)) return false; if (!all) return true; all.push(r); return false; };
    // The names of a request are made into numbers once, for all kinds of rules.
    const keys = (req.keys ??= { near: [...[...above(req.host)].map((h) => number(`|${h}`)), ...[...req.words].map((w) => number(` ${w}`))], from: req.fromNames.map((h) => number(`@${h}`)) });
    for (const k of keys.near) for (const n of store.find(base + k)) { const r = store.rule(n); if (see(r)) return r; }
    if (store.counts[`${kind}@`]) for (const k of keys.from) for (const n of store.find(base + k)) { const r = store.rule(n); if (see(r)) return r; }
    if (store.fresh) store.seal();
    for (const r of (this.loose ??= store.under(kind, '*').map((n) => store.rule(n)))) if (see(r)) return r;
    return all;
  }
}

function fits(r, req) {
  // A whole page is only meant by a rule that says so.
  if (r.types ? !r.types.has(req.kind) : req.kind === 'doc' && !r.any) return false;
  if (r.not?.has(req.kind)) return false;
  if (r.third !== undefined && r.third !== req.third) return false;
  if (r.methods && !r.methods.has(req.method)) return false;
  if (r.from && !allowed(r.from, req.fromNames)) return false;
  if (r.to && !allowed(r.to, req.hostNames)) return false;
  if (r.but && req.hostNames.some((h) => r.but.has(h))) return false;
  if (r.whole) return true;
  // The longest piece of plain text in it is looked for first: most rules end here.
  if (r.piece === undefined) r.piece = r.regex || r.exact ? '' : r.text.split(/[*^|]+/).reduce((a, b) => (b.length > a.length ? b : a), '').toLowerCase();
  if (r.piece && !req.low.includes(r.piece)) return false;
  if (r.re === undefined) { try { r.re = new RegExp(r.regex || pattern(r.text), r.exact ? '' : 'i'); } catch { r.re = null; } }
  return !!r.re && r.re.test(req.url);
}

/** Splits at commas, but not those inside a regular expression or after a backslash. */
function options(text) {
  const out = [];
  let from = 0, inside = false;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '\\') { i++; continue; }
    if (text[i] === '/' && (inside ? /[,i]|$/y.test(text.slice(i + 1, i + 2)) || i + 1 === text.length : text[i - 1] === '=')) inside = !inside;
    if (text[i] === ',' && !inside) { out.push(text.slice(from, i)); from = i + 1; }
  }
  out.push(text.slice(from));
  return out;
}

const HIDING = { generichide: 'ghide', ghide: 'ghide', elemhide: 'ehide', ehide: 'ehide', specifichide: 'shide', shide: 'shide' };

/** A network rule, or null when something in it is not understood. */
export function parse(line) {
  const rule = { text: line };
  if (line.startsWith('@@')) { rule.pass = true; rule.text = line.slice(2); }
  // The options stand after the last "$" that is not part of a regular expression.
  const re = /^\/(.+)\/(?:\$([^/]+(?:=\/.*\/)?.*))?$/.exec(rule.text);
  let tail = '';
  if (re && (rule.text.endsWith('/') || re[2] !== undefined) && /[\\[\](){}^$+?|]/.test(re[1])) {
    rule.regex = re[1]; tail = re[2] || '';
  } else {
    const at = /\$(?=~?[a-z0-9-]+(?:[=,]|$))(?!.*\$~?[a-z0-9-]+(?:,|$))/.exec(rule.text)?.index ?? -1;
    if (at >= 0) { tail = rule.text.slice(at + 1); rule.text = rule.text.slice(0, at); } else if (/\$[^/]*$/.test(rule.text) && /\$[~a-z]/.test(rule.text)) return null;
  }
  if (tail) for (const o of options(tail)) {
    const no = o[0] === '~', eq = o.indexOf('=');
    const name = o.slice(no ? 1 : 0, eq < 0 ? undefined : eq), value = eq < 0 ? undefined : o.slice(eq + 1);
    if (TYPES[name] && value === undefined) (no ? (rule.not ??= new Set()) : (rule.types ??= new Set())).add(TYPES[name]);
    else if (name === 'third-party' || name === '3p') rule.third = !no;
    else if (name === 'first-party' || name === '1p') rule.third = no;
    else if ((name === 'domain' || name === 'from') && value) { rule.from = domains(value, '|'); if (!rule.from) return null; }
    else if (name === 'to' && value) { rule.to = domains(value, '|'); if (!rule.to) return null; }
    else if (name === 'denyallow' && value) { rule.but = domains(value, '|')?.on; if (!rule.but) return null; }
    else if (name === 'method' && value && !value.includes('~')) rule.methods = new Set(value.toUpperCase().split('|'));
    else if (name === 'important') rule.important = true;
    else if (name === 'match-case') rule.exact = true;
    else if (name === 'all' && !no) rule.any = true;
    else if ((name === 'document' || name === 'doc') && !no) (rule.types ??= new Set()).add(rule.pass ? 'page' : 'doc');
    else if (HIDING[name] && rule.pass && !no) (rule.types ??= new Set()).add(HIDING[name]);
    else if (name === 'redirect' && value) rule.redirect = value.split(':')[0];
    else if (name === 'redirect-rule' && value) { rule.redirect = value.split(':')[0]; rule.onlyRedirect = true; }
    else if (name === 'empty') rule.redirect = 'empty';
    else if (name === 'mp4') { rule.redirect = 'noop-1s.mp4'; (rule.types ??= new Set()).add('media'); }
    else if (name === 'csp' && (value || rule.pass)) { if (/report-(uri|to)/.test(value || '')) return null; rule.csp = value || true; }
    else if (name === 'removeparam' || name === 'queryprune') { if (value?.[0] === '~') return null; rule.param = value ? (value[0] === '/' ? /^\/(.+)\/i?$/.exec(value)?.[1] : `^${escape(value)}=`) : true; if (!rule.param) return null; }
    else if (name === 'badfilter') rule.bad = tail.split(',').filter((x) => x !== 'badfilter').join(',');
    else if (/^_*$/.test(name) && !value) { /* only there to fill a gap */ }
    else return null;
  }
  // Without a pattern it holds for every address; that is only meant with a list of sites, or for page parts.
  if (!rule.regex && !rule.text.replace(/[*|^]/g, '') && !rule.from?.on && !rule.to?.on && !rule.param) return null;
  if (!rule.regex && !rule.exact && !rule.text.includes('*')) rule.text = rule.text.toLowerCase();
  if ((rule.param || rule.csp) && !rule.types) rule.any = true; // pages are meant too
  if (rule.types && [...rule.types].every((t) => t === 'page' || t === 'ghide' || t === 'ehide' || t === 'shide')) rule.page = true;
  return rule;
}

/** Keeps the lines of `!#if` that are meant for this browser: Firefox's engine, on a phone. */
const ENV = new Set(['env_firefox', 'env_mobile', 'cap_user_stylesheet']);
const holds = (text) => text.split('||').some((any) => any.split('&&').every((one) => {
  const t = one.trim().replace(/^\(+|\)+$/g, '').trim();
  return t[0] === '!' ? !ENV.has(t.slice(1).trim()) : ENV.has(t);
}));

const PROCEDURAL = /:(-abp-|has-text|contains|matches-|xpath|upward|nth-ancestor|min-text-length|watch-attr|others|remove|style|if|if-not)/;
/** The parts of a selector a browser cannot work out by itself. */
const STEP = /:(has-text|contains|-abp-contains|matches-path|matches-attr|matches-css(?:-before|-after)?|matches-media|xpath|upward|nth-ancestor|min-text-length|others|remove-attr|remove-class|remove|style|watch-attr)\(/;

/** "div:has-text(Ad):upward(2)" in steps, or null when a part is not known. */
export function steps(selector) {
  const out = [];
  let s = selector;
  for (;;) {
    const m = STEP.exec(s);
    if (!m) { if (s) out.push(['css', s]); break; }
    // Inside :has(…) or :not(…) it would have to be worked out from within.
    const before = s.slice(0, m.index);
    if ((before.match(/\(/g) || []).length !== (before.match(/\)/g) || []).length) return null;
    if (before) out.push(['css', before]);
    let depth = 1, i = m.index + m[0].length;
    for (; i < s.length && depth; i++) { if (s[i] === '\\') i++; else if (s[i] === '(') depth++; else if (s[i] === ')') depth--; }
    if (depth) return null;
    out.push([m[1], s.slice(m.index + m[0].length, i - 1)]);
    s = s.slice(i);
  }
  return out.some(([k, v]) => k === 'css' && PROCEDURAL.test(v)) ? null : out;
}

const KINDS = { block: 0, pass: 1, force: 2, pages: 3, stubs: 4, params: 5, noParams: 6, csp: 7, noCsp: 8 };
/** The kinds of things to hide, and of page scripts. No more than 16 in all: `ROOM`. */
const HIDE = 9, SHOW = 10, NAME = 11, NEVER = 12, GENERAL = 13, SCRIPT = 14, NO_SCRIPT = 15;

export class Filters {
  /** `kept`: what `pack` gave. */
  constructor(kept) {
    this.store = new Store(kept);
    for (const k in KINDS) this[k] = new Rules(this.store, KINDS[k]);
    this.bad = new Set(); this.skipped = kept?.skipped || 0;
  }

  /** All of it, to be kept on the disk or handed to another thread. */
  pack() { const s = this.store; s.seal(); return { keys: s.keys, refs: s.refs, at: s.at, text: s.text, counts: s.counts, skipped: this.skipped }; }

  get size() { const n = this.store.counts; return this.block.size + this.force.size + (n[NAME] || 0) + (n[HIDE] || 0); }

  /** Takes a whole list. `trusted`: it may use uBlock's trusted page scripts. */
  add(text, trusted = false) {
    const open = [];
    for (const raw of text.split('\n')) {
      const line = raw.trim();
      if (!line || line[0] === '[') continue;
      if (line[0] === '!') {
        if (line.startsWith('!#if ')) open.push(holds(line.slice(5)));
        else if (line.startsWith('!#else')) { if (open.length) open[open.length - 1] = !open[open.length - 1]; } else if (line.startsWith('!#endif')) open.pop();
        continue;
      }
      if (open.length && open.includes(false)) continue;
      // Most of a list: "||host^", with or without "$third-party". Read without taking it apart.
      const whole = HOST_RULE.exec(line);
      if (whole) { this.block.addHost(whole[1], whole[2] ? 1 : 0); continue; }
      const mark = line.indexOf('#');
      if (mark >= 0) {
        const hide = /^([^#/]*)#(@?)(\??)(@?)#(.+)$/.exec(line);
        if (hide) { this.addHiding(hide[1], !!(hide[2] || hide[4]), hide[5], trusted); continue; }
        if (/#[@?$%]+#|#@?\$/.test(line)) { this.skipped++; continue; }
      }
      if (/\$\$|\s/.test(line)) { this.skipped++; continue; }
      const r = parse(line);
      if (!r) { this.skipped++; continue; }
      if (r.bad !== undefined) { this.bad.add(r.text + (r.bad ? `$${r.bad}` : '')); continue; }
      if (r.onlyRedirect && r.pass) continue;
      (r.page ? this.pages : r.param ? (r.pass ? this.noParams : this.params) : r.csp ? (r.pass ? this.noCsp : this.csp) : r.onlyRedirect ? this.stubs : r.pass ? this.pass : r.important ? this.force : this.block).add(r, line);
    }
    // "$badfilter" takes back a rule of whatever list.
    for (const b of this.bad) {
      const t = parse(b), host = t && !t.pass && hostOnly(t);
      if (host) this.store.drop(KINDS.block, `|${host}`);
    }
  }

  addHiding(where, show, selector, trusted) {
    let n = 0;
    const keep = (kind, name, what) => { this.store.count(kind); this.store.put(kind, name, n ||= this.store.keep(what)); };
    const d = where ? domains(where, ',') : { on: [''], off: null };
    if (!d) { this.skipped++; return; }
    if (selector.startsWith('+js(') && selector.endsWith(')')) {
      const what = (trusted ? '1' : '0') + selector.slice(4, -1).trim();
      for (const h of d.on || (d.off ? [''] : [])) keep(show ? NO_SCRIPT : SCRIPT, h, what);
      for (const h of d.off || []) keep(NO_SCRIPT, h, what);
      return;
    }
    if (/^\^|:matches-media\(|:watch-attr\(/.test(selector)) { this.skipped++; return; }
    // Cleaned of what no browser knows, "x:remove()" and the like are worked out in the page.
    if (PROCEDURAL.test(selector) && (!d.on || !where || !steps(selector))) { this.skipped++; return; }
    if (!where) {
      const m = show ? null : /^[.#][\w-]+/.exec(selector);
      if (m) keep(NAME, m[0], selector); else keep(show ? NEVER : GENERAL, '', selector);
      this.never = this.general = null;
      return;
    }
    for (const h of d.on || []) keep(show ? SHOW : HIDE, h, selector);
    for (const h of d.off || []) keep(show ? HIDE : SHOW, h, selector);
    // "~a.com##x": everywhere but there. Rare; only the exception is kept.
  }

  request(url, type, page, method = 'GET') {
    const kind = KIND[type] || 'other', host = hostOf(url), from = hostOf(page || '');
    if (!host || !/^(https?|wss?):/i.test(url)) return null;
    return { url, low: url.toLowerCase(), kind, host, from, method, third: siteOf(host) !== siteOf(from), words: new Set(words(url)), fromNames: names(from), hostNames: names(host) };
  }

  /** What is to happen: null, `{ block }`, or `{ block, instead }` with the name of a harmless stand-in. */
  decide(req) {
    if (!req) return null;
    const force = this.force.find(req);
    const hit = force || this.block.find(req);
    if (!hit || (!force && this.pass.find(req))) return null;
    return { block: hit, instead: hit.redirect || this.stubs.find(req)?.redirect };
  }

  /** The rule that blocks this request, or null. `page`: the address of the page it belongs to. */
  blocks(url, type, page) { return this.decide(this.request(url, type, page))?.block || null; }

  /** The address without the parts that rules take out, or null when it stays as it is. */
  pruned(req) {
    if (!req || !req.url.includes('?') || !this.params.size) return null;
    const rules = this.params.find(req, []);
    if (!rules.length) return null;
    const not = this.noParams.find(req, []);
    if (not.some((r) => r.param === true)) return null;
    const [, start, query, end] = /^([^?]*)\?([^#]*)(.*)$/s.exec(req.url);
    const kept = query.split('&').filter((p) => !rules.some((r) => r.param === true || (!not.some((n) => n.param === r.param) && new RegExp(r.param, 'i').test(p))));
    if (kept.length === query.split('&').length) return null;
    return start + (kept.length ? `?${kept.join('&')}` : '') + end;
  }

  /** Extra rules for what a page may load, as the lists ask for. */
  policies(req) {
    if (!req || !this.csp.size) return [];
    const not = this.noCsp.find(req, []);
    if (not.some((r) => r.csp === true)) return [];
    return [...new Set(this.csp.find(req, []).map((r) => r.csp))].filter((c) => !not.some((n) => n.csp === c));
  }

  /** How far the lists leave a page alone: page (altogether), ghide, shide, ehide (the hiding of things). */
  freedom(url) {
    const host = hostOf(url), out = new Set();
    const req = { url, low: url.toLowerCase(), host, from: host, third: false, method: 'GET', words: new Set(words(url)), fromNames: names(host), hostNames: names(host) };
    for (const kind of ['page', 'ghide', 'shide', 'ehide']) if (this.pages.find({ ...req, kind })) out.add(kind);
    return out;
  }
  freePage(url) { return this.freedom(url).has('page'); }

  shown(host) { return new Set(names(host).flatMap((h) => this.store.all(SHOW, h))); }
  hiddenNever() { return (this.never ??= new Set(this.store.all(NEVER, ''))); }

  /** What to hide on `host` from the start. */
  hides(host, free = new Set()) {
    if (free.has('ehide')) return [];
    const show = this.shown(host), out = new Set();
    if (!free.has('shide')) for (const h of names(host)) for (const s of this.store.all(HIDE, h)) if (!show.has(s)) out.add(s);
    if (!free.has('ghide')) for (const s of (this.general ??= this.store.all(GENERAL, '').filter((s) => !this.hiddenNever().has(s)))) if (!show.has(s)) out.add(s);
    return [...out];
  }

  /** What to hide because of the names (".ad-box", "#banner") seen in the page. */
  hidesNames(host, seen, free = new Set()) {
    if (free.has('ehide') || free.has('ghide')) return [];
    const show = this.shown(host), never = this.hiddenNever(), out = [];
    for (const n of seen) for (const s of this.store.all(NAME, n)) if (!show.has(s) && !never.has(s)) out.push(s);
    return out;
  }

  /** The page scripts for `host`, as written in the lists. */
  calls(host) {
    const all = [...names(host), ''], out = new Map();
    const not = new Set(all.flatMap((h) => this.store.all(NO_SCRIPT, h)).map((s) => s.slice(1)));
    if (not.has('')) return [];
    for (const s of all.flatMap((h) => this.store.all(SCRIPT, h))) { const call = s.slice(1); if (call && !not.has(call)) out.set(call, out.get(call) || s[0] === '1'); }
    return [...out];
  }
}

/** Sorts what `hides` gave: plain hiding, hiding in another way ("x:style(…)"), and steps for the page to work out. */
export function sorted(list) {
  const css = [], work = [];
  for (const s of list) {
    if (!PROCEDURAL.test(s)) { css.push(`${s}{display:none!important}`); continue; }
    const st = steps(s);
    if (st?.length === 2 && st[0][0] === 'css' && st[1][0] === 'style') { if (!/[{}]|url\(|\\/.test(st[1][1])) css.push(`${st[0][1]}{${st[1][1]}}`); } else if (st) work.push(st);
  }
  return { css, work };
}
