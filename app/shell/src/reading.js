// The reading view (Q-02): the article of the page on a quiet layer over it. Run again, or press
// Esc, to close. Nothing is loaded that the page has not loaded; the text is built anew from a
// few known elements, so no script, style or form of the page comes along.
// Text size, a light version and reading aloud (Q-14): `look` is what you chose last, `keep` tells
// the browser what you choose now, `noVoice` says how to get a voice on this system.
((look, keep, noVoice) => {
  const KEY = '__constellationsReading';
  if (window[KEY]) { window[KEY](); return; }
  const length = (e) => [...e.querySelectorAll('p')].reduce((n, p) => n + p.textContent.trim().length, 0);
  const best = (list) => list.map((e) => [length(e), e]).sort((a, b) => b[0] - a[0])[0];
  const article = () => {
    const named = best([...document.querySelectorAll('article, main, [role=main], [itemprop=articleBody]')]);
    if (named && named[0] > 400) return named[1];
    // No such element: the parent whose own paragraphs hold the most text.
    const parents = new Map();
    for (const p of document.querySelectorAll('p')) {
      if (p.parentElement) parents.set(p.parentElement, (parents.get(p.parentElement) || 0) + p.textContent.trim().length);
    }
    const [e, n] = [...parents].sort((a, b) => b[1] - a[1])[0] || [];
    return n > 400 ? e : null;
  };
  const BLOCKS = new Set(['P', 'H2', 'H3', 'H4', 'UL', 'OL', 'LI', 'BLOCKQUOTE', 'PRE', 'FIGURE', 'FIGCAPTION', 'TABLE', 'THEAD', 'TBODY', 'TR', 'TD', 'TH', 'HR', 'BR']);
  const INLINE = new Set(['A', 'B', 'STRONG', 'I', 'EM', 'CODE', 'SUB', 'SUP', 'IMG']);
  const SKIP = 'script, style, noscript, template, nav, aside, footer, form, button, input, select, textarea, iframe, object, embed, svg, canvas, video, audio, dialog, [hidden], [aria-hidden=true], [role=navigation], [role=complementary], [role=dialog]';
  const web = (address, data) => {
    try {
      const u = new URL(address, document.baseURI);
      return /^https?:$/.test(u.protocol) || (data && /^data:image\//.test(u.href)) ? u.href : null;
    } catch { return null; }
  };
  let title = null;   // shown at the top, so not again in the text
  const copy = (from, to, depth) => {
    for (const n of from.childNodes) {
      if (n.nodeType === Node.TEXT_NODE) { to.append(n.data); continue; }
      if (n.nodeType !== Node.ELEMENT_NODE || depth > 60 || n === title || n.matches(SKIP)) continue;
      if (n.tagName === 'IMG') {
        const src = web(n.currentSrc || n.src, true);
        if (!src || (n.naturalWidth && n.naturalWidth < 80)) continue;
        const img = document.createElement('img');
        img.src = src; img.alt = n.alt || '';
        to.append(img);
        continue;
      }
      if (!BLOCKS.has(n.tagName) && !INLINE.has(n.tagName)) { copy(n, to, depth + 1); continue; }
      const e = document.createElement(n.tagName);
      if (n.tagName === 'A') {
        const href = web(n.getAttribute('href') || '');
        if (href) e.href = href;
      }
      copy(n, e, depth + 1);
      if (e.textContent.trim() || e.querySelector('img') || /^(HR|BR)$/.test(e.tagName)) to.append(e);
    }
  };

  const host = document.createElement('div');
  const root = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();   // allowed where the page's own rules forbid <style>
  sheet.replaceSync(`
    :host { all: initial; position: fixed; inset: 0; z-index: 2147483647; }
    .layer { position: absolute; inset: 0; overflow: auto; overscroll-behavior: contain; background: var(--paper); color: var(--text);
      font: calc(18px * var(--k))/1.7 'Familjen Grotesk', system-ui, sans-serif; outline: 0; scrollbar-width: thin; scrollbar-color: var(--line) transparent;
      color-scheme: dark; --paper: #0a0c0f; --text: #e8ecef; --strong: #f2f5f7; --soft: #aeb7bf; --faint: #7d868f; --line: #3a424a; --under: #5b656f; --raised: #13161a; }
    .layer.light { color-scheme: light; --paper: #f4f3ef; --text: #22272c; --strong: #14181c; --soft: #4b545c; --faint: #636b73; --line: #c9c9c3; --under: #9a9f9f; --raised: #e9e8e2; }
    .tools { position: fixed; top: 18px; right: 26px; display: flex; gap: 2px; padding: 4px; border-radius: 17px; background: var(--raised); font-size: 13px; line-height: 1.4; transition: opacity .16s ease-out; }
    .tools.away:not(:focus-within) { opacity: 0; pointer-events: none; }
    @media (prefers-reduced-motion: reduce) { .tools { transition: none; } }
    .tools button { all: unset; box-sizing: border-box; cursor: pointer; min-width: 30px; padding: 4px 10px; border-radius: 13px; text-align: center; color: var(--soft); white-space: nowrap; }
    .tools button:hover, .tools button:focus-visible { background: var(--paper); color: var(--strong); }
    .tools button:disabled { opacity: .4; cursor: default; background: none; }
    .say { position: fixed; top: 60px; right: 26px; max-width: 300px; font-size: 13px; line-height: 1.5; color: var(--soft); background: var(--raised); padding: 10px 14px; border-radius: 12px; }
    .say:empty { display: none; }
    .now { background: var(--raised); box-shadow: 0 0 0 8px var(--raised); border-radius: 4px; }
    .column { max-width: calc(680px * var(--k)); margin: 0 auto; padding: 72px 32px 160px; }
    h1 { font-size: calc(34px * var(--k)); line-height: 1.2; font-weight: 600; letter-spacing: -.5px; color: var(--strong); margin: 0 0 10px; }
    .from { font-size: 14px; color: var(--faint); margin: 0 0 36px; }
    h2, h3, h4 { color: var(--strong); font-weight: 600; line-height: 1.3; margin: 1.8em 0 .5em; font-size: calc(22px * var(--k)); }
    h3, h4 { font-size: calc(18px * var(--k)); }
    p, ul, ol, blockquote, pre, figure, table { margin: 0 0 1.1em; }
    a { color: inherit; text-decoration-color: var(--under); text-underline-offset: 3px; }
    blockquote { margin-left: 0; padding-left: 18px; border-left: 2px solid var(--line); color: var(--soft); }
    pre, code { font: calc(15px * var(--k))/1.6 ui-monospace, monospace; }
    pre { overflow: auto; padding: 14px 16px; border-radius: 10px; background: var(--raised); }
    img { display: block; max-width: 100%; height: auto; border-radius: 10px; margin: 0 auto 1.1em; }
    figcaption, td, th { font-size: calc(14px * var(--k)); color: var(--soft); }
    td, th { text-align: left; padding: 6px 14px 6px 0; }
    hr { border: 0; border-top: 1px solid var(--line); margin: 2em 0; }`);
  root.adoptedStyleSheets = [sheet];
  const layer = document.createElement('div');
  layer.className = 'layer';
  layer.tabIndex = -1;
  layer.setAttribute('role', 'document');
  layer.setAttribute('aria-label', 'Reading view');
  const column = document.createElement('div');
  column.className = 'column';
  const source = article();
  const add = (tag, text, name) => { const e = document.createElement(tag); e.textContent = text; if (name) e.className = name; column.append(e); };
  if (source) {
    title = source.querySelector('h1') || document.querySelector('h1');
    add('h1', (title && title.textContent.trim()) || document.title);
    const words = source.textContent.trim().split(/\s+/).length;
    add('p', `${location.hostname}  ·  ${Math.max(1, Math.round(words / 230))} min`, 'from');
    copy(source, column, 0);
  } else {
    add('h1', 'Nothing to read here');
    add('p', 'This page has no article. Press Esc to go back.', 'from');
  }

  // The buttons. The page can't press them: only real clicks count.
  const SIZES = [16, 18, 20, 23, 26, 30];
  const tools = document.createElement('div');
  tools.className = 'tools';
  tools.setAttribute('role', 'toolbar');
  tools.setAttribute('aria-label', 'Reading view');
  const say = document.createElement('div');
  say.className = 'say';
  say.setAttribute('role', 'status');
  const button = (label, name, act) => {
    const b = document.createElement('button');
    b.type = 'button'; b.textContent = label;
    if (name) { b.setAttribute('aria-label', name); b.title = name; }
    b.addEventListener('click', (e) => { if (e.isTrusted) act(); });
    tools.append(b);
    return b;
  };
  const paint = () => {
    layer.style.setProperty('--k', SIZES[look.size] / 18);
    layer.classList.toggle('light', look.light);
    smaller.disabled = look.size === 0;
    larger.disabled = look.size === SIZES.length - 1;
    shade.textContent = look.light ? 'Dark' : 'Light';
  };
  const change = (to) => {
    // What you were reading stays where it is while the text grows or shrinks.
    const at = [...column.children].find((e) => e.getBoundingClientRect().bottom > 0);
    const was = at && at.getBoundingClientRect().top;
    Object.assign(look, to);
    paint();
    if (at && layer.scrollTop > 0) { layer.scrollTop += at.getBoundingClientRect().top - was; last = layer.scrollTop; }
    keep(look);
  };
  const smaller = button('A−', 'Smaller text', () => change({ size: Math.max(0, look.size - 1) }));
  const larger = button('A+', 'Larger text', () => change({ size: Math.min(SIZES.length - 1, look.size + 1) }));
  const shade = button('', '', () => change({ light: !look.light }));

  // Reading aloud, with a voice of this computer only: an online voice would be sent the text.
  const voices = window.speechSynthesis;
  let turn = 0;       // counts starts and stops, so an old one that ends late changes nothing
  let marked = null;
  const mark = (e) => { marked?.classList.remove('now'); marked = e; e?.classList.add('now'); };
  const hush = () => { turn += 1; voices?.cancel(); mark(null); aloud.textContent = 'Read aloud'; };
  const parts = () => {
    const out = [];
    const walk = document.createTreeWalker(column, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const n = walk.currentNode;
      if (n.parentElement.closest('pre, .from')) continue;
      const e = n.parentElement.closest('h1, h2, h3, h4, p, li, blockquote, figcaption, td, th') || column;
      const last = out[out.length - 1];
      if (last && last.e === e) last.text += n.data; else out.push({ e, text: n.data });
    }
    return out.filter((p) => /[\p{L}\p{N}]/u.test(p.text));
  };
  const local = async () => {
    for (let i = 0; voices && i < 10; i += 1) {
      const list = voices.getVoices().filter((v) => v.localService);
      if (list.length) return list;
      await new Promise((go) => { setTimeout(go, 200); });
    }
    return [];
  };
  const read = async () => {
    say.textContent = '';
    if (aloud.textContent !== 'Read aloud') { hush(); return; }
    const mine = turn += 1;
    aloud.textContent = 'Stop reading';
    const list = await local();
    if (mine !== turn) return;
    if (!list.length) { hush(); say.textContent = noVoice; return; }
    const language = (document.documentElement.lang || navigator.language).toLowerCase();
    const speaks = (v) => v.lang.toLowerCase().replace('_', '-');
    const fits = list.filter((v) => speaks(v).split('-')[0] === language.split('-')[0]);
    const voice = fits.find((v) => speaks(v) === language) || fits.find((v) => v.default) || fits[0] || list.find((v) => v.default) || list[0];
    // From what is on screen on.
    const all = parts();
    const first = all.findIndex((p) => p.e !== column && p.e.getBoundingClientRect().bottom > 40);
    const next = (i) => {
      if (mine !== turn) return;
      if (i >= all.length) { hush(); return; }
      const { e, text } = all[i];
      const u = new SpeechSynthesisUtterance(text.replace(/\s+/g, ' ').trim());
      u.voice = voice; u.lang = voice.lang;
      u.onend = () => next(i + 1);
      u.onerror = () => { if (mine === turn) { hush(); say.textContent = 'The voice stopped working.'; } };
      if (e !== column) {
        // Follow along, unless you scrolled somewhere else.
        const was = marked && marked.getBoundingClientRect();
        const following = !was || (was.bottom > 0 && was.top < innerHeight);
        mark(e);
        const r = e.getBoundingClientRect();
        if (following && (r.top < 60 || r.bottom > innerHeight - 60)) layer.scrollTop += r.top - 90;
      } else mark(null);
      voices.speak(u);
    };
    next(Math.max(0, first));
  };
  const aloud = button('Read aloud', '', read);
  if (!source) aloud.style.display = 'none';
  button('✕', 'Close', () => close());
  paint();
  // Out of the way of the text while you scroll down; back when you scroll up or go to the top.
  let last = 0;
  layer.addEventListener('scroll', () => {
    const top = layer.scrollTop;
    if (Math.abs(top - last) > 4) tools.classList.toggle('away', top > last && top > 40 && !marked);
    last = top;
  }, { passive: true });
  layer.addEventListener('pointermove', (e) => { if (e.clientY < 80) tools.classList.remove('away'); });
  layer.append(column, tools, say);
  root.append(layer);
  const keys = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
  // The page's own scroll bar is not shown next to ours.
  const page = document.documentElement.style;
  const before = [page.getPropertyValue('overflow'), page.getPropertyPriority('overflow')];
  page.setProperty('overflow', 'hidden', 'important');
  const close = () => { hush(); page.setProperty('overflow', ...before); host.remove(); window.removeEventListener('keydown', keys, true); delete window[KEY]; };
  Object.defineProperty(window, KEY, { value: close, configurable: true, enumerable: false });
  window.addEventListener('keydown', keys, true);
  document.documentElement.append(host);
  layer.focus();
})
