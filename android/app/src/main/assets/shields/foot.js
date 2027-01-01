// What the page keeps at the lower edge. The engine itself lifts everything a page fixes there above the app's pill and bar,
// however much it is and wherever it stands; this only tells what the engine can't know:
// BAR: something reaches from side to side down there; its colour goes on under the pill, so that it looks like one piece.
// WHOLE: a page laid out over the whole height of the screen, or with something fixed by that height (100vh). The engine doesn't
// lift that, so the page itself has to end above the pill.
(() => {
  if (window !== top) return;
  const WHOLE = -1, BAR = -2;
  let last = null, timer = 0, whole = false;
  /** The colour behind `el` that goes from side to side: not that of a button. */
  const colourOf = (el) => {
    for (; el; el = el.parentElement || el.getRootNode()?.host) { if (el.getBoundingClientRect().width < innerWidth * .95) continue; const c = getComputedStyle(el).backgroundColor.match(/[\d.]+/g)?.map(Number); if (c && (c.length < 4 || c[3] > .9)) return (c[0] << 16) | (c[1] << 8) | c[2]; }
    return -1;
  };
  /** The part that stays where it is while the page moves, and that `el` belongs to. */
  const fixed = (el) => {
    for (; el && el !== document.documentElement; el = el.parentElement || el.getRootNode()?.host) { const at = getComputedStyle(el).position; if (at === 'fixed' || at === 'sticky') return el; }
    return null;
  };
  const measure = () => {
    timer = 0;
    if (document.fullscreenElement || !document.body || (visualViewport && visualViewport.scale > 1.01)) return;
    // `low`: down to there the engine keeps fixed things. 100vh is longer by the room of pill and bar.
    const low = document.documentElement.clientHeight || innerHeight, wide = innerWidth, long = document.scrollingElement?.scrollHeight ?? 0;
    const still = long <= low + 130;
    whole = still && (whole || long > low + 2);
    let deep = false, bar = null;
    for (const x of [.5, .12, .88]) {
      for (const y of [low - 4, low + 12, low + 32, low + 52, low + 72, low + 92]) {
        const f = fixed(document.elementFromPoint(wide * x, y)), r = f?.getBoundingClientRect();
        if (!r || getComputedStyle(f).pointerEvents === 'none') continue;
        if (r.bottom > low + 8) deep = true;
        else if (r.bottom >= low - 6 && r.width >= wide * .95) bar ??= f;
      }
    }
    // Only a page that is read from top to bottom gets it. Once there it stays: taking it away would make the page jump.
    if (!still) document.documentElement.toggleAttribute('data-constellations-room', true);
    const now = whole || deep ? WHOLE : bar ? BAR : 0;
    const colour = now === WHOLE ? colourOf([92, 72, 52, 32, 12, -4].map((y) => document.elementFromPoint(wide / 2, low + y)).find((e) => e && e !== document.documentElement && e !== document.body) || document.body) : bar ? colourOf(bar) : -1;
    const key = `${now} ${colour}`;
    if (key !== last) { last = key; browser.runtime.sendMessage({ foot: now, colour }).catch(() => {}); }
  };
  const soon = (wait) => { clearTimeout(timer); timer = setTimeout(measure, wait); };
  addEventListener('DOMContentLoaded', () => soon(300));
  addEventListener('load', () => soon(400));
  addEventListener('pageshow', (e) => { if (e.persisted) { last = null; soon(100); } });
  addEventListener('resize', () => soon(200));
  document.addEventListener('scroll', () => soon(250), { capture: true, passive: true });
  document.addEventListener('click', () => soon(700), true);
  // Notices like to come a little later than the page.
  addEventListener('load', () => { setTimeout(measure, 1500); setTimeout(measure, 4000); });
})();
