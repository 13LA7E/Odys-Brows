// What the page itself keeps at the lower edge, so that the app's pill does not lie on it. Told only when that changes:
// a bar (YouTube's, a shop's, the line to write in of a chat): how high it is; the pill stands above it.
// WHOLE: a page laid out as an app, over the whole height; it is not given more room at its end.
// SHEET: a notice with buttons down there; it stands above pill and bar, on ground of its own colour.
(() => {
  if (window !== top) return;
  const HIGHEST = 140, WHOLE = -1, SHEET = -2;
  let last = null, timer = 0, whole = false;
  const colourOf = (el) => {
    for (; el && el !== document.documentElement; el = el.parentElement) { const c = getComputedStyle(el).backgroundColor.match(/[\d.]+/g)?.map(Number); if (c && (c.length < 4 || c[3] > .9)) return (c[0] << 16) | (c[1] << 8) | c[2]; }
    return -1;
  };
  const measure = () => {
    timer = 0;
    if (document.fullscreenElement || !document.body || (visualViewport && visualViewport.scale > 1.01)) return;
    const low = document.documentElement.clientHeight || innerHeight, wide = innerWidth, long = document.scrollingElement?.scrollHeight ?? 0;
    // A page as high as the screen is laid out as an app: what lies lowest in it stays there.
    const still = long <= low + 70;
    whole = still && (whole || long > low + 2);
    let foot = 0, stays = still, sheet = null, over = false;
    for (let el = document.elementFromPoint(wide / 2, low - 4); el && el !== document.body && el !== document.documentElement; el = el.parentElement || el.getRootNode()?.host) {
      const r = el.getBoundingClientRect(), at = getComputedStyle(el).position, down = r.bottom >= low - 6 && r.width >= wide * .6;
      if (down && r.height <= HIGHEST) foot = Math.max(foot, low - r.top);
      if (at === 'fixed' || at === 'sticky') { stays = true; if (down && r.height >= low * .9) over = true; else if (down && r.height > HIGHEST) sheet = el; break; }
    }
    // Only a page that is read from top to bottom gets it. Once there it stays: taking it away would make the page jump.
    if (!still && !(stays && foot > 20)) document.documentElement.toggleAttribute('data-constellations-room', true);
    const colour = sheet ? colourOf(sheet) : -1;
    const now = colour >= 0 ? SHEET : stays && foot > 20 ? Math.round(foot * devicePixelRatio) : whole || over ? WHOLE : 0;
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
