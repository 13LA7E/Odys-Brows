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

const HOST_RULE = /^\|\|([a-z0-9][a-z0-9.-]*)\^(\$third-party|\$3p)?$/;
const ANY = { text: '||host^', whole: true }, THIRD = { text: '||host^$third-party', whole: true, third: true };

class Rules {
  constructor() { this.hosts = new Map(); this.byWord = new Map(); this.byFrom = new Map(); this.rest = []; this.size = 0; }

  add(rule) {
    this.size++;
    const whole = !rule.regex && /^\|\|([a-z0-9][a-z0-9.-]*)\^$/.exec(rule.text);
    if (whole) { rule.whole = true; this.size--; this.addHost(whole[1], rule); return; }
    const w = rule.regex ? '' : word(rule.text);
    const put = (map, key) => { const l = map.get(key); if (l) l.push(rule); else map.set(key, [rule]); };
    // Without a word of its own, it is looked for under the sites it is meant for.
    if (w) put(this.byWord, w); else if (rule.from?.on) for (const h of rule.from.on) put(this.byFrom, h); else this.rest.push(rule);
  }

  addHost(host, rule) {
    this.size++;
    const l = this.hosts.get(host);
    if (!l) this.hosts.set(host, rule); else if (Array.isArray(l)) { if (!l.includes(rule)) l.push(rule); } else if (l !== rule) this.hosts.set(host, [l, rule]);
  }

  /** The first rule that fits, or with `all` a list of every one. */
  find(req, all = null) {
    const see = (r) => { if (!fits(r, req)) return false; if (!all) return true; all.push(r); return false; };
    for (const h of above(req.host)) {
      const l = this.hosts.get(h);
      if (!l) continue;
      if (!Array.isArray(l)) { if (see(l)) return l; continue; }
      for (const r of l) if (see(r)) return r;
    }
    for (const w of req.words) {
      const l = this.byWord.get(w);
      if (l) for (const r of l) if (see(r)) return r;
    }
    if (this.byFrom.size) for (const h of req.fromNames) {
      const l = this.byFrom.get(h);
      if (l) for (const r of l) if (see(r)) return r;
    }
    for (const r of this.rest) if (see(r)) return r;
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

export class Filters {
  constructor() {
    for (const k of ['block', 'pass', 'force', 'pages', 'stubs', 'params', 'noParams', 'csp', 'noCsp']) this[k] = new Rules();
    this.hideOn = new Map(); this.showOn = new Map(); this.byName = new Map(); this.never = new Set(); this.general = new Set();
    this.scripts = new Map(); this.noScripts = new Map(); this.bad = new Set(); this.skipped = 0;
  }

  get size() { return this.block.size + this.force.size + this.byName.size + this.hideOn.size; }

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
      if (whole) { this.block.addHost(whole[1], whole[2] ? THIRD : ANY); continue; }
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
      if (r.page) this.pages.add(r);
      else if (r.param) (r.pass ? this.noParams : this.params).add(r);
      else if (r.csp) (r.pass ? this.noCsp : this.csp).add(r);
      else if (r.onlyRedirect) { if (!r.pass) this.stubs.add(r); } else if (r.pass) this.pass.add(r); else if (r.important) this.force.add(r); else this.block.add(r);
    }
    // "$badfilter" takes back a rule of whatever list.
    for (const b of this.bad) {
      const t = parse(b), host = t && /^\|\|([a-z0-9][a-z0-9.-]*)\^$/.exec(t.text);
      if (host && !t.pass) this.block.hosts.delete(host[1]);
    }
  }

  addHiding(where, show, selector, trusted) {
    const keep = (map, host, what) => { const l = map.get(host); if (l) l.push(what); else map.set(host, [what]); };
    const d = where ? domains(where, ',') : { on: [''], off: null };
    if (!d) { this.skipped++; return; }
    if (selector.startsWith('+js(') && selector.endsWith(')')) {
      const what = { call: selector.slice(4, -1).trim(), trusted };
      for (const h of d.on || (d.off ? [''] : [])) keep(show ? this.noScripts : this.scripts, h, what);
      for (const h of d.off || []) keep(this.noScripts, h, what);
      return;
    }
    if (/^\^|:matches-media\(|:watch-attr\(/.test(selector)) { this.skipped++; return; }
    // Cleaned of what no browser knows, "x:remove()" and the like are worked out in the page.
    if (PROCEDURAL.test(selector) && (!d.on || !where || !steps(selector))) { this.skipped++; return; }
    if (!where) {
      if (show) { this.never.add(selector); return; }
      const m = /^[.#][\w-]+/.exec(selector);
      if (m) keep(this.byName, m[0], selector); else this.general.add(selector);
      return;
    }
    for (const h of d.on || []) keep(show ? this.showOn : this.hideOn, h, selector);
    for (const h of d.off || []) keep(show ? this.hideOn : this.showOn, h, selector);
    // "~a.com##x": everywhere but there. Rare; only the exception is kept.
  }

  request(url, type, page, method = 'GET') {
    const kind = KIND[type] || 'other', host = hostOf(url), from = hostOf(page || '');
    if (!host || !/^(https?|wss?):/i.test(url)) return null;
    return { url, kind, host, from, method, third: siteOf(host) !== siteOf(from), words: new Set(words(url)), fromNames: names(from), hostNames: names(host) };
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
    const req = { url, host, from: host, third: false, method: 'GET', words: new Set(words(url)), fromNames: names(host), hostNames: names(host) };
    for (const kind of ['page', 'ghide', 'shide', 'ehide']) if (this.pages.find({ ...req, kind })) out.add(kind);
    return out;
  }
  freePage(url) { return this.freedom(url).has('page'); }

  shown(host) { const show = new Set(); for (const h of names(host)) for (const s of this.showOn.get(h) || []) show.add(s); return show; }

  /** What to hide on `host` from the start. */
  hides(host, free = new Set()) {
    if (free.has('ehide')) return [];
    const show = this.shown(host), out = new Set();
    if (!free.has('shide')) for (const h of names(host)) for (const s of this.hideOn.get(h) || []) if (!show.has(s)) out.add(s);
    if (!free.has('ghide')) for (const s of this.general) if (!show.has(s) && !this.never.has(s)) out.add(s);
    return [...out];
  }

  /** What to hide because of the names (".ad-box", "#banner") seen in the page. */
  hidesNames(host, seen, free = new Set()) {
    if (free.has('ehide') || free.has('ghide')) return [];
    const show = this.shown(host), out = [];
    for (const n of seen) for (const s of this.byName.get(n) || []) if (!show.has(s) && !this.never.has(s)) out.push(s);
    return out;
  }

  /** The page scripts for `host`, as written in the lists. */
  calls(host) {
    const all = [...names(host), ''], not = new Set(), out = new Map();
    for (const h of all) for (const s of this.noScripts.get(h) || []) not.add(s.call);
    if (not.has('')) return [];
    for (const h of all) for (const s of this.scripts.get(h) || []) if (s.call && !not.has(s.call)) out.set(s.call, out.get(s.call) || s.trusted);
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
