// Addresses without the parts that only follow you, and links that go through a tracker first. The desktop's
// rules (app/shields/src/links.rs, detours.rs, disguised.rs); only exactly known names are removed.
import { siteOf } from './match.js';

const TRACKERS = new Set(`fbclid gclid gclsrc gbraid wbraid dclid msclkid yclid ysclid twclid ttclid igshid igsh li_fat_id mc_cid mc_eid mkt_tok _hsenc _hsmi __hssc __hstc __hsfp
hsctatracking oly_anon_id oly_enc_id vero_id _openstat ml_subscriber ml_subscriber_hash rb_clickid wickedid srsltid epik irclickid`.split(/\s+/));
const isTracker = (name) => { const n = name.toLowerCase(); return n.startsWith('utm_') || TRACKERS.has(n); };

/** Scheme, host (no port, no name) and path with query. */
function parts(url) {
  const m = /^(https?):\/\/([^/?#]*)([^#]*)/i.exec(url);
  if (!m) return null;
  return { scheme: m[1].toLowerCase(), host: m[2].split('@').pop().split(':')[0].toLowerCase(), path: m[3] || '/' };
}

/** The address without tracking parts, or null when there is nothing to remove. */
export function clean(url, more = () => false) {
  const m = /^(https?:\/\/[^?#]*)\?([^#]*)(#.*)?$/is.exec(url);
  if (!m) return null;
  const all = m[2].split('&');
  const kept = all.filter((p) => { const n = p.split('=')[0]; return !isTracker(n) && !more(n); });
  return kept.length === all.length ? null : m[1] + (kept.length ? `?${kept.join('&')}` : '') + (m[3] || '');
}

/** `*` stands for anything, everything else for itself. */
function glob(pattern, text) {
  const p = pattern.split('*');
  if (p.length === 1) return pattern === text;
  if (!text.startsWith(p[0])) return false;
  let at = p[0].length;
  for (const mid of p.slice(1, -1)) { const i = text.indexOf(mid, at); if (i < 0) return false; at = i + mid.length; }
  const last = p[p.length - 1];
  return text.length - at >= last.length && text.endsWith(last);
}

function matches(pattern, { scheme, host, path }) {
  const m = /^([^:]*):\/\/([^/]*)(\/.*)?$/s.exec(pattern);
  if (!m) return false;
  const base = m[2].startsWith('*.') ? m[2].slice(2) : null;
  return (m[1] === '*' || m[1] === scheme) && (base !== null ? host === base || host.endsWith(`.${base}`) : m[2] === '*' || m[2] === host) && glob(m[3] || '/', path);
}

export class Links {
  constructor(detours = '[]', followers = '[]') {
    const read = (t) => { try { const v = JSON.parse(t); return Array.isArray(v) ? v : []; } catch { return []; } };
    this.detours = read(detours).filter((d) => d.action === 'redirect' || d.action === 'base64,redirect');
    this.followers = read(followers);
  }

  /** Where a link that goes through a tracker really leads. */
  direct(url) {
    const at = parts(url), query = at?.path.split('?').slice(1).join('?');
    if (!query) return null;
    const hit = (list) => (list || []).some((p) => matches(p, at));
    for (const d of this.detours) {
      if (!hit(d.include) || hit(d.exclude)) continue;
      const value = query.split('&').map((p) => /^([^=]*)=(.*)$/s.exec(p)).find((m) => m?.[1] === d.param)?.[2];
      if (value === undefined) continue;
      let to;
      try { to = decodeURIComponent(value); if (d.action.startsWith('base64')) to = atob(to.replace(/-/g, '+').replace(/_/g, '/').replace(/=+$/, '')); } catch { continue; }
      if (d.prepend_scheme && !to.includes('://')) to = `${d.prepend_scheme}://${to}`;
      // Only to another website, and only to one that could be typed as it is.
      const there = parts(to);
      if (there && !/[\s\p{Cc}]/u.test(to) && there.host.includes('.') && siteOf(there.host) !== siteOf(at.host)) return to;
    }
    return null;
  }

  follows(url, name) {
    const at = parts(url), hit = (list) => (list || []).some((p) => matches(p, at));
    return !!at && this.followers.some((f) => f.params?.includes(name) && hit(f.include) && !hit(f.exclude));
  }

  /** The better address for a page load, or null. A site's own links keep everything. */
  better(url, from) {
    const direct = this.direct(url), at = direct || url;
    const a = parts(at)?.host, b = parts(from || '')?.host;
    return (a && a === b ? null : clean(at, (n) => this.follows(at, n))) || direct;
  }
}

/** 53 bits of a name: enough to tell 300,000 of them apart. */
function hash(s) {
  let a = 0xdeadbeef, b = 0x41c6ce57;
  for (let i = 0; i < s.length; i++) { const c = s.charCodeAt(i); a = Math.imul(a ^ c, 2654435761); b = Math.imul(b ^ c, 1597334677); }
  a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909);
  b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909);
  return 4294967296 * (2097151 & b) + (a >>> 0);
}

/** Names of a site that are really a tracker's own server (AdGuard's list), kept as sorted numbers. */
export class Disguised {
  constructor(sorted = new Float64Array(0)) { this.all = sorted; }
  static read(texts) {
    const out = [];
    for (const t of texts) for (const m of t.matchAll(/^\|\|([a-z0-9_.-]+\.[a-z0-9_-]+)\^\s*$/gm)) out.push(hash(m[1]));
    return new Disguised(Float64Array.from(new Set(out)).sort());
  }
  has(host) {
    for (let h = host; h.includes('.'); h = h.slice(h.indexOf('.') + 1)) {
      const x = hash(h);
      let lo = 0, hi = this.all.length - 1;
      while (lo <= hi) { const mid = (lo + hi) >> 1, v = this.all[mid]; if (v === x) return true; if (v < x) lo = mid + 1; else hi = mid - 1; }
    }
    return false;
  }
}
