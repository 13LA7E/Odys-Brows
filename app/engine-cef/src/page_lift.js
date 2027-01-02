// While the Helm lies over a page, what the page keeps at its lower edge stands above it: banners, cookie boxes, buttons, the line to
// write in. `room`: where the Helm is, as shares of the view (left, right, top); null: it is gone. Runs in the page, knows nothing of us.
((room) => {
  const KEY = Symbol.for('lifted'), GAP = 8, CALM = 220;
  const old = document[KEY];
  if (old) { old.room = room; old.look(); return; }
  if (!room) return;
  const moved = new Map(); // element -> what its own style said
  const me = { room, look };
  Object.defineProperty(document, KEY, { value: me, configurable: true });
  const slow = () => (matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : CALM);
  const USE = 'a[href],button,input,textarea,select,video,audio,iframe,[role=button],[contenteditable=""],[contenteditable=true],[onclick],[tabindex]';
  const scrolls = (el) => el.scrollHeight > el.clientHeight + 4 && /auto|scroll|overlay/.test(getComputedStyle(el).overflowY);

  const film = (el) => [...el.querySelectorAll('video')].some((v) => v.getBoundingClientRect().height >= innerHeight * .6);
  /** The part at the bottom that `hit` belongs to: it stays where it is while the page moves, and isn't the whole page. */
  function part(hit) {
    const root = document.scrollingElement || document.documentElement, still = root.scrollHeight <= innerHeight + 4;
    let small = null, size = null, whole = false;
    for (let el = hit; el && el !== document.body && el !== document.documentElement; el = el.parentElement || el.getRootNode()?.host) {
      if (scrolls(el) && el.getBoundingClientRect().height > innerHeight * .5) return null; // it can be scrolled up
      // What holds something larger than itself (a wrapper without a height round a whole player) holds the page: moved, it would take
      // the page with it, and what measures itself by the window would be measured by the wrapper, to nothing.
      const r = el.getBoundingClientRect();
      if (r.height >= innerHeight * .6 || (size && (r.top > size.top + 1 || r.bottom < size.bottom - 1)) || film(el)) whole = true;
      if (!whole) { small = el; size = r; }
      const at = getComputedStyle(el).position;
      if (at === 'fixed' || (at === 'sticky' && getComputedStyle(el).bottom !== 'auto')) return small;
    }
    return still ? small : null;
  }
  /** A film's own page: the film fills the window and nothing scrolls. Its player shows and hides its buttons by itself; they stay where
      they are. (Silent and endless is a moving background, not a film.) */
  const watching = () => (document.scrollingElement?.scrollHeight ?? 0) <= innerHeight + 4 && [...document.querySelectorAll('video')].some((v) => {
    const r = v.getBoundingClientRect();
    return r.height >= innerHeight * .8 && r.width >= innerWidth * .8 && !(v.muted && v.loop);
  });
  const useful = (el) => el.matches(USE) || !!el.querySelector(USE) || !!el.shadowRoot;
  /** Where it would be without us. */
  const place = (el) => { const r = el.getBoundingClientRect(), up = moved.has(el) ? -parseFloat(getComputedStyle(el).translate.split(' ')[1] || 0) : 0; return { left: r.left, right: r.right, top: r.top + up, bottom: r.bottom + up }; };

  function look() {
    clearTimeout(me.timer);
    if (!me.room || document.fullscreenElement || watching()) {
      down();
      if (me.room) me.timer = setTimeout(look, 400);
      return;
    }
    const [l, r, t] = me.room, top = innerHeight * t, up = innerHeight - top + GAP, found = new Set();
    const scan = (x0, x1, y0, y1) => {
      for (let i = 0; i <= 6; i++) for (let j = 0; j <= 4; j++) {
        for (const hit of document.elementsFromPoint(x0 + 2 + (x1 - x0 - 4) * i / 6, y0 + 2 + (y1 - y0 - 4) * j / 4).slice(0, 12)) {
          const p = part(hit);
          if (p && !found.has(p) && ![...found].some((f) => f.contains(p)) && useful(p)) { found.forEach((f) => { if (p.contains(f)) found.delete(f); }); found.add(p); }
        }
      }
    };
    for (const el of moved.keys()) if (el.isConnected) found.add(el); // those that went up are no longer there to be found
    scan(innerWidth * l, innerWidth * r, top, innerHeight);
    // What goes up must not go over what stands on it: that goes up as well.
    for (let n = 0, was = -1; n < 4 && found.size && found.size !== was; n++) {
      was = found.size;
      for (const p of [...found].map(place)) scan(Math.max(0, p.left), Math.min(innerWidth, p.right), Math.max(0, p.top - up), Math.max(4, p.top));
    }
    for (const el of found) {
      if (moved.has(el)) continue;
      const s = getComputedStyle(el);
      if (s.translate !== 'none') continue;
      moved.set(el, { translate: el.style.translate, transition: el.style.transition });
      el.style.setProperty('transition', [s.transition, `translate ${slow()}ms cubic-bezier(.2,.8,.2,1)`].filter((x) => x && !/^(all|none) 0s/.test(x)).join(', '), 'important');
      el.style.setProperty('translate', `0 -${up}px`, 'important');
    }
    // Room at the end of a page that scrolls, so that its last line can be pulled up above the Helm. It stays: taking it away would move the page.
    const root = document.scrollingElement;
    if (!me.end && root && root.scrollHeight > innerHeight + 4) { me.end = true; document.documentElement.style.setProperty('padding-bottom', `${Math.ceil(up)}px`, 'important'); }
    me.timer = setTimeout(look, 400); // notices like to come a little later; ends with the Helm
  }

  function down() {
    for (const el of moved.keys()) el.style.setProperty('translate', '0 0px', 'important');
    const back = [...moved]; moved.clear();
    setTimeout(() => { for (const [el, s] of back) if (!moved.has(el)) { el.style.translate = s.translate; el.style.transition = s.transition; } }, slow() + 30);
  }
  addEventListener('fullscreenchange', look);
  look();
})
