// node android/test/test_film.js: which video of a page is its film, and which files are the film's.
import assert from 'node:assert/strict';
import '../app/src/main/assets/shields/film.js';
const { LEAST, weigh, files } = globalThis.constellationsFilm;

// A phone 363 points wide. What videos look like there.
const like = (o) => ({ screen: 363, w: 363, h: 204, length: 600, muted: false, loop: false, controls: false, going: true, touched: false, link: false, names: [], ...o });
const film = weigh(like({ touched: true }));
const kinds = {
  'a film that was tapped': [like({ touched: true }), true],
  'one that begins by itself without sound': [like({ muted: true }), true],
  'a live broadcast': [like({ length: Infinity }), true],
  'a film held upright': [like({ w: 363, h: 645, length: 14, loop: true }), true],
  'a paused film': [like({ going: false }), true],
  'its player has "ads" in a name, but it was tapped': [like({ touched: true, names: ['player', 'video-js vjs-ads'] }), true],
  'a player that says it has no ads': [like({ muted: true, names: ['player no-ads'] }), true],
  'a preview in a list as wide as the screen': [like({ length: 9, muted: true, loop: true, link: true }), false],
  'a preview that is not looped': [like({ length: 12, muted: true, link: true, names: ['thumb-video'] }), false],
  'a small preview': [like({ w: 170, h: 96, length: 20, muted: true, names: ['video-preview'] }), false],
  'a banner': [like({ w: 300, h: 250, length: 30, muted: true, names: ['banner-box'] }), false],
  'a banner strip': [like({ w: 320, h: 50, length: 15, muted: true, loop: true }), false],
  'a moving background': [like({ h: 700, length: 12, muted: true, loop: true }), false],
  'one that is not shown': [like({ w: 0, h: 0 }), false],
};
for (const [name, [facts, is]] of Object.entries(kinds)) { const n = weigh(facts); assert.equal(n >= LEAST, is, `${name}: ${n}`); assert(n <= film, `${name} weighs more than the film: ${n}`); }
// The film counts as the film while it is paused and a banner without a telling name runs beside it.
assert(weigh(like({ going: false })) > weigh(like({ w: 300, h: 250, length: 30, muted: true })));

// Which files. A page that feeds its film through a script, with banners and previews around it.
const banner = { url: 'https://a.example/banner.mp4', asked: 'https://a.example/banner.mp4', kind: 'file', size: 2e6, frame: 0, media: true };
const preview = { ...banner, url: 'https://c.example/p1.mp4', asked: 'https://c.example/p1.mp4' };
const list = { url: 'https://c.example/all.m3u8', asked: 'https://c.example/all.m3u8', kind: 'list', size: 0, frame: 0, media: false };
const other = { ...list, url: 'https://ads.example/x.m3u8', frame: 7 };
const urls = (l) => l.map((x) => x.url);
let a = files([banner, preview, list, other], { fed: true, frame: 0 });
assert.deepEqual(urls(a.mine), [list.url]); assert.deepEqual(urls(a.rest), [banner.url, preview.url, other.url]);
// Its film has an address: that one, not the newest.
const whole = { ...banner, url: 'https://c.example/film.mp4', asked: 'https://c.example/film.mp4', size: 9e8 };
a = files([banner, whole, preview], { source: whole.url, frame: 0 });
assert.deepEqual([urls(a.mine), a.mine[0].size], [[whole.url], 9e8]); assert.deepEqual(urls(a.rest), [banner.url, preview.url]);
// One that was sent on to another server is still the same film, and not offered twice.
a = files([{ ...whole, url: 'https://cdn.example/x?key=1', asked: 'https://c.example/get?id=1' }, banner], { source: 'https://c.example/get?id=1', frame: 0 });
assert.deepEqual([urls(a.mine), urls(a.rest)], [['https://c.example/get?id=1'], [banner.url]]);
// Fed by a script, without a list: the largest of what the script loaded.
a = files([banner, { ...whole, media: false }, { ...whole, url: 'https://c.example/little.mp4', size: 4e6, media: false }], { fed: true, frame: 0 });
assert.deepEqual(urls(a.mine), [whole.url]);
// Fed by a script, and an address stands in the page that is not what plays: the list. Only without anything else, the address.
const left = 'https://c.example/watch?id=1';
a = files([banner, list], { fed: true, source: left, frame: 0 });
assert.deepEqual([urls(a.mine), a.mine[0].kind, urls(a.rest)], [[list.url], 'list', [banner.url]]);
assert.deepEqual(urls(files([banner], { fed: true, source: left, frame: 0 }).mine), [left]);
// The browser plays the list itself: that one, whatever else stands there.
a = files([list], { stream: list.url, source: left, frame: 0 });
assert.deepEqual([urls(a.mine), a.mine[0].kind], [[list.url], 'list']);
// A page that says nothing about a video: everything is only "other".
assert.equal(files([list], null).mine.length, 0); assert.equal(files([list], { frame: 0 }).rest.length, 1);
console.log('film: all right');
