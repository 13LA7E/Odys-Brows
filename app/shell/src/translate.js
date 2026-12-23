// Translating a page in place (Q-09). Collects the page's text, nearest to what is on screen
// first, and puts each answer back as plain text: never as HTML. `step` hands out the next
// paragraphs and takes the ones that are done. A small bar says how far it is.
(() => {
  const KEY = '__constellationsTranslate';
  if (window[KEY]) return;
  const SKIP = 'script, style, noscript, template, textarea, input, select, option, code, pre, kbd, samp, svg, math, canvas, iframe, object, [translate=no], .notranslate, [contenteditable]:not([contenteditable=false])';
  const INLINE = /^(inline|contents|ruby)/;
  const blocks = [];
  const seen = new WeakSet();
  let language = '';
  let shown = true;
  let state = 'busy'; // busy, done, stopped
  let note = '';

  const blockOf = (node) => {
    let e = node.parentElement;
    while (e && e.parentElement && INLINE.test(getComputedStyle(e).display)) e = e.parentElement;
    return e;
  };
  const collect = () => {
    if (!document.body) return;
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => (!seen.has(n) && /\p{L}/u.test(n.data) && n.parentElement && !n.parentElement.closest(SKIP)
        ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP),
    });
    let last = null;
    while (walk.nextNode() && blocks.length < 6000) {
      const n = walk.currentNode;
      seen.add(n);
      const e = blockOf(n);
      const text = n.data;
      // Very long texts go in parts of their own; so does what is in another block.
      if (!last || last.e !== e || last.size + text.length > 1500) blocks.push(last = { e, nodes: [], size: 0, to: null, asked: false });
      last.nodes.push({ n, was: text, inline: n.parentElement !== e });
      last.size += text.length;
    }
  };
  const put = (b) => b.nodes.forEach((x, i) => {
    if (!x.n.isConnected) return;
    // The page changed this text itself in the meantime: leave it.
    const mine = b.to ? x.was.match(/^\s*/)[0] + b.to[i].trim() + x.was.match(/\s*$/)[0] : x.was;
    if (x.n.data === x.was || x.n.data === mine) x.n.data = shown ? mine : x.was;
  });

  // The bar: ours, so the page's own styles don't reach it.
  const host = document.createElement('div');
  const root = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`
    :host { all: initial; position: fixed; left: 50%; top: 14px; transform: translateX(-50%); z-index: 2147483646; }
    .bar { display: flex; align-items: center; gap: 4px; padding: 5px 6px 5px 16px; border-radius: 19px; background: #14181d; color: #e8ecef;
      font: 13px/1.4 'Familjen Grotesk', system-ui, sans-serif; box-shadow: 0 6px 24px rgba(0, 0, 0, .35); max-width: 80vw; }
    span { margin-right: 8px; }
    button { all: unset; cursor: pointer; color: #aeb7bf; padding: 4px 10px; border-radius: 13px; white-space: nowrap; }
    button:hover, button:focus-visible { background: #232a31; color: #e8ecef; }`);
  root.adoptedStyleSheets = [sheet];
  const bar = document.createElement('div');
  bar.className = 'bar';
  bar.setAttribute('role', 'status');
  const text = document.createElement('span');
  const button = (label, act) => {
    const b = document.createElement('button');
    b.type = 'button'; b.textContent = label;
    b.addEventListener('click', (e) => { if (e.isTrusted) act(); });
    return b;
  };
  const swap = button('', () => toggle());
  const stop = button('Stop', () => { state = 'stopped'; paint(); });
  const hide = button('✕', () => host.remove());
  hide.setAttribute('aria-label', 'Hide');
  bar.append(text, swap, stop, hide);
  root.append(bar);
  const paint = () => {
    const done = blocks.filter((b) => b.done).length;
    text.textContent = note || (state === 'busy'
      ? `Translating to ${language}… ${blocks.length ? Math.round((done / blocks.length) * 100) : 0}%`
      : state === 'done' ? `Translated to ${language} on this computer` : 'Translation stopped');
    swap.textContent = shown ? 'Show original' : 'Show translation';
    swap.style.display = done ? '' : 'none';
    stop.style.display = state === 'busy' ? '' : 'none';
  };
  const toggle = () => {
    shown = !shown;
    blocks.forEach((b) => { if (b.to) put(b); });
    if (!host.isConnected) document.documentElement.append(host);
    paint();
  };

  const api = {
    /** Chosen in the menu. True: start (or go on); false: it only switched between the two texts. */
    begin(to) {
      const again = language === to && state !== 'stopped' && !note;
      if (again) { toggle(); return false; }
      if (language && language !== to) { // another language: from the original text
        shown = false; blocks.forEach(put); shown = true;
        blocks.forEach((b) => { b.to = null; b.asked = b.done = false; });
      }
      blocks.forEach((b) => { if (!b.done) b.asked = false; });
      language = to; state = 'busy'; note = '';
      collect();
      document.documentElement.append(host);
      paint();
      return true;
    },
    /** `answers`: [[number, [text of each piece] or null], …]. Returns {next: [[number, [[inline, text], …]], …]} or {stop: true}. */
    step(answers, size) {
      for (const [k, to] of answers) {
        const b = blocks[k];
        if (!b) continue;
        b.done = true;
        if (Array.isArray(to) && to.length === b.nodes.length && to.every((t) => typeof t === 'string')) { b.to = to; put(b); }
      }
      if (state === 'stopped') return { stop: true };
      let open = blocks.map((b, k) => [k, b]).filter(([, b]) => !b.asked);
      if (!open.length) { collect(); open = blocks.map((b, k) => [k, b]).filter(([, b]) => !b.asked); }
      if (!open.length) {
        if (blocks.every((b) => b.done)) { state = 'done'; if (!blocks.length) note = 'No text to translate here'; }
        paint();
        return { stop: true };
      }
      // Nearest to what is on screen, wherever that is by now.
      const far = ([, b]) => { const r = b.e.getBoundingClientRect(); return r.width + r.height === 0 ? 1e7 : r.bottom < 0 ? -r.bottom : Math.max(0, r.top - innerHeight); };
      const next = [];
      let sum = 0;
      for (const [k, b] of open.map((o) => [far(o), o]).sort((x, y) => x[0] - y[0] || x[1][0] - y[1][0]).map((o) => o[1])) {
        if (next.length && sum + b.size > size) break;
        b.asked = true; sum += b.size;
        next.push([k, b.nodes.map((x) => [x.inline, x.was.replace(/\s+/g, ' ')])]);
      }
      paint();
      return { next };
    },
    fail(message) {
      state = 'stopped'; note = message;
      if (!host.isConnected) document.documentElement.append(host);
      paint();
    },
  };
  Object.defineProperty(window, KEY, { value: api, configurable: true, enumerable: false });
})();
