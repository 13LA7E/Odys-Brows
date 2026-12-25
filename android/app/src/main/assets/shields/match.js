// Reads filter lists in Adblock syntax and decides about requests. A rule it does not fully understand
// is left out: better an ad too many than a broken page. Checked by android/test/test_match.js.

const TYPES = {
  script: 'script', image: 'image', stylesheet: 'stylesheet', object: 'object', xmlhttprequest: 'xhr', xhr: 'xhr',
  subdocument: 'frame', frame: 'frame', ping: 'ping', beacon: 'ping', media: 'media', font: 'font', websocket: 'websocket', other: 'other',
};
/** What the engine calls a request, in the words of the lists. */
const KIND = {
  script: 'script', image: 'image', imageset: 'image', stylesheet: 'stylesheet', object: 'object', xmlhttprequest: 'xhr',
  sub_frame: 'frame', ping: 'ping', beacon: 'ping', csp_report: 'ping', media: 'media', font: 'font', websocket: 'websocket',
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

function domains(text, split) {
  const on = [], off = [];
  for (const d of text.toLowerCase().split(split)) {
    if (!d) return null;
    if (d.includes('*') || d.includes('/')) return null;
    (d[0] === '~' ? off : on).push(d[0] === '~' ? d.slice(1) : d);
  }
  return { on: on.length ? new Set(on) : null, off: off.length ? new Set(off) : null };
}

function allowed(list, host) {
  if (!list) return true;
  // The longest name that is listed decides: "domain=a.com|~shop.a.com".
  for (const h of above(host)) {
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

/** The word a rule is kept under: a whole word that every address it fits must have. */
function word(text) {
  let best = '';
  const t = text.toLowerCase();
  for (const m of t.matchAll(/[a-z0-9%]{2,}/g)) {
    const before = t[m.index - 1], after = t[m.index + m[0].length];
    // Next to a star, or at an open end, it can be a part of a longer word.
    if (before === '*' || after === '*' || (before === undefined) || (after === undefined)) continue;
    if (COMMON.has(m[0])) continue;
    if (m[0].length > best.length) best = m[0];
  }
  return best;
}

const words = (url) => url.toLowerCase().match(/[a-z0-9%]{2,}/g) || [];

const HOST_RULE = /^\|\|([a-z0-9][a-z0-9.-]*)\^(\$third-party)?$/;
const ANY = { text: '||host^', whole: true }, THIRD = { text: '||host^$third-party', whole: true, third: true };

class Rules {
  constructor() { this.hosts = new Map(); this.byWord = new Map(); this.rest = []; this.size = 0; }

  add(rule) {
    this.size++;
    const whole = /^\|\|([a-z0-9][a-z0-9.-]*)\^$/.exec(rule.text);
    const keep = (map, key) => { const l = map.get(key); if (l) l.push(rule); else map.set(key, [rule]); };
    if (whole) { rule.whole = true; this.size--; this.addHost(whole[1], rule); return; }
    const w = word(rule.text);
    if (w) keep(this.byWord, w); else this.rest.push(rule);
  }

  addHost(host, rule) {
    this.size++;
    const l = this.hosts.get(host);
    if (!l) this.hosts.set(host, rule); else if (Array.isArray(l)) l.push(rule); else this.hosts.set(host, [l, rule]);
  }

  find(req) {
    for (const h of above(req.host)) {
      const l = this.hosts.get(h);
      if (!l) continue;
      if (!Array.isArray(l)) { if (fits(l, req)) return l; continue; }
      for (const r of l) if (fits(r, req)) return r;
    }
    for (const w of req.words) {
      const l = this.byWord.get(w);
      if (l) for (const r of l) if (fits(r, req)) return r;
    }
    for (const r of this.rest) if (fits(r, req)) return r;
    return null;
  }
}

function fits(r, req) {
  if (r.types ? !r.types.has(req.kind) : false) return false;
  if (r.not?.has(req.kind)) return false;
  if (r.third !== undefined && r.third !== req.third) return false;
  if (!allowed(r.from, req.from)) return false;
  if (r.whole) return true;
  r.re ??= new RegExp(pattern(r.text), r.exact ? '' : 'i');
  return r.re.test(req.url);
}

/** A network rule, or null when something in it is not understood. */
export function parse(line) {
  const rule = { text: line };
  if (line.startsWith('@@')) { rule.pass = true; rule.text = line.slice(2); }
  if (/^\/.*\/(\$|$)/.test(rule.text)) return null; // a regular expression: slow, and rare
  const at = rule.text.lastIndexOf('$');
  if (at >= 0) {
    const options = rule.text.slice(at + 1).split(',');
    rule.text = rule.text.slice(0, at);
    for (const o of options) {
      const no = o[0] === '~', [name, value] = (no ? o.slice(1) : o).split(/=(.*)/s);
      if (TYPES[name] && value === undefined) (no ? (rule.not ??= new Set()) : (rule.types ??= new Set())).add(TYPES[name]);
      else if (name === 'third-party' || name === '3p') rule.third = !no;
      else if (name === 'first-party' || name === '1p') rule.third = no;
      else if ((name === 'domain' || name === 'from') && value) { rule.from = domains(value, '|'); if (!rule.from) return null; }
      else if (name === 'important') rule.important = true;
      else if (name === 'match-case') rule.exact = true;
      else if (name === 'all' && !no) { /* every kind of request */ }
      else if (name === 'document' && rule.pass) (rule.types ??= new Set()).add('page');
      else return null;
    }
  }
  // Without a pattern it holds for every address; that is only meant with a list of sites.
  if (!rule.text.replace(/[*|^]/g, '') && !rule.from?.on) return null;
  if (!rule.exact && !rule.text.includes('*')) rule.text = rule.text.toLowerCase();
  if (rule.types?.has('page') && rule.types.size === 1) rule.page = true;
  return rule;
}

export class Filters {
  constructor() {
    this.block = new Rules(); this.pass = new Rules(); this.force = new Rules(); this.pages = new Rules();
    this.hideOn = new Map(); this.showOn = new Map(); this.byName = new Map(); this.never = new Set(); this.skipped = 0;
  }

  /** Takes a whole list. */
  add(text) {
    for (const raw of text.split('\n')) {
      const line = raw.trim();
      if (!line || line[0] === '!' || line[0] === '[') continue;
      // Most of a list: "||host^", with or without "$third-party". Read without taking it apart.
      const whole = HOST_RULE.exec(line);
      if (whole) { this.block.addHost(whole[1], whole[2] ? THIRD : ANY); continue; }
      const hide = /^([^#/]*)(#@?#)(.+)$/.exec(line);
      if (hide) { this.addHiding(hide[1], hide[2] === '#@#', hide[3]); continue; }
      if (/#[@?$%]+#|#@?\$|\$\$/.test(line) || /\s/.test(line)) { this.skipped++; continue; }
      const r = parse(line);
      if (!r) { this.skipped++; continue; }
      if (r.page) this.pages.add(r); else if (r.pass) this.pass.add(r); else if (r.important) this.force.add(r); else this.block.add(r);
    }
  }

  addHiding(where, show, selector) {
    // Signs of rules a browser cannot read by itself.
    if (/:(-abp|has-text|matches-|xpath|upward|remove|style|nth-ancestor|min-text|watch-attr|others|contains)|^\+js\(|^\^/.test(selector)) { this.skipped++; return; }
    if (!where) {
      if (show) { this.never.add(selector); return; }
      const m = /^[.#][\w-]+/.exec(selector);
      if (!m) { this.skipped++; return; }
      const l = this.byName.get(m[0]);
      if (l) l.push(selector); else this.byName.set(m[0], [selector]);
      return;
    }
    const d = domains(where, ',');
    if (!d) { this.skipped++; return; }
    const keep = (map, host) => { const l = map.get(host); if (l) l.push(selector); else map.set(host, [selector]); };
    for (const h of d.on || []) keep(show ? this.showOn : this.hideOn, h);
    for (const h of d.off || []) keep(show ? this.hideOn : this.showOn, h);
    // "~a.com##x": everywhere but there. Rare; only the exception is kept.
  }

  /** The rule that blocks this request, or null. `page`: the address of the page it belongs to. */
  blocks(url, type, page) {
    const kind = KIND[type] || 'other', host = hostOf(url), from = hostOf(page || '');
    if (!host || !/^(https?|wss?):/i.test(url)) return null;
    const req = { url, kind, host, from, third: siteOf(host) !== siteOf(from), words: new Set(words(url)) };
    const force = this.force.find(req);
    if (force) return force;
    const hit = this.block.find(req);
    return hit && !this.pass.find(req) ? hit : null;
  }

  /** A page the lists leave alone altogether. */
  freePage(url) {
    const host = hostOf(url);
    return !!this.pages.find({ url, kind: 'page', host, from: host, third: false, words: new Set(words(url)) });
  }

  /** What to hide on `host` from the start. */
  hides(host) {
    const show = new Set(), out = new Set();
    for (const h of above(host)) for (const s of this.showOn.get(h) || []) show.add(s);
    for (const h of above(host)) for (const s of this.hideOn.get(h) || []) if (!show.has(s)) out.add(s);
    return [...out];
  }

  /** What to hide because of the names (".ad-box", "#banner") seen in the page. */
  hidesNames(host, names) {
    const show = new Set(this.never);
    for (const h of above(host)) for (const s of this.showOn.get(h) || []) show.add(s);
    const out = [];
    for (const n of names) for (const s of this.byName.get(n) || []) if (!show.has(s)) out.push(s);
    return out;
  }
}
