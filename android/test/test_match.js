// node android/test/test_match.js [list.txt ...]: checks the ad blocker's matcher. With lists: how fast it is.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Filters, siteOf, hostOf, parse, steps, sorted } from '../app/src/main/assets/shields/match.js';
import { Links, Disguised, clean } from '../app/src/main/assets/shields/links.js';
import { Scriptlets, split } from '../app/src/main/assets/shields/scriptlets.js';
import { LISTS, COOKIES, LANGUAGE_COUNT, forLanguages, withoutAnswers } from '../app/src/main/assets/shields/lists.js';

const make = (text) => { const f = new Filters(); f.add(text); return f; };
const PAGE = 'https://www.news.example/today';
const hit = (rules, url, type = 'script', page = PAGE) => !!make(rules).blocks(url, type, page);

assert.equal(hostOf('https://user:pw@WWW.a.com:80/x'), 'www.a.com');
assert.equal(hostOf('https://good.com/?u=https://ads.com/'), 'good.com');
assert.equal(siteOf('a.b.co.uk'), 'b.co.uk');
assert.equal(siteOf('a.b.com'), 'b.com');
assert.equal(siteOf('10.0.0.1'), '10.0.0.1');

// Whole hosts: with what is below them, not what only looks like them.
assert(hit('||ads.com^', 'https://ads.com/a.js'));
assert(hit('||ads.com^', 'https://x.ads.com/a.js'));
assert(!hit('||ads.com^', 'https://badads.com/a.js'));
assert(!hit('||ads.com^', 'https://ads.com.example/a.js'));
assert(!hit('||ads.com^', 'https://good.com/?u=ads.com/'));
assert(hit('||ads.com/js/', 'https://x.ads.com/js/a.js'));
assert(!hit('||ads.com/js/', 'https://x.ads.com/css/a.js'));
assert(!hit('||ads.com/js/', 'https://good.com/?u=//ads.com/js/'));
// Parts, stars, ends, separators.
assert(hit('/banner/*/ad_', 'https://a.com/banner/x/ad_1.png', 'image'));
assert(hit('-ad-300x', 'https://a.com/big-ad-300x250.png', 'image'));
assert(hit('/track.js|', 'https://a.com/track.js'));
assert(!hit('/track.js|', 'https://a.com/track.js?x'));
assert(hit('/ads^', 'https://a.com/ads?x'));
assert(hit('/ads^', 'https://a.com/ads'));
assert(!hit('/ads^', 'https://a.com/adsense'));
assert(hit('/AdServer/*', 'https://a.com/adserver/x'));
assert(!hit('/AdServer/*$match-case', 'https://a.com/adserver/x'));
assert(hit('&ad_id=', 'https://a.com/x?y=1&ad_id=4'));
// Kinds and sites.
assert(!hit('||ads.com^$image', 'https://ads.com/a.js'));
assert(hit('||ads.com^$~image', 'https://ads.com/a.js'));
assert(hit('||ads.com^$third-party', 'https://ads.com/a.js'));
assert(!hit('||ads.com^$third-party', 'https://cdn.ads.com/a.js', 'script', 'https://www.ads.com/'));
assert(hit('||ads.com^$~third-party', 'https://cdn.ads.com/a.js', 'script', 'https://www.ads.com/'));
assert(hit('/x.js$domain=news.example', 'https://a.com/x.js'));
assert(!hit('/x.js$domain=~news.example', 'https://a.com/x.js'));
assert(!hit('/x.js$domain=example|~news.example', 'https://a.com/x.js'));
assert(!hit('/x.js$domain=other.com', 'https://a.com/x.js'));
// Exceptions, and what beats them.
assert(!hit('||ads.com^\n@@||ads.com/ok/', 'https://ads.com/ok/a.js'));
assert(hit('||ads.com^$important\n@@||ads.com/ok/', 'https://ads.com/ok/a.js'));
assert(make('@@||bank.com^$document').freePage('https://www.bank.com/login'));
assert(!make('@@||bank.com^$document').freePage('https://www.news.example/'));
// A rule with a word that is not known is left out, never half used.
for (const r of ['||a.com^$popup', '*', '||a.com^$domain=/x/', '||a.com^$header=x', '||a.com^$replace=/a/b/', '||a.com^$csp=default-src;report-uri x', '||a.com^$domain=a*b.com']) assert.equal(parse(r), null, r);
// Addresses inside the browser are never touched.
assert(!hit('-ad-', 'data:image/png;base64,x-ad-y', 'image'));
// Regular expressions, names with any ending, where a request goes to, how it is made.
assert(hit('/ad[0-9]+\\.js/', 'https://a.com/ad12.js'));
assert(hit('/^https:\\/\\/[a-z]{8}\\.com\\/$/$script,third-party', 'https://abcdefgh.com/'));
assert(!hit('/^https:\\/\\/[a-z]{8}\\.com\\/$/$image', 'https://abcdefgh.com/'));
assert(hit('/x.js$domain=news.*', 'https://a.com/x.js', 'script', 'https://news.co.uk/'));
assert(!hit('/x.js$domain=news.*', 'https://a.com/x.js', 'script', 'https://newsy.co.uk/'));
assert(hit('*$script,3p,domain=news.example,denyallow=ok.com', 'https://a.com/x.js'));
assert(!hit('*$script,3p,domain=news.example,denyallow=ok.com', 'https://cdn.ok.com/x.js'));
assert(hit('/x.js$to=a.com|b.com', 'https://b.com/x.js') && !hit('/x.js$to=a.com|b.com', 'https://c.com/x.js'));
assert(!hit('||ads.com^$method=post', 'https://ads.com/a.js'));
assert(!hit('||ads.com^\n||ads.com^$badfilter', 'https://ads.com/a.js'));
// A whole page is only blocked by a rule that says so.
assert(!hit('||a.com^', 'https://a.com/', 'main_frame', 'https://a.com/') && hit('||a.com^$document', 'https://a.com/', 'main_frame', 'https://a.com/'));
// Stand-ins, parts of addresses, rules for what a page may load.
const d = make('||g.com/a.js$redirect=noopjs\n||h.com/b.js\n||h.com/b.js$redirect-rule=noop.txt\n||k.com/c.js$redirect-rule=noop.txt');
const how = (u) => d.decide(d.request(u, 'script', PAGE));
assert.equal(how('https://g.com/a.js').instead, 'noopjs');
assert.equal(how('https://h.com/b.js').instead, 'noop.txt');
assert.equal(how('https://k.com/c.js'), null);
const pr = make('||a.com^$removeparam=ref\n$removeparam=/^trk_/\n@@||b.com^$removeparam');
assert.equal(pr.pruned(pr.request('https://a.com/x?ref=1&q=2&trk_a=3#z', 'main_frame', '')), 'https://a.com/x?q=2#z');
assert.equal(pr.pruned(pr.request('https://b.com/x?trk_a=3', 'main_frame', '')), null);
assert.equal(pr.pruned(pr.request('https://a.com/x?preref=1', 'main_frame', '')), null);
const cs = make("||a.com^$csp=script-src 'none'".replace(' ', '%20') + "\n||a.com^$csp=worker-src\n@@||x.a.com^$csp");
assert.equal(cs.policies(cs.request('https://a.com/', 'main_frame', 'https://a.com/')).length, 2);
assert.equal(cs.policies(cs.request('https://x.a.com/', 'main_frame', 'https://x.a.com/')).length, 0);
// Only the lines for this browser.
const e = make('!#if env_chromium\n||c.com^\n!#else\n||f.com^\n!#endif\n!#if env_firefox && !env_chromium\n||g.com^\n!#endif');
assert(!e.blocks('https://c.com/', 'script', PAGE) && e.blocks('https://f.com/', 'script', PAGE) && e.blocks('https://g.com/', 'script', PAGE));
// Hiding.
const h = make('##.ad-box\n##.side > .ad\n###top-ad\nnews.example##.promo\nnews.example#@#.ad-box\nother.com##.x\n~z.com##.y\nnews.*##.any\n##a[href^="https://ads."]\n@@||news.example/plain^$generichide');
assert.deepEqual(h.hides('www.news.example'), ['.promo', '.any', 'a[href^="https://ads."]']);
assert.deepEqual(h.hides('www.news.example', h.freedom('https://www.news.example/plain')), ['.promo', '.any']);
assert.deepEqual(h.hidesNames('www.news.example', ['.ad-box', '#top-ad']), ['#top-ad']);
assert.deepEqual(h.hidesNames('b.com', ['.ad-box', '.side', '.none']), ['.ad-box', '.side > .ad']);
assert.deepEqual(steps('div.a:has-text(/x(y)/i):upward(2)'), [['css', 'div.a'], ['has-text', '/x(y)/i'], ['upward', '2']]);
assert.equal(steps('div:has(> p:has-text(Ad))'), null);
const so = sorted(['.a', '.b:style(color: red !important)', '.c:has-text(Ad)', '.d:remove()', '.e:style(background: url(//x))']);
assert.deepEqual(so.css, ['.a{display:none!important}', '.b{color: red !important}']);
assert.equal(so.work.length, 2);
// Page scripts.
const c = make('a.com##+js(set, x, true)\na.com,b.com##+js(nowoif)\nb.com#@#+js(nowoif)\nq.com##+js()\n##+js(all)');
assert.deepEqual(c.calls('www.a.com').map((x) => x[0]), ['set, x, true', 'nowoif', 'all']);
assert.deepEqual(c.calls('b.com').map((x) => x[0]), ['all']);
assert.deepEqual(split(`set, a.b, 'x, y', q\\,r, "it's"`), ['set', 'a.b', 'x, y', 'q,r', "it's"]);
const s = new Scriptlets(); s.cut(`export function helperFn(x) {
    return x;
}
registerScriptlet(helperFn, {
    name: 'helper.fn',
});
function loose() {}
export function setThing(
    name = '',
) {
    globalThis[helperFn(name)] = loose;
}
registerScriptlet(setThing, {
    name: 'set-thing.js',
    aliases: [
        'st.js',
    ],
    dependencies: [
        helperFn,
        loose,
    ],
});
async function secretFn() {
}
builtinScriptlets.push({
    name: 'secret.js',
    fn: secretFn,
    requiresTrust: true,
    dependencies: [ 'helper.fn' ],
});`);
(0, eval)(s.script([['st, testThing', false]])); assert.equal(typeof globalThis.testThing, 'function');
assert.equal(s.script([['secret', false]]), ''); assert.notEqual(s.script([['secret', true]]), '');
// Addresses that follow you: the desktop's own examples (app/shields/src/links.rs, detours.rs).
assert.equal(clean('https://a.test/p?id=7&utm_source=x&q=a%20b+c&fbclid=abc#part'), 'https://a.test/p?id=7&q=a%20b+c#part');
for (const u of ['https://a.test/', 'https://a.test/?', 'https://a.test/?id=1&&x=', 'https://a.test/#?gclid=1', 'https://a.test/?my_gclid=1', 'data:text/html,?gclid=1']) assert.equal(clean(u), null, u);
const l = new Links('[{"include":["*://*.track.example/r?*"],"exclude":["*://ok.track.example/*"],"action":"redirect","param":"url"},{"include":["*://b.example/*"],"exclude":[],"action":"base64,redirect","param":"u"}]', '[{"include":["*://*/*"],"exclude":["*://keep.example/*"],"params":["pk_kwd"]}]');
assert.equal(l.better('https://a.track.example/r?x=1&url=https%3A%2F%2Fshop.example%2Fp%3Fq%3D1%26utm_id%3D2', ''), 'https://shop.example/p?q=1');
assert.equal(l.better('https://b.example/?u=aHR0cHM6Ly9zaG9wLmV4YW1wbGUv', ''), 'https://shop.example/');
assert.equal(l.better('https://ok.track.example/r?url=https://shop.example', ''), null);
for (const bad of ['javascript:alert(1)', 'http://localhost/', 'https://b.track.example/', 'https://a b.example']) assert.equal(l.direct(`https://a.track.example/r?url=${encodeURIComponent(bad)}`), null, bad);
assert.equal(l.better('https://a.example/?pk_kwd=1', ''), 'https://a.example/'); assert.equal(l.better('https://keep.example/?pk_kwd=1', ''), null);
assert.equal(l.better('https://news.test/unsubscribe?mc_eid=5', 'https://news.test/mail'), null);
const di = Disguised.read(['! x\n||metrics.shop.example^\n||*.wild.example^\n', '||t.news.example^\n||metrics.shop.example^']);
assert.equal(di.all.length, 2); assert(di.has('eu.metrics.shop.example') && !di.has('www.shop.example') && !di.has('wild.example'));
// The same lists as the desktop.
const rust = (f) => readFileSync(new URL(`../../app/shields/src/${f}`, import.meta.url), 'utf8');
const names = [...rust('lib.rs').matchAll(/(?<!ubo_|brave_)list!\(\s*"([^"]+)"/g)].map((m) => m[1]);
assert.deepEqual([...LISTS, ...COOKIES].map((x) => x.name).sort(), [...new Set(names)].sort());
assert.equal(LANGUAGE_COUNT, rust('languages.rs').match(/"lang-\w+",\s*"https/g).length);
assert.deepEqual(forLanguages(['de', 'es']).map((x) => x.name), ['lang-de', 'lang-es', 'lang-pt']);
assert(!withoutAnswers('a.com##+js(set-cookie, x, 1)\na.com##.x').includes('set-cookie'));
console.log('matcher: all checks passed');

// With lists: how long reading them takes, how fast it decides, and what it makes of some real addresses.
const files = process.argv.slice(2);
if (files.length) {
  const f = new Filters();
  const t = performance.now();
  let slowest = 0;
  for (const l of files) { const b = performance.now(); f.add(readFileSync(l, 'utf8'), /ubo-|brave-/.test(l)); slowest = Math.max(slowest, performance.now() - b); }
  console.log(`read in ${(performance.now() - t).toFixed(0)} ms (one list ${slowest.toFixed(0)} ms at most): ${f.block.size} block, ${f.pass.size} allow, ${f.byName.size}+${f.general.size}+${f.hideOn.size} to hide, ${f.scripts.size} sites with scripts, ${f.skipped} left out, ${f.block.rest.length}+${f.pass.rest.length} without a word, ${(process.memoryUsage().heapUsed / 1e6).toFixed(0)} MB`);
  const hosts = ['www.nytimes.com', 'cdn.jsdelivr.net', 'www.google-analytics.com', 'securepubads.g.doubleclick.net', 'static.xx.fbcdn.net', 'i.ytimg.com', 'connect.facebook.net', 'images.example.org', 'c.amazon-adsystem.com', 'api.github.com'];
  const urls = Array.from({ length: 4000 }, (_, i) => [`https://${hosts[i % 10]}/assets/v${i}/main-${i * 7919}.bundle.js?id=${i}&ref=home&session=abc${i}`, i % 3 ? 'script' : 'image']);
  for (let round = 0; round < 3; round++) {
    const took = urls.map(([u, k]) => { const b = performance.now(); f.blocks(u, k, PAGE); return performance.now() - b; }).sort((a, b) => a - b);
    console.log(`round ${round + 1}: middle ${(took[2000] * 1000).toFixed(0)} µs, 99% under ${(took[3960] * 1000).toFixed(0)} µs, slowest ${took[3999].toFixed(1)} ms`);
  }
  for (const h of hosts) console.log(f.blocks(`https://${h}/x.js`, 'script', PAGE) ? 'blocked ' : 'let past', h);
  for (const h of ['www.youtube.com', 'www.nytimes.com', 'www.spiegel.de', 'example.org']) { const { css, work } = sorted(f.hides(h)); console.log(`${h}: ${css.length} hidden, ${work.length} worked out in the page, scripts ${f.calls(h).map((x) => x[0].slice(0, 50)).join(' | ').slice(0, 300) || 'none'}`); }
}
