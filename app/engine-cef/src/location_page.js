// Runs in every frame of a website before the site's own scripts (location.rs; Linux only).
//
// Chromium hands a place to a page, and only to one that may have it. But it does not tell the browser
// that a page wants one, and it answers "unavailable" at once while the desktop is still looking. So a
// single watch of Chromium's own stands behind everything the page asks for here: the page waits as long
// as it said it would, and gets Chromium's own objects. The browser hears "wanted" or "no longer wanted"
// through the console, never who asks or why, and checks for itself that some site in the tab is allowed.
//
// The function returned here is for the browser only: the desktop has no place, or has one again.
(() => {
  'use strict';
  const proto = globalThis.Geolocation?.prototype;
  if (!proto || !isSecureContext) return null;
  const look = Object.getOwnPropertyDescriptor;
  const { getCurrentPosition: once, watchPosition: watch, clearWatch: clear } = proto;
  const mine = look(Navigator.prototype, 'geolocation').get;
  const { apply } = Reflect;
  const [say, later, never, report, now] = [console.debug.bind(console), setTimeout.bind(globalThis), clearTimeout.bind(globalThis), reportError.bind(globalThis), Date.now];
  const key = Math.random().toString(36).slice(2, 12);

  const asks = new Map();   // our number -> what the page asked for
  let next = 1;
  let geo = null;           // the page's navigator.geolocation
  let pump = 0;             // Chromium's watch behind them all
  let exact = false;        // ...asked for the exact place
  let allowed = false;      // Chromium let it through: only now the time a page gave runs
  let place = null;         // the last one of this watch
  let latest = null;        // the last one at all, for `maximumAge`
  let nothing = null;       // Chromium's own "unavailable"
  let failed = false;       // the browser said there is no place to be had
  let said = false;         // ...and the page knows
  let left = false;         // the page is not shown any more (it may come back)
  let told = '0';

  const tell = () => {
    const word = pump && allowed && !left && !document.hidden ? (exact ? '2' : '1') : '0';
    if (word !== told) { told = word; say(`__ody_place__:${key}:${word}`); }
  };
  // A mistake in the page's own function shows up as its mistake, and the others still get theirs.
  const answer = (f, value) => { if (typeof f === 'function') try { f.call(undefined, value); } catch (e) { report(e); } };
  const finish = (id, ask) => { never(ask.timer); ask.timer = 0; if (!ask.live) asks.delete(id); };

  const settle = () => {
    const wanted = [...asks.values()].some((a) => a.exact);
    if (!asks.size) {
      if (pump) apply(clear, geo, [pump]);
      pump = 0; exact = allowed = failed = said = false; place = null;
    } else if (!pump || wanted !== exact) {
      if (pump) apply(clear, geo, [pump]);
      exact = wanted; place = null;
      pump = apply(watch, geo, [found, trouble, { enableHighAccuracy: exact }]);
    }
    tell();
  };
  const clocks = () => {
    for (const [id, ask] of asks) {
      if (ask.timer || ask.answered || ask.wait === Infinity) continue;
      ask.timer = later(() => {
        ask.answered = true; finish(id, ask);
        // The page gets Chromium's own object for "it took too long".
        apply(once, geo, [(p) => answer(ask.ok, p), (e) => answer(ask.err, e), { timeout: 0 }]);
        settle();
      }, Math.min(ask.wait, 0x7fffffff));
    }
  };
  const give = (id, ask) => { ask.answered = true; finish(id, ask); answer(ask.ok, place); };
  const fail = (id, ask) => { ask.answered = true; finish(id, ask); answer(ask.err, nothing); };

  const found = (position) => {
    place = latest = position; allowed = true; failed = said = false;
    tell();   // also when it is over at once: the user sees that the page got it
    for (const [id, ask] of [...asks]) if (asks.has(id)) give(id, ask);
    settle();
  };
  const trouble = (error) => {
    if (error.code === 1) {
      const all = [...asks.values()];
      for (const ask of all) never(ask.timer);
      asks.clear(); latest = null;
      settle();
      for (const ask of all) answer(ask.err, error);
      return;
    }
    // Chromium says this whenever it has no place yet, also just before each new one. Whether it is
    // true is known by the browser.
    nothing = error; allowed = true;
    clocks(); tell();
    if (failed && !said) none();
  };
  const none = () => {
    said = true;
    for (const [id, ask] of [...asks]) if (asks.has(id)) fail(id, ask);
    settle();
  };

  const add = (ok, err, options, live) => {
    const id = next++;
    asks.set(id, { ok, err, live, timer: 0, answered: false, ...options });
    settle();
    if (allowed) clocks();
    // Others here are being told already: what they know is good for this one too.
    if (place || (failed && nothing)) later(() => { const a = asks.get(id); if (a && !a.answered) { place ? give(id, a) : fail(id, a); settle(); } }, 0);
    return id;
  };
  const whole = (v, otherwise) => { if (v === undefined) return otherwise; const n = Number(v); return Number.isNaN(n) ? 0 : Math.max(0, n); };

  // Whatever is not a proper request goes to Chromium as it is, which has the right complaint.
  const wrap = (name, work) => {
    const d = look(proto, name);
    const original = d.value;
    d.value = new Proxy(original, {
      apply: (_, self, args) => {
        geo ??= apply(mine, navigator, []);
        return self === geo ? work(args, () => apply(original, self, args)) : apply(original, self, args);
      },
    });
    Object.defineProperty(proto, name, d);
  };
  const request = (live) => (args, plain) => {
    const [ok, err, o] = args;
    const proper = typeof ok === 'function' && (err == null || typeof err === 'function') && (o == null || typeof o === 'object');
    if (!proper) return plain();
    const options = { exact: !!o?.enableHighAccuracy, wait: whole(o?.timeout, Infinity) };
    const age = whole(o?.maximumAge, 0);
    if (!live && latest && age && latest.timestamp > now() - age) {
      apply(once, geo, [ok, (e) => { if (e.code === 2) add(ok, err, options, false); else answer(err, e); }, { maximumAge: age }]);
      return undefined;
    }
    const id = add(ok, err, options, live);
    return live ? id : undefined;
  };
  wrap('getCurrentPosition', request(false));
  wrap('watchPosition', request(true));
  wrap('clearWatch', (args, plain) => {
    const id = Number(args[0]) | 0;
    const ask = asks.get(id);
    if (!ask?.live) return args.length ? undefined : plain();
    never(ask.timer); asks.delete(id);
    settle();
    return undefined;
  });

  document.addEventListener('visibilitychange', tell);
  addEventListener('pagehide', () => { left = true; tell(); });
  addEventListener('pageshow', () => { left = false; tell(); });

  return (word) => {
    const lost = word === 'lost';
    failed = lost;
    if (!lost) said = false;
    else {
      // It may be that the site was not allowed just now: when it is again, the browser hears it anew.
      told = '';
      place = null;
      if (nothing && !said) none();
    }
  };
})()
