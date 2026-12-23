// Translating a page in place (Q-09). Collects the page's text, nearest to what is on screen
// first, and puts each answer back as plain text: never as HTML. `step` hands out the next
// paragraphs and takes the ones that are done; `idle` waits for text that comes later. A small bar
// says how far it is.
(() => {
  const KEY = '__constellationsTranslate';
  if (window[KEY]) return;
  const SKIP = 'script, style, noscript, template, textarea, input, select, option, code, pre, kbd, samp, svg, math, canvas, iframe, object, [translate=no], .notranslate, [contenteditable]:not([contenteditable=false])';
  const INLINE = /^(inline|contents|ruby)/;
  // Moving these would restart or empty them.
  const STAYS = 'iframe, video, audio, object, embed, canvas, input, textarea, select';
  const MOST = 6000;
  const WORDS = /\p{L}/u;
  const blocks = [];
  const pieceOf = new WeakMap(); // text node -> its piece
  const again = new WeakMap(); // text node -> how often the page changed it afterwards
  const watched = new Set(); // the body and open shadow roots
  let language = '';
  let shown = true;
  let state = 'busy'; // busy, done, stopped
  let note = '';
  let run = 0;
  let fresh = false; // the page has text we have not seen
  let waiting = 0; // the number `idle` was given
  let timer = 0;

  const blockOf = (node) => {
    let e = node.parentElement;
    while (e && e.parentElement && INLINE.test(getComputedStyle(e).display)) e = e.parentElement;
    return e;
  };
  /** Which child of the block a text is in; 0 when it is the block's own. */
  const childOf = (b, node) => {
    let e = node;
    while (e && e.parentNode !== b.e) e = e.parentNode;
    if (!e || e === node) return 0;
    let i = b.children.indexOf(e);
    if (i < 0) i = b.children.push(e) - 1;
    return i + 1;
  };
  const watch = new MutationObserver((list) => {
    for (const m of list) {
      if (m.type === 'childList') { if (m.addedNodes.length) fresh = true; continue; }
      const x = pieceOf.get(m.target);
      if (!x) { fresh = true; continue; }
      if (m.target.data === x.was || m.target.data === x.now) continue;
      // The page wrote something new here. Not over and over: a clock is no text to translate.
      const times = (again.get(m.target) || 0) + 1;
      again.set(m.target, times);
      x.gone = true;
      if (times <= 5) { pieceOf.delete(m.target); fresh = true; }
    }
    if (fresh) wake(400);
  });

  const collect = () => {
    fresh = false;
    const roots = [document.body, ...watched].filter((r, i, all) => r && r.isConnected && all.indexOf(r) === i);
    for (let r = 0; r < roots.length; r += 1) {
      const root = roots[r];
      if (!watched.has(root)) { watched.add(root); watch.observe(root, { childList: true, characterData: true, subtree: true }); }
      if (root.closest?.(SKIP)) continue;
      let last = null;
      const add = (n, element) => {
        const data = n.data ?? n.textContent;
        const e = blockOf(n);
        if (!e) return;
        if (!last || last.e !== e || last.size + data.length > 1500) {
          if (!data.trim()) return;
          blocks.push(last = { e, pieces: [], children: [], size: 0, to: null, asked: false, done: false });
        }
        const x = { n: element ? null : n, was: data, now: data, child: 0 };
        // (A space in an element of its own is just a space.)
        if (data.trim()) x.child = childOf(last, n) || (element ? last.children.push(n) : 0);
        if (!element) pieceOf.set(n, x);
        last.pieces.push(x);
        last.size += data.length;
      };
      const walk = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
        acceptNode: (n) => {
          if (n.nodeType === 3) {
            if (pieceOf.has(n)) { last = null; return NodeFilter.FILTER_SKIP; }
            return n.data ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
          }
          if (n === host) return NodeFilter.FILTER_REJECT;
          if (n.shadowRoot && !roots.includes(n.shadowRoot)) roots.push(n.shadowRoot);
          if (n.matches(SKIP)) {
            // A bit of code inside a sentence: the translator reads it, the page keeps it.
            if (last && n.matches('code, kbd, samp, [translate=no], .notranslate') && n.textContent.trim() && n.textContent.length < 80
              && INLINE.test(getComputedStyle(n).display)) add(n, true);
            return NodeFilter.FILTER_REJECT;
          }
          if (n.localName === 'br') last = null;
          // A footnote's number, an arrow, a space: part of the sentence, but nothing to translate.
          // (A number is: 156.092 is 156,092 elsewhere.)
          else if (last && n.childElementCount < 6 && n.textContent && n.textContent.length < 40 && !WORDS.test(n.textContent)
            && (!/\d/.test(n.textContent) || /^\s*[[(].*[\])]\s*$/.test(n.textContent) || n.matches('sup, sub, sup *, sub *'))
            && !n.shadowRoot && INLINE.test(getComputedStyle(n).display)) { add(n, true); return NodeFilter.FILTER_REJECT; }
          return NodeFilter.FILTER_SKIP;
        },
      });
      while (blocks.length < MOST && walk.nextNode()) add(walk.currentNode, false);
    }
    // Without words there is nothing to do; and a space at the end is no part of the sentence.
    for (const b of blocks) {
      if (b.checked) continue;
      b.checked = true;
      while (b.pieces.length && !b.pieces.at(-1).was.trim()) b.pieces.pop();
      if (!b.pieces.some((x) => x.n && WORDS.test(x.was))) b.asked = b.done = b.empty = true;
      if (!b.empty) b.sentences = sentences(b);
      b.movable = b.children.length > 1 && b.children.every((c) => !c.matches(STAYS) && !c.querySelector(STAYS));
    }
  };

  /** Where a sentence does not end, whatever follows: dates ("30. Januar"), initials, short forms. */
  const GOES_ON = /(^|[\s(\[„“"'])(\d{1,3}|\p{Lu}|[IVX]+|bzw|ca|d\. ?h|z\. ?B|u\. ?a|i\. ?d\. ?R|Dr|Prof|St|Nr|Mr|Mrs|Ms|Jr|vs|Abb|Bd|Hl|Jh|sog|geb|gest|inkl|evtl|ggf|vgl|No|Art|cf|p\. ?ej|Sr|Sra|Mme|av|apr|feat|e\.g|i\.e)\.\s*$/u;
  /** And where one does end, though the browser doesn't say so: before a year ("errichtet. 2008 lebten"). */
  const ENDS = /\p{L}{4,}[.!?]["“”»)]*(?:\[[^\]\s]{1,5}\])*\s+(?=\d)/gu;
  const SHORT = /(^|\P{L})(Sept|Febr|Vers|Hausnr|Kapt|approx)\.\s*$/iu;
  let splitter = null;
  /** One sentence at a time is fastest, and one that goes wrong costs only itself. Each is a list
   *  of parts: a piece of the block (by number) and what this sentence has of it. */
  const sentences = (b) => {
    splitter ??= new Intl.Segmenter(undefined, { granularity: 'sentence' });
    const texts = b.pieces.map((x) => x.was.replace(/\s+/g, ' '));
    const all = texts.join('');
    const ends = [];
    let from = 0;
    const more = [...all.matchAll(ENDS)].map((m) => m.index + m[0].length).filter((end) => !SHORT.test(all.slice(0, end)));
    const maybe = new Set([...[...splitter.segment(all)].map((s) => s.index + s.segment.length), ...more]);
    for (const end of [...maybe].sort((x, y) => x - y)) {
      const next = all.slice(end, end + 1);
      if (end < all.length && (GOES_ON.test(all.slice(from, end)) || /\p{Ll}/u.test(next) || !WORDS.test(all.slice(from, end)))) continue;
      ends.push(end); from = end;
    }
    if (ends.length > 1 && !WORDS.test(all.slice(ends.at(-2)))) ends.splice(-2, 1);
    const out = [[]];
    let at = 0;
    texts.forEach((t, i) => {
      let rest = t;
      while (rest) {
        const end = ends[out.length - 1] ?? all.length;
        // What stays as it is stays in one piece.
        const part = b.pieces[i].n ? rest.slice(0, end - at) : rest;
        if (part) out.at(-1).push({ i, text: part });
        at += part.length; rest = rest.slice(part.length);
        while (at >= (ends[out.length - 1] ?? Infinity) && at < all.length) out.push([]);
      }
    });
    return out.filter((parts) => parts.length).map((parts) => ({ parts, to: null, got: !parts.some((x) => b.pieces[x.i].n && WORDS.test(x.text)) }));
  };
  /** The sentences' answers together: the new text of each piece, and the elements' order. */
  const join = (b) => {
    const texts = b.pieces.map(() => '');
    let order = [];
    b.sentences.forEach((s, k) => {
      const last = s.parts.length - 1;
      s.parts.forEach(({ i, text: own }, n) => {
        let t = s.to ? s.to.texts[n] : own;
        // The translation knows its own spaces; around the sentence, and around pieces that were
        // translated alone, the page's stay.
        if (s.to && (!s.to.whole || n === 0)) t = own.match(/^\s*/)[0] + t.trimStart();
        if (s.to && (!s.to.whole || n === last)) t = t.trimEnd() + own.match(/\s*$/)[0];
        // Chinese and Japanese have no space between sentences, others need one.
        if (n === last && k < b.sentences.length - 1 && /[。！？”」]$/.test(own) && /[.!?"”]$/.test(t)) t += ' ';
        texts[i] += t;
      });
      for (const c of (s.to && s.to.order) || s.parts.map((x) => b.pieces[x.i].child)) if (c && !order.includes(c)) order.push(c);
    });
    if (order.length !== b.children.length || order.every((c, i) => c === i + 1)) order = null;
    return { texts, order };
  };

  /** The block's elements in this order, in the places they are in now. */
  const place = (b, order) => {
    const now = b.children.filter((c) => c.parentNode === b.e);
    if (now.length !== b.children.length || now.some((c) => c.contains(document.activeElement))) return false;
    const inPage = [...now].sort((x, y) => (x.compareDocumentPosition(y) & 4 ? -1 : 1));
    if (inPage.every((c, i) => c === order[i])) return true;
    const marks = inPage.map((c) => { const m = document.createComment(''); c.replaceWith(m); return m; });
    marks.forEach((m, i) => m.replaceWith(order[i]));
    return true;
  };
  const put = (b) => {
    if (!b.to) return;
    // Words in the wrong places would say something else: then rather the text as it is.
    if (b.to.order && !place(b, shown ? b.to.order.map((i) => b.children[i - 1]) : b.children)) return;
    b.pieces.forEach((x, i) => {
      if (!x.n || x.gone || !x.n.isConnected) return;
      const next = shown ? b.to.texts[i] : x.was;
      // The page changed this text itself in the meantime: leave it.
      if (x.n.data !== x.was && x.n.data !== x.now) return;
      x.now = next;
      if (x.n.data !== next) x.n.data = next;
    });
  };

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
  const stop = button('Stop', () => { state = 'stopped'; note = ''; paint(); });
  const hide = button('✕', () => host.remove());
  hide.setAttribute('aria-label', 'Hide');
  bar.append(text, swap, stop, hide);
  root.append(bar);
  const paint = () => {
    const real = blocks.filter((b) => !b.empty);
    const done = real.filter((b) => b.done).length;
    text.textContent = note || (state === 'busy'
      ? `Translating to ${language}… ${real.length ? Math.round((done / real.length) * 100) : 0}%`
      : state === 'done' ? `Translated to ${language} on this computer` : 'Translation stopped');
    swap.textContent = shown ? 'Show original' : 'Show translation';
    swap.style.display = done ? '' : 'none';
    stop.style.display = state === 'busy' ? '' : 'none';
  };
  const show = () => { if (!host.isConnected) document.documentElement.append(host); };
  const toggle = () => {
    shown = !shown;
    blocks.forEach(put);
    show();
    paint();
    if (shown && fresh) wake(0);
  };
  const report = (answer) => {
    if (!waiting) return;
    clearTimeout(timer);
    const id = waiting;
    waiting = 0; timer = 0;
    console.debug(`__ody_agent__:${id}:${JSON.stringify(answer)}`);
  };
  /** New text: tell the browser once the page has settled a little. */
  const wake = (after) => {
    if (!waiting || !shown || timer === -1) return;
    clearTimeout(timer);
    const id = waiting;
    timer = -1;
    setTimeout(() => { timer = 0; if (waiting === id) report(shown && state === 'done'); }, after);
  };

  const api = {
    /** Chosen in the menu. What to translate, or null when it only switched between the two texts. */
    begin(to) {
      if (language === to && state !== 'stopped') { toggle(); return null; }
      if (language && language !== to) { // another language: from the original text
        shown = false; blocks.forEach(put); shown = true;
        blocks.forEach((b) => {
          if (b.empty) return;
          b.to = null; b.asked = b.done = false; b.sentences = sentences(b);
        });
      }
      if (!shown) toggle();
      blocks.forEach((b) => { if (!b.done) b.asked = false; });
      language = to; state = 'busy'; note = ''; run += 1; waiting = 0;
      collect();
      show();
      paint();
      const open = blocks.filter((b) => !b.asked);
      // Text for telling the language: from all over the page, longer paragraphs first.
      const sample = [...open].sort((x, y) => Math.min(y.size, 400) - Math.min(x.size, 400)).slice(0, 20)
        .map((b) => b.pieces.map((x) => x.was).join('').slice(0, 400)).join('\n').slice(0, 5000);
      return { run, sample, lang: document.documentElement.lang || '', size: open.reduce((sum, b) => sum + b.size, 0) };
    },
    /** Says something else than how far it is. False: stopped. */
    note(r, message) {
      if (r !== run || state !== 'busy') return false;
      note = message; paint();
      return true;
    },
    /** `answers`: [[block, sentence], {texts, order, whole} or null], …]. Returns
     *  {next: [[[block, sentence], [[child, text, stays], …], movable], …]} or {stop: true}. */
    step(r, answers, size) {
      if (r !== run) return { stop: true };
      for (const [[k, n], to] of answers) {
        const b = blocks[k];
        const s = b && b.sentences && b.sentences[n];
        if (!s || b.done) continue;
        s.got = true;
        if (to && to.texts.length === s.parts.length) s.to = to;
        if (!b.sentences.every((x) => x.got)) continue;
        b.done = true;
        if (b.sentences.some((x) => x.to)) { b.to = join(b); if (shown) put(b); }
      }
      if (state === 'stopped') return { stop: true };
      let open = blocks.map((b, k) => [k, b]).filter(([, b]) => !b.asked);
      if (!open.length && (fresh || !blocks.length)) { collect(); open = blocks.map((b, k) => [k, b]).filter(([, b]) => !b.asked); }
      if (!open.length) {
        if (blocks.every((b) => b.done)) { state = 'done'; note = blocks.some((b) => !b.empty) ? '' : 'No text to translate here'; }
        paint();
        return { stop: true };
      }
      // Nearest to what is on screen, wherever that is by now.
      const far = ([, b]) => { const q = b.e.getBoundingClientRect(); return q.width + q.height === 0 ? 1e7 : q.bottom < 0 ? -q.bottom : Math.max(0, q.top - innerHeight); };
      const next = [];
      let sum = 0;
      for (const [k, b] of open.map((o) => [far(o), o]).sort((x, y) => x[0] - y[0] || x[1][0] - y[1][0]).map((o) => o[1])) {
        if (next.length && sum + b.size > size) break;
        b.asked = true; sum += b.size;
        b.sentences.forEach((s, n) => {
          if (s.got) return;
          // An element that goes on in the next sentence can't move.
          const mine = new Set(s.parts.map((x) => b.pieces[x.i].child));
          const alone = !b.sentences.some((o) => o !== s && o.parts.some((x) => b.pieces[x.i].child && mine.has(b.pieces[x.i].child)));
          next.push([[k, n], s.parts.map((x) => [b.pieces[x.i].child, x.text, !b.pieces[x.i].n]), b.movable && alone]);
        });
      }
      paint();
      return { next, left: open.reduce((n, [, b]) => n + (b.asked ? 0 : b.size), 0) };
    },
    /** What was handed out and never came back can be asked for again. True: there is some. */
    missed(r) {
      if (r !== run || state === 'stopped') return false;
      const lost = blocks.filter((b) => b.asked && !b.done);
      lost.forEach((b) => { b.asked = false; });
      return lost.length > 0;
    },
    /** Reports true when there is new text to translate, false every now and then. */
    idle(r, id) {
      waiting = id; timer = 0;
      if (r !== run || state === 'stopped') { report('stop'); return; }
      timer = setTimeout(() => report(false), 15000);
      if (fresh) { clearTimeout(timer); timer = 0; wake(400); }
    },
    fail(r, message) {
      if (r !== run) return;
      state = 'stopped'; note = message;
      show();
      paint();
    },
  };
  Object.defineProperty(window, KEY, { value: api, configurable: true, enumerable: false });
})();
