// uBlock's page scripts ("scriptlets"), cut out of its own source files, and Brave's. The same way as the
// desktop's app/shields/src/ubo.rs: a top-level function ends with "}" in the first column, a registration
// with "});". Nothing is run here; the text is only handed to pages, as uBlock does.
const UBO = '107ff911f2c091fb38ef9b3d3c7e84e2d0eb18fa'; // release 1.77.4
const BRAVE = 'b5bca2ff2c8f1ab34ca2c173a8f2ba44a5058b68';
const FILES = ['abort-current-script', 'attribute', 'base', 'cookie', 'create-html', 'href-sanitizer', 'json-edit', 'json-prune', 'localstorage', 'noeval', 'object-prune', 'parse-replace',
  'prevent-addeventlistener', 'prevent-bab', 'prevent-clipboard-write', 'prevent-dialog', 'prevent-fetch', 'prevent-innerHTML', 'prevent-navigation', 'prevent-settimeout', 'prevent-xhr',
  'proxy-apply', 'replace-argument', 'run-at', 'safe-self', 'scriptlets', 'set-constant', 'shared', 'spoof-css', 'stack-trace', 'utils', 'vod'].map((f) => `resources/${f}.js`).concat('arglist-parser.js', 'jsonpath.js', 'urlskip.js');
/** Harmless stand-ins for scripts that pages wait for. */
const STANDINS = ['google-analytics_analytics.js', 'google-analytics_ga.js', 'googletagmanager_gtm.js', 'googletagservices_gpt.js', 'googlesyndication_adsbygoogle.js', 'google-ima.js',
  'doubleclick_instream_ad_status.js', 'amazon_ads.js', 'amazon_apstag.js', 'ampproject_v0.js', 'chartbeat.js', 'fingerprint2.js', 'fingerprint3.js', 'scorecardresearch_beacon.js', 'outbrain-widget.js', 'prebid-ads.js', 'hd-main.js', 'sensors-analytics.js',
  'noeval.js', 'noeval-silent.js', 'nobab2.js', 'nofab.js', 'popads.js', 'popads-dummy.js', 'nitropay_ads.js', 'adthrive_abd.js', 'google-analytics_cx_api.js'];

export const COMMITS = `${UBO} ${BRAVE} 1`;
export const SOURCES = [
  ...FILES.map((f) => ({ name: `ubo/${f}`, url: `https://raw.githubusercontent.com/gorhill/uBlock/${UBO}/src/js/${f}` })),
  ...STANDINS.map((f) => ({ name: `in/${f}`, url: `https://raw.githubusercontent.com/gorhill/uBlock/${UBO}/src/web_accessible_resources/${f}` })),
  { name: 'brave', url: `https://raw.githubusercontent.com/brave/adblock-resources/${BRAVE}/dist/resources.json` },
];

const quoted = (s) => /^\s*(['"])(.*)\1\s*,?\s*$/s.exec(s)?.[2];
function valueOf(body, key) {
  const m = new RegExp(`(?:^|[\\s{,])${key}:\\s*(\\[[^\\]]*\\]|[^\\n,]*)`).exec(body);
  return m?.[1].trim();
}
const listOf = (body, key) => (valueOf(body, key) || '').replace(/^\[|\]$/g, '').split(/[,\n]/).map((s) => s.trim()).filter((s) => s && !s.startsWith('//'));

export class Scriptlets {
  constructor() { this.functions = new Map(); this.named = new Map(); this.byFunction = new Map(); this.standins = new Map(); }

  /** `files`: name -> text, as fetched from SOURCES. */
  read(files) {
    for (const [name, text] of files) {
      if (name.startsWith('ubo/')) this.cut(text);
      else if (name.startsWith('in/')) this.standins.set(name.slice(3), text);
      else if (name === 'brave') this.readBrave(text);
    }
    return this;
  }

  cut(text) {
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const f = /^(?:export )?((?:async )?function\*?|class) ([\w$]+)/.exec(line);
      const from = i;
      const until = (end) => { if (!line.trimEnd().endsWith(end)) while (++i < lines.length && lines[i].trimEnd() !== end); return lines.slice(from, i + 1).join('\n'); };
      if (f) { this.functions.set(f[2], until('}').replace(/^export /, '')); continue; }
      const direct = /^registerScriptlet\(([\w$]+)/.exec(line);
      if (!direct && !line.startsWith('builtinScriptlets.push(')) continue;
      const body = until('});');
      const name = quoted(valueOf(body, 'name') || ''), fn = direct?.[1] || valueOf(body, 'fn');
      if (!name || !fn) continue;
      const one = { fn, needs: listOf(body, 'dependencies'), trust: valueOf(body, 'requiresTrust') === 'true' };
      this.byFunction.set(fn, one);
      for (const n of [name, ...listOf(body, 'aliases').map(quoted)]) if (n) this.named.set(n, one);
    }
  }

  readBrave(text) {
    let all;
    try { all = JSON.parse(text); } catch { return; }
    for (const r of all) {
      const mime = r.kind?.mime || '';
      if (!/javascript/.test(mime)) continue;
      let code;
      try { code = new TextDecoder().decode(Uint8Array.from(atob(r.content), (c) => c.charCodeAt(0))); } catch { continue; }
      const one = { code, needs: (r.dependencies || []).map((d) => `'${d}'`), trust: !!r.permission };
      for (const n of [r.name, ...(r.aliases || [])]) if (!this.named.has(n)) this.named.set(n, one);
    }
  }

  /** The code of what `one` needs, each part once, what it leans on first. */
  gather(one, have, out) {
    for (const d of one.needs) {
      const q = quoted(d), other = q ? this.named.get(q) : this.byFunction.get(d);
      const key = other?.fn || q || d;
      if (have.has(key)) continue;
      have.add(key);
      if (other) { this.gather(other, have, out); out.push(other.code || this.functions.get(other.fn) || ''); } else if (this.functions.has(d)) out.push(this.functions.get(d));
    }
  }

  /** One script for a page out of the lists' calls ([text, trusted]), or '' when there is nothing to do. */
  script(calls) {
    const have = new Set(), parts = [], run = [];
    for (const [text, trusted] of calls) {
      const [name, ...args] = split(text);
      const one = this.named.get(name.endsWith('.js') || name.endsWith('.fn') ? name : `${name}.js`) || this.named.get(name);
      if (!one) { const whole = this.standins.get(this.alias(name)); if (whole) run.push(`try{${whole}\n}catch(e){}`); continue; }
      if (one.trust && !trusted) continue;
      this.gather(one, have, parts);
      if (one.fn) {
        if (!have.has(one.fn)) { have.add(one.fn); parts.push(this.functions.get(one.fn) || ''); }
        run.push(`try{${one.fn}(${args.map((a) => JSON.stringify(a)).join(',')})}catch(e){}`);
      } else {
        const f = /^\s*(?:async )?function\s+([\w$]+)\s*\(/.exec(one.code);
        if (f) run.push(`try{(${one.code})(${args.map((a) => JSON.stringify(a)).join(',')})}catch(e){}`);
        else run.push(`try{(()=>{${one.code.replace(/\{\{(\d)\}\}/g, (_, n) => (args[n - 1] ?? '').replace(/[\\'"`\n]/g, '\\$&'))}\n})()}catch(e){}`);
      }
    }
    // uBlock's scriptlets expect `scriptletGlobals`, and nothing may leak into the page.
    return run.length ? `(function(){const scriptletGlobals={};\n${parts.join('\n')}\n${run.join('\n')}\n})();` : '';
  }

  alias(name) { const n = name.endsWith('.js') ? name : `${name}.js`; return ALIAS[name] || ALIAS[n] || n; }

  /** Where a blocked request goes instead, as an address, or null when it is simply not made. */
  instead(name) {
    if (!name || name === 'none') return null;
    const n = ALIAS[name] || name;
    if (EMPTY[n] !== undefined) return EMPTY[n];
    const code = this.standins.get(n);
    return code ? `data:text/javascript;base64,${btoa(unescape(encodeURIComponent(code)))}` : null;
  }
}

/** "set, a.b, 'x, y'": at commas, but not inside quotes or after a backslash. */
export function split(text) {
  const out = [];
  let i = 0;
  while (i <= text.length) {
    while (text[i] === ' ') i++;
    const q = /['"`]/.test(text[i] || '') ? text[i] : '';
    const close = q ? (() => { for (let k = i + 1; k < text.length; k++) { if (text[k] === '\\') k++; else if (text[k] === q && /^\s*(,|$)/.test(text.slice(k + 1))) return k; } return -1; })() : -1;
    if (close > 0) {
      out.push(text.slice(i + 1, close).replaceAll(`\\${q}`, q));
      i = text.indexOf(',', close); if (i < 0) break;
      i++;
      continue;
    }
    let k = i, s = '';
    for (; k < text.length && text[k] !== ','; k++) { if (text[k] === '\\' && text[k + 1] === ',') { s += ','; k++; } else s += text[k]; }
    out.push(s.trim());
    if (k >= text.length) break;
    i = k + 1;
  }
  return out;
}

const NOTHING = 'data:text/plain,';
const EMPTY = {
  empty: NOTHING, 'noop.txt': NOTHING, 'noop.js': 'data:text/javascript,(()%3D%3E%7B%7D)()', 'noop.html': 'data:text/html,<!doctype html>', 'noop.css': 'data:text/css,', 'noop.json': 'data:application/json,{}',
  '1x1.gif': 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7',
  'noop-vast2.xml': 'data:text/xml,<VAST version="2.0"></VAST>', 'noop-vast3.xml': 'data:text/xml,<VAST version="3.0"></VAST>', 'noop-vast4.xml': 'data:text/xml,<VAST version="4.0"></VAST>', 'noop-vmap1.xml': 'data:text/xml,<vmap:VMAP xmlns:vmap="http://www.iab.net/videosuite/vmap" version="1.0"></vmap:VMAP>',
};
const ALIAS = {
  noopjs: 'noop.js', nooptext: 'noop.txt', noopframe: 'noop.html', noopcss: 'noop.css', noopjson: 'noop.json', '1x1-transparent.gif': '1x1.gif', '2x2.png': '1x1.gif', '2x2-transparent.png': '1x1.gif', '3x2.png': '1x1.gif', '32x32.png': '1x1.gif',
  'google-analytics.com/analytics.js': 'google-analytics_analytics.js', 'google-analytics.com/ga.js': 'google-analytics_ga.js', 'googletagmanager.com/gtm.js': 'googletagmanager_gtm.js', 'googletagservices.com/gpt.js': 'googletagservices_gpt.js',
  'googlesyndication.com/adsbygoogle.js': 'googlesyndication_adsbygoogle.js', 'googletagservices-gpt': 'googletagservices_gpt.js', 'amazon-adsystem.com/aax2/amzn_ads.js': 'amazon_ads.js', 'ampproject.org/v0.js': 'ampproject_v0.js',
  'static.chartbeat.com/chartbeat.js': 'chartbeat.js', 'scorecardresearch.com/beacon.js': 'scorecardresearch_beacon.js', 'widgets.outbrain.com/outbrain.js': 'outbrain-widget.js', 'doubleclick.net/instream/ad_status.js': 'doubleclick_instream_ad_status.js',
  'noop-vast2': 'noop-vast2.xml', 'noop-vast3': 'noop-vast3.xml', 'noop-vast4': 'noop-vast4.xml', 'noopvast-2.0': 'noop-vast2.xml', 'noopvast-3.0': 'noop-vast3.xml', 'noopvast-4.0': 'noop-vast4.xml', 'noopvmap-1.0': 'noop-vmap1.xml',
  'google-ima3': 'google-ima.js', 'popads.net.js': 'popads.js', 'fuckadblock.js-3.2.0': 'nofab.js', 'fuckadblock.js-3.2.0.js': 'nofab.js', 'bab-defuser.js': 'nobab2.js', 'nobab.js': 'nobab2.js', 'google-analytics.com/cx/api.js': 'google-analytics_cx_api.js', 'optimizely.js': 'noop.js', 'click2load.html': 'noop.html',
};
