// The reading view (Q-02): the article of the page on a quiet layer over it. Run again, or press
// Esc, to close. Nothing is loaded that the page has not loaded; the text is built anew from a
// few known elements, so no script, style or form of the page comes along.
(() => {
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
    .layer { position: absolute; inset: 0; overflow: auto; overscroll-behavior: contain; background: #0a0c0f; color: #e8ecef;
      font: 18px/1.7 'Familjen Grotesk', system-ui, sans-serif; outline: 0; color-scheme: dark; scrollbar-width: thin; scrollbar-color: #3a424a transparent; }
    .column { max-width: 680px; margin: 0 auto; padding: 72px 32px 160px; }
    h1 { font-size: 34px; line-height: 1.2; font-weight: 600; letter-spacing: -.5px; color: #f2f5f7; margin: 0 0 10px; }
    .from { font-size: 14px; color: #7d868f; margin: 0 0 36px; }
    h2, h3, h4 { color: #f2f5f7; font-weight: 600; line-height: 1.3; margin: 1.8em 0 .5em; font-size: 22px; }
    h3, h4 { font-size: 18px; }
    p, ul, ol, blockquote, pre, figure, table { margin: 0 0 1.1em; }
    a { color: inherit; text-decoration-color: #5b656f; text-underline-offset: 3px; }
    blockquote { margin-left: 0; padding-left: 18px; border-left: 2px solid #3a424a; color: #aeb7bf; }
    pre, code { font: 15px/1.6 ui-monospace, monospace; }
    pre { overflow: auto; padding: 14px 16px; border-radius: 10px; background: #13161a; }
    img { display: block; max-width: 100%; height: auto; border-radius: 10px; margin: 0 auto 1.1em; }
    figcaption, td, th { font-size: 14px; color: #aeb7bf; }
    td, th { text-align: left; padding: 6px 14px 6px 0; }
    hr { border: 0; border-top: 1px solid #3a424a; margin: 2em 0; }`);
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
  layer.append(column);
  root.append(layer);
  const keys = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
  const close = () => { host.remove(); window.removeEventListener('keydown', keys, true); delete window[KEY]; };
  Object.defineProperty(window, KEY, { value: close, configurable: true, enumerable: false });
  window.addEventListener('keydown', keys, true);
  document.documentElement.append(host);
  layer.focus();
})();
