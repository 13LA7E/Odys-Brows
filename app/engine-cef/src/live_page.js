// The page's side of the Helm's card (live.rs). film.js and read.js stand before it, in the same function: nothing of this can be
// seen from the page. Functions of the page's own world are only watched; what they answer is the engine's.
const { weigh, LEAST } = globalThis.constellationsFilm, me = Math.random().toString(36).slice(2, 12);
const out = console.debug.bind(console), write = JSON.stringify;
const send = (o) => out(`__ody_live__:${write({ f: me, ...o })}`);
/** `after(answer, self, args)` is told of every call; a Proxy still says "[native code]". */
const watch = (owner, name, after, kind = 'value') => {
  const d = owner && Object.getOwnPropertyDescriptor(owner, name);
  if (typeof d?.[kind] !== 'function') return;
  d[kind] = new Proxy(d[kind], { apply(f, self, args) { const r = Reflect.apply(f, self, args); try { after(r, self, args); } catch { /* the page's own objects */ } return r; } });
  Object.defineProperty(owner, name, d);
};

/** So early, some classes do not stand on `window` yet; what is made of them does exist. */
const kind = (thing) => thing && Object.getPrototypeOf(thing);

// --- The camera and the microphone ---

const tracks = new Set(), then = Promise.prototype.then;
let used = 0, looking = 0;
/** Told when it changes. A page that stops a track itself causes no event, so it is looked at while there are some. */
const uses = () => {
  let now = 0;
  for (const t of tracks) if (t.readyState === 'ended') tracks.delete(t); else now |= t.kind === 'video' ? 1 : 2;
  if (now !== used) { used = now; send({ uses: now }); }
  if (!now) { clearInterval(looking); looking = 0; } else looking ||= setInterval(uses, 1000);
};
const hold = (list) => { for (const t of list) tracks.add(t); uses(); };
let learnt = false;
const given = (stream) => {
  const list = stream.getTracks();
  if (!learnt && list.length) { // copies of them count too
    learnt = true;
    watch(kind(list[0]), 'clone', (t, self) => { if (tracks.has(self)) hold([t]); });
    watch(kind(stream), 'clone', (s, self) => { if (self.getTracks().some((t) => tracks.has(t))) hold(s.getTracks()); });
  }
  hold(list);
};
watch(kind(navigator.mediaDevices), 'getUserMedia', (p) => { Reflect.apply(then, p, [given, () => {}]); });
const stop = () => { for (const t of tracks) if (t.readyState === 'live') { t.stop(); t.dispatchEvent(new Event('ended')); } uses(); };

// --- What plays ---

const known = new Map(), handlers = new Map(); // element -> what was noticed of it
let last = '', later = 0, shown = null, finger = null;
addEventListener('pointerup', (e) => { if (e.isTrusted) finger = { x: e.clientX, y: e.clientY, at: performance.now() }; }, true);
const names = (v) => { const l = []; for (let el = v, i = 0; el && i < 8 && el !== document.body && el !== document.documentElement; i++, el = el.parentElement || el.getRootNode()?.host) l.push(`${el.id || ''} ${el.getAttribute?.('class') || ''}`); return l; };
const weight = (v) => {
  const quiet = v.muted || v.volume === 0;
  if (v.srcObject) return 0; // a call, not a film
  // A sound: not the short ones a page makes when something is pressed.
  if (v.localName === 'audio' || !v.videoWidth) return quiet || v.duration < 6 ? 0 : v.paused ? 50 : 70;
  const r = v.getBoundingClientRect();
  return weigh({ w: r.width, h: r.height, screen: Math.min(screen.width, screen.height), length: v.duration, muted: quiet, loop: v.loop,
    controls: v.controls, going: !v.paused && !v.ended, touched: known.get(v)?.wanted, link: !!v.closest('a[href]'), names: names(v) });
};
const text = (x) => String(x ?? '').slice(0, 200);
const about = () => {
  later = 0;
  // One outside the page may be a player's own: it goes when it has nothing to play any more.
  for (const v of known.keys()) if (!v.isConnected && v.paused && (v.ended || !v.currentSrc || v.localName === 'video')) known.delete(v);
  let best = null, most = LEAST - 1;
  for (const v of known.keys()) if (v.readyState > 0) { const n = weight(v) + (v === shown ? 5 : 0); if (n > most) { most = n; best = v; } }
  shown = best;
  const s = navigator.mediaSession, m = s?.metadata, art = m?.artwork?.length ? m.artwork[m.artwork.length - 1].src : '';
  const now = best && {
    at: best.currentTime, length: Number.isFinite(best.duration) ? best.duration : 0, live: best.duration === Infinity, going: !best.paused && !best.ended, ended: best.ended,
    rate: best.playbackRate, film: best.localName === 'video' && best.videoWidth > 0, guarded: !!best.mediaKeys, weight: most,
    title: text(m?.title), artist: text(m?.artist), next: handlers.has('nexttrack'), previous: handlers.has('previoustrack'), art: /^https?:/.test(art) ? art.slice(0, 2000) : '',
  };
  // Its place counts only when it jumped: the browser counts on by itself.
  const key = now ? write({ ...now, at: now.going ? Math.round(now.at - performance.now() / 1000 * now.rate) : Math.round(now.at) }) : '';
  if (key !== last) { last = key; send({ media: now }); }
};
const soon = (e) => {
  const k = known.get(e?.target);
  if (k && (e.type === 'play' || e.type === 'playing') && finger && performance.now() - finger.at < 5000) {
    const r = e.target.getBoundingClientRect();
    if (finger.x >= r.left && finger.x <= r.right && finger.y >= r.top && finger.y <= r.bottom) k.wanted = true;
  }
  later ||= setTimeout(about, 250);
};
const TOLD = ['play', 'playing', 'pause', 'ended', 'seeked', 'ratechange', 'durationchange', 'volumechange', 'emptied', 'resize'];
const know = (v) => { if (!known.has(v)) { known.set(v, {}); for (const n of TOLD) v.addEventListener(n, soon); } };
// Those in closed parts of the page, or in no page at all, are only noticed when they are played by a script.
watch(HTMLMediaElement.prototype, 'play', (_, self) => { know(self); soon({ type: 'play', target: self }); });
for (const n of ['play', 'playing']) document.addEventListener(n, (e) => { if (e.target instanceof HTMLMediaElement) { know(e.target); soon(e); } }, true);
watch(kind(navigator.mediaSession), 'setActionHandler', (_, self, [name, f]) => { if (f) handlers.set(String(name), f); else handlers.delete(String(name)); soon(); });
watch(kind(navigator.mediaSession), 'metadata', () => soon(), 'set');

// --- The article, and the language of the page ---

let again = () => {};
if (window === top) {
  again = globalThis.constellationsReading(send);
  const words = () => {
    let sample = '';
    for (const p of document.querySelectorAll('p, h1, h2, li')) { if (sample.length > 1500) break; if (!p.closest('code, pre, [translate=no]')) sample += `${p.textContent.trim().slice(0, 400)}\n`; }
    if (sample.length <= 120) return;
    send({ sample: sample.slice(0, 2000), lang: text(document.documentElement.lang) });
    // Read on as it is: nobody wants it translated.
    const on = () => { if (scrollY > innerHeight * .8) { removeEventListener('scroll', on); send({ passed: true }); } };
    addEventListener('scroll', on, { passive: true });
  };
  addEventListener('load', () => setTimeout(words, 700));
}
addEventListener('pagehide', () => { if (used) { used = 0; send({ uses: 0 }); } if (last) { last = ''; send({ media: null }); } });
addEventListener('pageshow', (e) => { if (e.persisted) { soon(); uses(); } });

/** The video that the page's menu was opened on, for "Download the video". */
let pointed = null, pointedAt = -1e9;
addEventListener('contextmenu', (e) => {
  const under = [e.target, ...document.elementsFromPoint(e.clientX, e.clientY)];
  pointed = under.find((x) => x instanceof HTMLVideoElement) || null; pointedAt = performance.now();
}, true);
/** What the film is made of, as far as the page shows it: its file, or the list that the browser itself plays. */
const source = (one) => {
  const held = pointed && performance.now() - pointedAt < 60_000 ? pointed : null, v = (one ? null : held) || shown;
  if (!v) return;
  // An empty address in the page reads as that of the page itself.
  const bare = (u) => u.split('#')[0], page = [location.href, document.baseURI].map(bare), at = v.currentSrc || '', list = /^https?:.*\.m3u8([?#]|$)/i;
  const all = [at, ...[...v.querySelectorAll('source')].map((s) => s.src)].filter((u) => /^https?:/i.test(u) && !/\.(m3u8|mpd)([?#]|$)/i.test(u) && !page.includes(bare(u)));
  send({ source: {
    source: v.mediaKeys ? '' : all.find((u) => /\.mp4([?#]|$)/i.test(u)) || all[0] || '', stream: list.test(at) ? at : '', fed: at.startsWith('blob:') || !!v.srcObject,
    length: Number.isFinite(v.duration) ? v.duration : 0, page: location.href, guarded: !!v.mediaKeys, weight: v === held ? 1000 : weight(v), title: v === shown ? text(navigator.mediaSession?.metadata?.title) : '',
  } });
};

const act = (action, details = {}) => { const f = handlers.get(action); if (!f) return false; f({ action, ...details }); return true; };
const DO = {
  play: () => shown?.play().catch(() => {}),
  pause: () => shown?.pause(),
  next: () => act('nexttrack'),
  previous: () => act('previoustrack'),
  skip: (by) => { if (!shown || !Number.isFinite(by)) return; const to = Math.max(0, Math.min(shown.duration || 0, shown.currentTime + by)); if (!act('seekto', { seekTime: to })) shown.currentTime = to; },
  again: () => { last = ''; about(); again(); },
  source: (_, one) => source(one),
};
return (word) => {
  const m = JSON.parse(word);
  if (m.do === 'stop') stop();
  else if ((m.do === 'again' || m.f === me || (m.do === 'source' && !m.f)) && Object.hasOwn(DO, m.do)) try { DO[m.do](m.by, m.f); } catch { /* the page's own function failed */ }
};
