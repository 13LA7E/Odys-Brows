// node android/test/test_match.js [list.txt ...]: checks the ad blocker's matcher. With lists: how fast it is.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Filters, siteOf, hostOf, parse } from '../app/src/main/assets/shields/match.js';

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
for (const r of ['||a.com^$removeparam=x', '||a.com^$csp=script-src', '||a.com^$redirect=noop.js', '||a.com^$popup', '/ad[0-9]+/', '*', '||a.com^$domain=a.*', '||a.com^$badfilter']) assert.equal(parse(r), null, r);
// Addresses inside the browser are never touched.
assert(!hit('-ad-', 'data:image/png;base64,x-ad-y', 'image'));
// Hiding.
const h = make('##.ad-box\n##.side > .ad\n###top-ad\nnews.example##.promo\nnews.example#@#.ad-box\nother.com##.x\n~z.com##.y\na.com#?#div:has-text(Ad)');
assert.deepEqual(h.hides('www.news.example'), ['.promo']);
assert.deepEqual(h.hidesNames('www.news.example', ['.ad-box', '#top-ad']), ['#top-ad']);
assert.deepEqual(h.hidesNames('b.com', ['.ad-box', '.side', '.none']), ['.ad-box', '.side > .ad']);
console.log('matcher: all checks passed');

const lists = process.argv.slice(2);
if (lists.length) {
  const f = new Filters();
  let t = performance.now();
  for (const l of lists) f.add(readFileSync(l, 'utf8'));
  console.log(`read in ${(performance.now() - t).toFixed(0)} ms: ${f.block.size} block, ${f.pass.size} allow, ${f.byName.size} names to hide, ${f.skipped} rules left out, ${f.block.rest.length}+${f.pass.rest.length} without a word`);
  const urls = [];
  const hosts = ['www.nytimes.com', 'cdn.jsdelivr.net', 'www.google-analytics.com', 'securepubads.g.doubleclick.net', 'static.xx.fbcdn.net', 'i.ytimg.com', 'connect.facebook.net', 'images.example.org', 'c.amazon-adsystem.com', 'api.github.com'];
  for (let i = 0; i < 4000; i++) urls.push([`https://${hosts[i % 10]}/assets/v${i}/main-${i * 7919}.bundle.js?id=${i}&ref=home&session=abc${i}`, i % 3 ? 'script' : 'image']);
  for (let round = 0; round < 3; round++) {
    const took = urls.map(([u, k]) => { const s = performance.now(); f.blocks(u, k, PAGE); return performance.now() - s; }).sort((a, b) => a - b);
    console.log(`round ${round + 1}: middle ${(took[2000] * 1000).toFixed(0)} µs, 99% under ${(took[3960] * 1000).toFixed(0)} µs, slowest ${took[3999].toFixed(1)} ms`);
  }
  for (const h of hosts) console.log(f.blocks(`https://${h}/x.js`, 'script', PAGE) ? 'blocked ' : 'let past', h);
}
