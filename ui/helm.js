// Helm: floating bottom command bar (DESIGN.md §7).
// Handles address display, input classification, navigation, back/forward/reload, and keyboard flow.

import { STAR_PATH, placeSign } from './rail.js';
import { renderMarkdown } from './markdown.js';
import { answerFor } from './calc.js';
import { copyText } from './chat.js';

const SVG = 'http://www.w3.org/2000/svg';

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function svg(tag, attrs) {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}

function ico(d, size = 18, extra = null) {
  const s = svg('svg', {
    width: size, height: size, viewBox: '0 0 24 24', fill: 'none',
    stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linecap': 'round',
    'stroke-linejoin': 'round', 'aria-hidden': 'true',
  });
  if (d) s.append(svg('path', { d }));
  if (extra) {
    for (const child of extra) s.append(child);
  }
  return s;
}

/** Classify typed input into a URL or search query (EDGE_CASES.md §3). */
// The search engine from Settings > General (set by the shell on every render).
const SEARCH_URLS = {
  DuckDuckGo: 'https://duckduckgo.com/?q=',
  Google: 'https://www.google.com/search?q=',
  Brave: 'https://search.brave.com/search?q=',
  Bing: 'https://www.bing.com/search?q=',
  Startpage: 'https://www.startpage.com/do/search?q=',
  Ecosia: 'https://www.ecosia.org/search?q=',
};
let searchEngine = 'DuckDuckGo';
let customSearch = null; // URL template with %s or {query}, only when Custom is chosen and valid
/** Takes the whole settings object (engine name and custom engine). */
let lastHelmKind = null;

export function setSearchEngine(settings) {
  const name = settings && settings.searchEngine;
  customSearch = null;
  if (name === 'Custom') {
    const u = settings.customEngine && settings.customEngine.url;
    if (typeof u === 'string' && /^https?:\/\//i.test(u) && (u.includes('%s') || u.includes('{query}'))) {
      customSearch = u;
      return;
    }
  }
  searchEngine = SEARCH_URLS[name] ? name : 'DuckDuckGo';
}
function searchUrlFor(q) {
  const enc = encodeURIComponent(q);
  if (customSearch) return customSearch.split('%s').join(enc).split('{query}').join(enc);
  return `${SEARCH_URLS[searchEngine]}${enc}`;
}

/**
 * What to look for among the files of this computer (S-02), if the text begins with a colon; null
 * for everything else. Such text must never reach a website, a search engine or the AI, also when
 * there is no file search, so everything that sends typed text on asks here first. Linux only.
 */
export function fileQuery(raw) {
  if (!/Linux/.test(navigator.userAgent)) return null;
  const text = String(raw || '').replace(/[\r\n]+/g, ' ').trim();
  return /^[:：]/.test(text) ? text.slice(1).trim() : null;
}

export function classifyInput(raw) {
  const trimmed = (raw || '').trim().replace(/[\r\n]+/g, ' ');
  if (!trimmed) return null;
  if (fileQuery(trimmed) !== null) return { kind: 'files' };

  // Block dangerous schemes
  const lower = trimmed.toLowerCase();
  if (lower.startsWith('javascript:')) {
    return { kind: 'blocked', reason: 'javascript: URLs are not executed' };
  }
  if (lower.startsWith('data:')) {
    return { kind: 'blocked', reason: 'Top-level data: navigation is blocked' };
  }

  // Internal schemes
  if (lower.startsWith('constellations://')) {
    const page = lower.slice('constellations://'.length).split('/')[0];
    if (page === 'settings' || page === 'history') {
      return { kind: 'internal', page, url: `constellations://${page}` };
    }
    return { kind: 'internal-404', page, url: trimmed };
  }
  if (lower.startsWith('chrome://') || lower.startsWith('devtools://')) {
    return { kind: 'blocked', reason: 'Internal browser URLs are mapped or blocked' };
  }

  // Windows drive path: C:\... -> file:///
  if (/^[a-zA-Z]:[/\\]/.test(trimmed)) {
    const norm = trimmed.replace(/\\/g, '/');
    return { kind: 'url', url: `file:///${encodeURI(norm)}` };
  }

  // Linux: an absolute path is a file. Each part is encoded, so `#` and `?` stay in the name.
  if (/Linux/.test(navigator.userAgent) && /^\/(?!\/)/.test(trimmed)) {
    return { kind: 'url', url: `file://${trimmed.split('/').map(encodeURIComponent).join('/')}` };
  }

  // file:/// URLs
  if (lower.startsWith('file:///')) {
    return { kind: 'url', url: trimmed };
  }

  // Standard web schemes
  if (lower.startsWith('http://') || lower.startsWith('https://')) {
    return { kind: 'url', url: trimmed };
  }

  // Localhost or IP addresses
  if (/^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(\/.*)?$/i.test(trimmed)) {
    return { kind: 'url', url: `http://${trimmed}` };
  }

  // Intranet hostnames (e.g., router.local, nas) or domains with dots and no spaces
  if (!/\s/.test(trimmed)) {
    if (/\.(local|lan|home|corp)(:\d+)?(\/.*)?$/i.test(trimmed)) {
      return { kind: 'url', url: `http://${trimmed}` };
    }
    if (/^[a-zA-Z0-9-]+(\.[a-zA-Z0-9-]+)+(:[0-9]+)?(\/.*)?$/.test(trimmed)) {
      return { kind: 'url', url: `https://${trimmed}` };
    }
  }

  // Search query fallback
  return { kind: 'search', query: trimmed, url: searchUrlFor(trimmed) };
}

let onSuggestions = null;
/** History matches for what is typed in the address bar (sent by the shell). */
export function helmSuggestions(query, items) {
  if (onSuggestions) onSuggestions(query, items);
}

let onFiles = null;
/** Files for what is typed after a colon (sent by the shell). */
export function helmFiles(msg) {
  onFiles?.(msg);
}

/** Write `text` into the address bar as if it had been typed. */
function typeInHelm(text) {
  window._focusHelm?.();
  const input = document.querySelector('.helm-input');
  if (!input) return;
  input.value = text;
  input.setSelectionRange(text.length, text.length);
  input.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText' }));
}

// Exchange rates (Q-53): asked for when a currency is typed, and kept as long as Rust keeps them.
let rates = null;
let ratesAt = 0;
let ratesAsked = 0;
let onRates = null;
export function helmRates(msg) {
  rates = { sets: msg.sets || [] };
  // Without internet it is worth another try soon.
  ratesAt = rates.sets.length ? Date.now() : Date.now() - RATES_FRESH + 5000;
  ratesAsked = 0;
  onRates?.();
}
const RATES_FRESH = 3600e3;
const LAP = 1400; // --lap in tokens.css

/** Loading (Q-54): a light runs around the Helm and closes the circle when the page is there. */
export function paintLoading(loading) {
  const h = document.querySelector('.helm');
  if (!h) return;
  const was = h.classList.contains('is-loading');
  if (was && !loading) {
    // The circle closes from where the light is now.
    const ring = h.querySelector('.helm-load rect');
    if (ring) h.style.setProperty('--load-at', getComputedStyle(ring).strokeDashoffset);
    h.classList.add('load-done');
    setTimeout(() => h.classList.remove('load-done'), 700);
  }
  if (loading) h.classList.remove('load-done');
  h.classList.toggle('is-loading', loading);
}

/** Render the Helm toolbar. */
export function renderHelm(state, handlers = {}) {
  const {
    onBack,
    onForward,
    onReload,
    onNavigate,
    onOpenDownloads,
    onSuggest,
    onShowTab,
  } = handlers;

  const h = el('div', 'helm');
  // Switching between the address bar and asking the assistant animates (not in the design boards).
  const live = !document.documentElement.classList.contains('fixture');
  if (live && lastHelmKind !== null && lastHelmKind !== state.kind) {
    if (state.kind === 'asking') h.classList.add('mode-in');
    else if (lastHelmKind === 'asking') h.classList.add('mode-back');
  }
  lastHelmKind = state.kind;
  h.setAttribute('role', 'toolbar');
  h.setAttribute('aria-label', 'Helm');
  if (live) {
    const ring = svg('svg', { class: 'helm-load', 'aria-hidden': 'true' });
    ring.append(svg('rect', { pathLength: 100 }));
    // Drawn again while loading (the address changes then), the light goes on where it was.
    ring.style.setProperty('--phase', `-${Math.round(performance.now()) % LAP}ms`);
    h.append(ring);
    const read = svg('svg', { class: 'helm-read', 'aria-hidden': 'true' });
    read.append(svg('rect', { pathLength: 100 }));
    h.append(read);
  }

  if (state.kind === 'asking') {
    // Asking mode (HelmAnswer board, DESIGN.md §7)
    h.style.padding = '0 8px 0 18px';
    h.style.gap = '12px';

    const starIcon = svg('svg', {
      width: 16, height: 16, viewBox: '0 0 24 24', 'aria-hidden': 'true',
    });
    starIcon.append(svg('path', { d: STAR_PATH, fill: 'var(--accent)' }));
    starIcon.classList.add('mode-star');
    h.append(starIcon);
    if (live) {
      const chip = el('button', 'mode-chip', 'Ask');
      chip.title = 'Back to the address bar (Esc)';
      chip.setAttribute('aria-label', 'Back to the address bar');
      chip.addEventListener('click', () => handlers.onToggleAsk?.());
      chip.style.cssText = 'border:0;font-family:inherit;cursor:pointer;font-size:12px;font-weight:500;color:var(--accent);background:var(--w-field);padding:3px 9px;border-radius:var(--r-chip);';
      h.append(chip);
    }

    const questionBox = el('div');
    questionBox.style.cssText = 'flex:1;font-size:15px;color:var(--text);display:flex;align-items:center;white-space:nowrap;overflow:hidden;';
    const qInput = el('input');
    qInput.type = 'text';
    qInput.value = state.question || '';
    qInput.placeholder = 'Ask a question...';
    qInput.style.cssText = 'width:100%;border:0;outline:0;background:transparent;color:var(--text);font:inherit;font-size:15px;padding:0;caret-color:var(--accent);';
    questionBox.append(qInput);
    h.append(questionBox);

    setTimeout(() => qInput.focus(), 0);

    const enterLabel = el('span', null, 'Enter');
    enterLabel.style.cssText = 'font-size:12px;color:var(--text-muted);';
    h.append(enterLabel);

    const askBtn = el('button');
    askBtn.setAttribute('aria-label', 'Ask');
    askBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:36px;height:36px;border-radius:18px;background:var(--accent);color:var(--on-accent);display:flex;align-items:center;justify-content:center;';
    const askIco = svg('svg', {
      width: 18, height: 18, viewBox: '0 0 24 24', fill: 'none',
      stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round',
      'stroke-linejoin': 'round', 'aria-hidden': 'true',
    });
    askIco.append(svg('path', { d: 'M12 19V6m0 0l-5 5m5-5l5 5' }));
    askBtn.append(askIco);
    h.append(askBtn);

    const ask = () => {
      const q = qInput.value.trim();
      if (!q || !handlers.onAsk) return;
      // Files are looked for in the address bar; the assistant never hears of it.
      if (fileQuery(q) !== null) { handlers.onToggleAsk?.(); typeInHelm(q); return; }
      qInput.value = '';
      handlers.onAsk(q);
    };
    qInput.addEventListener('keydown', (e) => {
      if (e.isComposing) return; // IME active
      if (e.key === 'Enter') {
        ask();
      } else if (e.key === 'Escape') {
        handlers.onToggleAsk?.();
      }
    });

    askBtn.addEventListener('click', ask);

    return h;
  }

  // Standard frame: Back, Forward, Address field, Reload, Download ring, Spacer, Assistant
  const backBtn = el('button', 'helm-btn helm-nav');
  backBtn.setAttribute('aria-label', 'Back');
  backBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:32px;height:32px;border-radius:16px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
  backBtn.append(ico('M15 6l-6 6 6 6', 18));
  backBtn.addEventListener('click', () => onBack?.());
  h.append(backBtn);

  const fwdBtn = el('button', 'helm-btn helm-nav');
  fwdBtn.setAttribute('aria-label', 'Forward');
  fwdBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:32px;height:32px;border-radius:16px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
  fwdBtn.append(ico('M9 6l6 6-6 6', 18));
  fwdBtn.addEventListener('click', () => onForward?.());
  h.append(fwdBtn);

  // Address area
  const addressBox = el('div', 'helm-address');
  addressBox.style.cssText = 'flex:1;display:flex;align-items:center;gap:10px;padding:0 12px;font-size:15px;white-space:nowrap;overflow:hidden;cursor:text;';

  // Input for typing
  const inputEl = el('input');
  inputEl.type = 'text';
  inputEl.className = 'helm-input';
  inputEl.dataset.page = state.address ? (state.address.url || state.address.name || state.address.host || '') : '';
  inputEl.style.cssText = 'display:none;width:100%;height:100%;border:0;outline:0;background:transparent;color:var(--text);font:inherit;font-size:15px;padding:0;';
  inputEl.setAttribute('aria-label', 'Address or search');

  // Display container
  const displayBox = el('div', 'helm-display');
  displayBox.style.cssText = 'display:contents;';

  if (state.kind === 'empty') {
    const placeholder = el('span', null, 'Ask or enter an address');
    placeholder.style.color = 'var(--text-muted)';
    displayBox.append(placeholder);
  } else if (state.kind === 'address' && state.address.kind === 'web') {
    const lockIcon = svg('svg', {
      width: 14, height: 14, viewBox: '0 0 24 24', fill: 'none',
      stroke: 'var(--text-muted)', 'stroke-width': '1.6', 'stroke-linecap': 'round',
      'stroke-linejoin': 'round', 'aria-hidden': 'true',
    });
    lockIcon.append(
      svg('rect', { x: 5, y: 11, width: 14, height: 9, rx: 2 }),
      svg('path', { d: 'M8 11V8a4 4 0 0 1 8 0v3' }),
    );
    const addrSpan = el('span');
    const hostSpan = el('span', null, state.address.host);
    hostSpan.style.color = 'var(--text)';
    const pathSpan = el('span', null, state.address.path || '');
    pathSpan.style.color = 'var(--text-muted)';
    addrSpan.append(hostSpan, pathSpan);
    displayBox.append(lockIcon);
    if (state.bookmarked) {
      const mark = svg('svg', { class: 'helm-bookmarked', width: 12, height: 12, viewBox: '0 0 24 24', fill: 'var(--accent)', role: 'img', 'aria-label': 'Bookmarked' });
      mark.append(svg('path', { d: 'M12 2l2.6 7.4L22 12l-7.4 2.6L12 22l-2.6-7.4L2 12l7.4-2.6z' }));
      mark.style.flex = 'none';
      displayBox.append(mark);
    }
    if (state.located) {
      const sign = placeSign(14, '');
      sign.removeAttribute('aria-hidden');
      sign.setAttribute('role', 'img');
      sign.setAttribute('aria-label', 'This page gets your location');
      displayBox.append(sign);
    }
    displayBox.append(addrSpan);
  } else if (state.kind === 'address' && state.address.kind === 'internal') {
    const schemeSpan = el('span', null, 'constellations://');
    schemeSpan.style.color = 'var(--text-muted)';
    const nameSpan = el('span', null, state.address.name);
    displayBox.append(schemeSpan, nameSpan);
  }

  addressBox.append(displayBox, inputEl);

  // Focus and typing flow
  function activateInput() {
    displayBox.style.display = 'none';
    inputEl.style.display = 'block';
    if (state.kind === 'address') {
      const full = state.address.kind === 'web'
        ? (state.address.url || `${state.address.host}${state.address.path || ''}`) // whole, so a copy of it works
        : `constellations://${state.address.name}`;
      inputEl.value = full;
    } else {
      inputEl.value = '';
    }
    inputEl.focus();
    inputEl.select();
  }

  function deactivateInput() {
    inputEl.style.display = 'none';
    displayBox.style.display = 'contents';
    closeSuggest();
  }

  // Suggestions from history: finish what you type in place (selected, so typing on replaces it),
  // and a short list above the bar. Up/Down pick, Tab or Right accept the finished text.
  const plainUrl = (u) => String(u).replace(/^https?:\/\//, '').replace(/^www\./, '').replace(/\/$/, '');
  const sugBox = el('div', 'helm-suggest');
  sugBox.setAttribute('role', 'listbox');
  sugBox.style.cssText = 'position:absolute;left:0;right:0;bottom:calc(100% + 8px);background:var(--surface);border-radius:var(--r-popover);box-shadow:var(--shadow-popover);padding:6px;z-index:101;display:flex;flex-direction:column;gap:1px;';
  let sugItems = [];
  let sugSel = -1;
  let typed = '';
  let found = []; // pages that match, as the shell sent them
  let noInline = false; // after Backspace the finished text must not come back
  function closeSuggest() {
    found = [];
    sugItems = [];
    sugSel = -1;
    if (sugBox.parentNode) sugBox.remove();
  }
  function paintSuggest() {
    sugBox.replaceChildren();
    if (!sugItems.length) { closeSuggest(); return; }
    sugItems.forEach((it, i) => {
      if (it.answer) { sugBox.append(answerRow(it.answer, i === sugSel)); return; }
      if (it.ask) { sugBox.append(askRow(i === sugSel)); return; }
      if (it.file || it.note) { sugBox.append(it.file ? fileRow(it, i === sugSel) : noteRow(it.note)); return; }
      const row = el('div', 'helm-suggest-row');
      row.setAttribute('role', 'option');
      row.style.cssText = `display:flex;gap:10px;align-items:baseline;padding:7px 12px;border-radius:var(--r-row);cursor:pointer;font-size:14px;white-space:nowrap;overflow:hidden;${i === sugSel ? 'background:var(--w-field);' : ''}`;
      const t = el('span', null, it.title || plainUrl(it.url));
      t.style.cssText = 'color:var(--text);overflow:hidden;text-overflow:ellipsis;flex:0 1 auto;min-width:0;';
      const u = el('span', null, `${it.tab != null ? 'Open tab  ·  ' : it.bookmark ? 'Bookmark  ·  ' : ''}${plainUrl(it.url)}`);
      u.style.cssText = 'color:var(--text-muted);font-size:12.5px;overflow:hidden;text-overflow:ellipsis;flex:1 1 0;min-width:0;';
      row.append(t, u);
      row.addEventListener('mousedown', (e) => {
        e.preventDefault();
        if (it.tab != null) onShowTab?.(it.tab);
        else {
          const c = classifyInput(it.url);
          if (c && onNavigate) onNavigate(c);
        }
        deactivateInput();
      });
      sugBox.append(row);
    });
    if (!sugBox.parentNode) h.append(sugBox);
  }
  /** Asking the AI with what is typed. However long that is, the word stays. */
  function askRow(selected) {
    const row = el('div', 'helm-suggest-row helm-ask');
    row.setAttribute('role', 'option');
    row.setAttribute('aria-label', `Ask: ${typed.trim()}`);
    row.style.cssText = `display:flex;gap:10px;align-items:center;padding:7px 12px;border-radius:var(--r-row);cursor:pointer;font-size:14px;white-space:nowrap;overflow:hidden;${selected ? 'background:var(--w-field);' : ''}`;
    const star = svg('svg', { width: 14, height: 14, viewBox: '0 0 24 24', 'aria-hidden': 'true' });
    star.append(svg('path', { d: STAR_PATH, fill: 'var(--accent)' }));
    star.style.flex = 'none';
    const what = el('span', null, typed.trim());
    what.style.cssText = 'color:var(--text);overflow:hidden;text-overflow:ellipsis;flex:1 1 0;min-width:0;';
    const word = el('span', null, 'Ask');
    word.style.cssText = 'color:var(--accent);font-size:12.5px;flex:none;';
    row.append(star, what, word);
    row.addEventListener('mousedown', (e) => { e.preventDefault(); askTyped(); });
    return row;
  }
  function askTyped() {
    const q = typed.trim();
    deactivateInput();
    handlers.onAsk?.(q);
  }
  /** A file (S-02): choosing it opens it; the words at the end show it in the file manager. */
  function fileRow(it, selected) {
    const { name, folder, kind } = it.file;
    const row = el('div', 'helm-suggest-row helm-file');
    row.setAttribute('role', 'option');
    row.setAttribute('aria-selected', String(selected));
    row.title = `${folder === '/' ? '' : folder}/${name}`;
    row.style.cssText = `display:flex;gap:10px;align-items:baseline;padding:7px 12px;border-radius:var(--r-row);cursor:pointer;font-size:14px;white-space:nowrap;overflow:hidden;${selected ? 'background:var(--w-field);' : ''}`;
    const t = el('span', null, name);
    t.style.cssText = 'color:var(--text);overflow:hidden;text-overflow:ellipsis;flex:0 1 auto;min-width:0;max-width:65%;';
    const f = el('span', null, `${kind ? `${kind}  ·  ` : ''}${folder}`);
    f.style.cssText = 'color:var(--text-muted);font-size:12.5px;overflow:hidden;text-overflow:ellipsis;flex:1 1 0;min-width:0;';
    row.append(t, f);
    if (selected) {
      const show = el('span', 'helm-file-show', 'Show in folder');
      show.title = 'Ctrl+Enter';
      show.style.cssText = 'color:var(--accent);font-size:12.5px;';
      show.addEventListener('mousedown', (e) => {
        e.preventDefault();
        e.stopPropagation();
        chooseFile(it, true);
      });
      row.append(show);
    }
    row.addEventListener('mousedown', (e) => {
      e.preventDefault();
      chooseFile(it, false);
    });
    return row;
  }
  function noteRow(text) {
    const row = el('div', 'helm-suggest-row helm-note', text);
    row.setAttribute('role', 'status');
    row.style.cssText = 'padding:7px 12px;font-size:12.5px;color:var(--text-muted);';
    row.addEventListener('mousedown', (e) => e.preventDefault());
    return row;
  }
  function chooseFile(it, folder) {
    window.odysseyBridge?.(JSON.stringify({ type: 'open-found', list: it.list, row: it.row, folder }));
    deactivateInput();
  }
  /** Something beginning with a colon was typed. */
  function lookForFiles(query) {
    found = [];
    if (query) {
      // The rows on screen belong to older text: they stay to be seen, but Enter waits.
      sugItems = sugItems.filter((it) => it.file || it.note);
      window.odysseyBridge?.(JSON.stringify({ type: 'search-files', query }));
    } else {
      sugSel = -1;
      sugItems = [{ note: 'Files on this computer: type a part of the name.' }];
    }
    paintSuggest();
  }
  onFiles = (msg) => {
    // An answer to older text, or the colon is gone.
    if (inputEl.style.display === 'none' || fileQuery(typed) !== msg.query) return;
    sugItems = msg.items.map((file, row) => ({ file, list: msg.list, row, query: msg.query }));
    sugSel = sugItems.length ? 0 : -1;
    if (msg.note) sugItems.push({ note: msg.note });
    paintSuggest();
  };
  /** A sum, a length or an amount of money (Q-53): choosing it copies the number. */
  function answerRow(a, selected) {
    const row = el('div', 'helm-suggest-row helm-answer');
    row.setAttribute('role', 'option');
    row.style.cssText = `display:flex;gap:10px;align-items:baseline;padding:9px 12px;border-radius:var(--r-row);font-size:14px;white-space:nowrap;overflow:hidden;${a.copy ? 'cursor:pointer;' : ''}${selected ? 'background:var(--w-field);' : ''}`;
    const value = el('span', 'helm-answer-value', a.copy ? `= ${a.text}` : a.problem || 'Getting the exchange rates…');
    value.style.cssText = a.copy ? 'color:var(--text-strong);font-size:17px;font-weight:500;overflow:hidden;text-overflow:ellipsis;' : 'color:var(--text-muted);';
    const detail = el('span', 'helm-answer-detail', a.detail || '');
    detail.style.cssText = 'color:var(--text-muted);font-size:12.5px;overflow:hidden;text-overflow:ellipsis;flex:1 1 0;min-width:0;';
    row.append(value, detail);
    if (!a.copy) return row;
    const hint = el('span', 'helm-answer-copy', 'Copy');
    hint.style.cssText = 'color:var(--accent);font-size:12.5px;';
    row.append(hint);
    row.addEventListener('mousedown', (e) => {
      e.preventDefault();
      copyAnswer(a);
    });
    return row;
  }
  async function copyAnswer(a) {
    const ok = await copyText(a.copy);
    // Copying the old way takes the keyboard away, which closes the list.
    const hint = sugBox.querySelector('.helm-answer-copy');
    if (hint) hint.textContent = ok ? 'Copied' : 'Could not copy';
    setTimeout(deactivateInput, 900);
  }
  /** The answer first, then the pages. */
  function combine() {
    const old = rates && Date.now() - ratesAt > RATES_FRESH;
    let answer = answerFor(typed, rates);
    if ((answer?.needs || (old && (answer?.problem || answer?.rated))) && Date.now() - ratesAsked > 15000) {
      ratesAsked = Date.now();
      window.odysseyBridge?.(JSON.stringify({ type: 'get-rates' }));
    }
    // Asking again after a failure: say so rather than repeat the failure.
    if (answer?.problem && ratesAsked) answer = { needs: 'rates' };
    const ask = handlers.canAsk?.() && classifyInput(typed)?.kind === 'search';
    sugItems = [...(answer ? [{ answer }] : []), ...found].slice(0, ask ? 5 : 6);
    if (ask) sugItems.push({ ask });
  }
  onRates = () => {
    if (inputEl.style.display === 'none' || !typed.trim() || !sugItems[0]?.answer) return;
    combine();
    paintSuggest();
  };
  function inlineComplete() {
    const v = inputEl.value;
    if (!v.trim() || /\s/.test(v)) return;
    const lower = v.toLowerCase();
    for (const it of found) {
      const d = plainUrl(it.url);
      if (d.toLowerCase().startsWith(lower) && d.length > v.length) {
        inputEl.value = v + d.slice(v.length);
        inputEl.setSelectionRange(v.length, inputEl.value.length);
        return;
      }
    }
  }
  onSuggestions = (query, items) => {
    if (inputEl.style.display === 'none') return;
    if (query.trim().toLowerCase() !== typed.trim().toLowerCase()) return; // an older answer
    // A row chosen with the arrows meanwhile stays chosen (the answer does not wait for this list).
    const chosen = sugSel === 0 && sugItems[0]?.answer;
    found = items || [];
    combine();
    if (!chosen) sugSel = -1;
    paintSuggest();
    if (found.length && inputEl.selectionStart === inputEl.selectionEnd && inputEl.value === typed && !noInline) inlineComplete();
  };
  inputEl.addEventListener('input', (e) => {
    if (e.isComposing) return;
    typed = inputEl.value;
    if (!typed.trim()) { closeSuggest(); return; }
    const query = fileQuery(typed);
    if (query !== null) { lookForFiles(query); return; }
    if (sugItems.some((it) => it.file || it.note)) closeSuggest(); // the colon was deleted
    const deleting = typeof e.inputType === 'string' && e.inputType.startsWith('delete');
    noInline = deleting;
    if (!deleting) inlineComplete();
    if (sugItems[0]?.answer || handlers.canAsk?.() || answerFor(typed, rates)) {
      sugSel = -1;
      combine();
      paintSuggest();
    }
    onSuggest?.(typed);
  });

  addressBox.addEventListener('click', () => {
    if (inputEl.style.display === 'none') activateInput();
  });

  inputEl.addEventListener('keydown', (e) => {
    if (e.isComposing) return; // IME active
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (sugItems.length) {
        e.preventDefault();
        // An answer that is still to come, or none, cannot be chosen.
        if (sugItems.length === 1 && sugItems[0].answer && !sugItems[0].answer.copy) return;
        const n = sugItems.filter((it) => !it.note).length;
        if (!n) return;
        sugSel = e.key === 'ArrowDown' ? (sugSel + 1 >= n ? -1 : sugSel + 1) : (sugSel <= -1 ? n - 1 : sugSel - 1);
        const at = sugItems[sugSel];
        inputEl.value = !at || at.answer || at.file || at.ask ? typed : plainUrl(at.url);
        paintSuggest();
      }
    } else if (e.key === 'Tab' && inputEl.selectionStart !== inputEl.selectionEnd) {
      e.preventDefault();
      inputEl.setSelectionRange(inputEl.value.length, inputEl.value.length);
      typed = inputEl.value;
    } else if (e.key === 'Enter') {
      const picked = sugItems[sugSel];
      const query = fileQuery(inputEl.value);
      if (query !== null) {
        e.preventDefault();
        if (picked?.file && picked.query === query) chooseFile(picked, e.ctrlKey);
        // A redraw has taken the list away, or the answer is still to come.
        else { typed = inputEl.value; lookForFiles(query); }
        return;
      }
      if (picked?.ask) { e.preventDefault(); askTyped(); return; }
      if (picked?.answer?.copy) {
        e.preventDefault();
        copyAnswer(picked.answer);
        return;
      }
      if (picked?.tab != null && inputEl.value === plainUrl(picked.url)) onShowTab?.(picked.tab);
      else {
        const classified = classifyInput(inputEl.value);
        if (classified && onNavigate) onNavigate(classified);
      }
      deactivateInput();
    } else if (e.key === 'Escape') {
      deactivateInput();
    }
  });

  inputEl.addEventListener('blur', () => {
    deactivateInput();
  });

  // Global Ctrl+L shortcut
  window._focusHelm = activateInput;

  h.append(addressBox);

  // What goes on in the tabs (deck.js)
  if (handlers.live) { const l = handlers.live(); if (l) h.append(l); }

  // Reload button
  const reloadBtn = el('button', 'helm-btn helm-reload');
  reloadBtn.setAttribute('aria-label', 'Reload');
  reloadBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:32px;height:32px;border-radius:16px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
  reloadBtn.append(ico('M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5', 17));
  reloadBtn.addEventListener('click', () => onReload?.());
  h.append(reloadBtn);

  // Download ring (if active downloading)
  if (state.download != null) {
    const pct = Math.round(state.download * 100);
    const ringBtn = el('button', state.downloadDone ? 'helm-dl-btn pulse' : 'helm-dl-btn');
    ringBtn.setAttribute('aria-label', `Downloads, ${pct} percent`);
    ringBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:32px;height:32px;border-radius:16px;display:flex;align-items:center;justify-content:center;position:relative;color:var(--text-soft);';

    const c = 69.1;
    const d = (c * state.download).toFixed(1);
    const dashRest = (c - parseFloat(d)).toFixed(1);

    const ringSvg = svg('svg', {
      width: 32, height: 32, viewBox: '0 0 32 32',
      style: 'position:absolute;left:0;top:0;', 'aria-hidden': 'true',
    });
    ringSvg.append(svg('circle', {
      cx: 16, cy: 16, r: 11, fill: 'none', stroke: 'var(--white)',
      'stroke-opacity': '.14', 'stroke-width': 2,
    }));
    ringSvg.append(svg('circle', {
      cx: 16, cy: 16, r: 11, fill: 'none', stroke: 'var(--accent)',
      'stroke-width': 2, 'stroke-linecap': 'round', class: 'helm-dl-progress',
      'stroke-dasharray': `${d} ${dashRest}`, transform: 'rotate(-90 16 16)',
    }));
    ringBtn.append(ringSvg);

    const dlIco = svg('svg', {
      width: 14, height: 14, viewBox: '0 0 24 24', fill: 'none',
      stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linecap': 'round',
      'stroke-linejoin': 'round', 'aria-hidden': 'true',
    });
    dlIco.append(svg('path', { d: 'M12 7v8m0 0l-3-3m3 3l3-3' }));
    ringBtn.append(dlIco);

    if (state.downloadCount > 1) {
      // More than one download: a small count on the button
      const badge = el('span', 'helm-dl-count', String(state.downloadCount));
      badge.style.cssText = 'position:absolute;right:-2px;top:-2px;min-width:14px;height:14px;padding:0 3px;box-sizing:border-box;border-radius:7px;background:var(--accent);color:var(--bg);font-size:10px;line-height:14px;text-align:center;font-weight:600;';
      ringBtn.append(badge);
    }
    ringBtn.addEventListener('click', () => onOpenDownloads?.());
    h.append(ringBtn);
  }

  // 4px spacer
  const spacer = el('span');
  spacer.style.width = '4px';
  h.append(spacer);

  // Assistant button (36x36, white .08 background, accent star 15; disabled until Phase 7)
  const asstBtn = el('button', 'helm-asst-btn');
  asstBtn.setAttribute('aria-label', 'Assistant');
  asstBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:36px;height:36px;border-radius:18px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:var(--w-assistant);';
  const asstStar = svg('svg', {
    width: 15, height: 15, viewBox: '0 0 24 24', 'aria-hidden': 'true',
  });
  asstStar.append(svg('path', { d: STAR_PATH, fill: 'var(--accent)' }));
  asstBtn.append(asstStar);
  asstBtn.addEventListener('click', () => handlers.onToggleAsk?.());
  h.append(asstBtn);

  return h;
}

/** How far the list of downloads was scrolled: every progress report draws it again. */
let downloadsScroll = 0;

/** Render downloads popover aligned with Helm right edge (DESIGN.md §7). */
export function renderDownloadsPopover(downloads = [], handlers = {}) {
  const { onControl, onOpen, onClose, onDismiss, onClear, onHash, onShow, onRetry, onResume, onAll, onInstall, live } = handlers;
  const pop = el('div', 'downloads-popover');
  pop.style.cssText = 'position:absolute;left:calc(var(--helm-x) + var(--helm-w) - 300px);bottom:92px;width:300px;border-radius:var(--r-popover);background:var(--surface);box-shadow:var(--shadow-popover);padding:6px 0;';

  const xBtn = (label, fn) => {
    const b = el('button', 'dl-x');
    b.setAttribute('aria-label', label);
    b.style.cssText = 'border:0;background:none;font:inherit;padding:0;margin:0;cursor:pointer;width:28px;height:28px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);flex:none;';
    b.append(ico('M6 6l12 12M18 6L6 18', 14));
    b.addEventListener('click', fn);
    return b;
  };
  if (live) {
    // A long list scrolls under its header, so Clear and Close stay in reach.
    pop.style.cssText += 'padding-top:0;max-height:calc(100% - 140px);overflow-y:auto;scrollbar-width:thin;scrollbar-color:var(--w-trail) transparent;';
    pop.addEventListener('scroll', () => { downloadsScroll = pop.scrollTop; });
    requestAnimationFrame(() => { pop.scrollTop = downloadsScroll; });
    // A header you can close, and (when nothing is running) clear
    const head = el('div', 'dl-head');
    head.style.cssText = 'position:sticky;top:0;z-index:1;background:var(--surface);display:flex;align-items:center;gap:8px;padding:12px 8px 2px 14px;';
    const t = el('div', null, 'Downloads');
    t.style.cssText = 'flex:1;font-size:12.5px;color:var(--text-muted);';
    head.append(t);
    const all = el('button', 'dl-all', 'All');
    all.setAttribute('aria-label', 'All downloads');
    all.style.cssText = 'border:0;background:none;color:var(--text-soft);font:inherit;font-size:12.5px;cursor:pointer;padding:4px 6px;';
    all.addEventListener('click', () => onAll?.());
    head.append(all);
    if (downloads.some((d) => !d.active)) {
      const clear = el('button', 'dl-clear', 'Clear');
      clear.style.cssText = 'border:0;background:none;color:var(--accent);font:inherit;font-size:12.5px;cursor:pointer;padding:4px 6px;';
      clear.addEventListener('click', () => onClear?.());
      head.append(clear);
    }
    head.append(xBtn('Close', () => onClose?.()));
    pop.append(head);
  }

  downloads.forEach((item) => {
    const row = el('div');
    row.style.cssText = 'display:flex;gap:12px;align-items:flex-start;padding:12px 14px;';

    const info = el('div');
    info.style.cssText = 'flex:1;min-width:0;';
    const nameEl = el('div', null, item.name);
    nameEl.style.cssText = 'font-size:14px;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
    const detailEl = el('div', null, item.detail);
    detailEl.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:3px;overflow-wrap:anywhere;user-select:text;';
    info.append(nameEl, detailEl);

    if (item.offer) {
      const install = el('button', 'dl-install', 'Install');
      install.style.cssText = 'border:0;background:none;font:inherit;font-size:13px;padding:6px 2px;cursor:pointer;color:var(--accent);flex:none;';
      install.addEventListener('click', () => onInstall?.(item.id));
      info.querySelectorAll('div').forEach((n) => { n.style.whiteSpace = 'normal'; });
      row.append(info, install, xBtn('Remove from the list', () => onDismiss?.(item.id)));
    } else if (item.active) {
      const track = el('div');
      track.style.cssText = 'height:2px;border-radius:1px;background:var(--w-progress-track);margin-top:10px;';
      const fill = el('div');
      fill.style.cssText = `height:2px;border-radius:1px;width:${Math.round((item.progress || 0) * 100)}%;background:var(--accent);`;
      track.append(fill);
      info.append(track);

      const pauseBtn = el('button');
      pauseBtn.setAttribute('aria-label', item.paused ? 'Resume' : 'Pause');
      pauseBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
      if (item.paused) {
        pauseBtn.append(ico('M8 5v14l11-7z', 16));
      } else {
        pauseBtn.append(ico('M9 6v12M15 6v12', 16));
      }
      pauseBtn.addEventListener('click', () => {
        const action = item.paused ? 'resume' : 'pause';
        onControl?.(item.id || item.path, action);
      });
      if (item.cancellable) {
        const cancelBtn = el('button');
        cancelBtn.setAttribute('aria-label', 'Cancel download');
        cancelBtn.style.cssText = 'border:0;background:none;font:inherit;padding:0;margin:0;cursor:pointer;width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);';
        cancelBtn.append(ico('M6 6l12 12M18 6L6 18', 16));
        cancelBtn.addEventListener('click', () => onControl?.(item.id || item.path, 'cancel'));
        row.append(info, pauseBtn, cancelBtn);
      } else {
        row.append(info, pauseBtn);
      }
    } else if (item.failed) {
      if (live) {
        const retry = el('button', item.kept ? 'dl-resume' : 'dl-retry', item.kept ? 'Resume' : 'Retry');
        retry.style.cssText = 'border:0;background:none;font:inherit;font-size:13px;padding:6px 2px;cursor:pointer;color:var(--accent);';
        retry.addEventListener('click', () => (item.kept ? onResume : onRetry)?.(item.id));
        row.append(info, retry, xBtn('Remove from the list', () => onDismiss?.(item.id)));
      }
      else row.append(info);
    } else {
      const openBtn = el('button', null, 'Open');
      openBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;font-size:13px;color:var(--accent);padding:6px 2px;';
      openBtn.addEventListener('click', () => {
        onOpen?.(item.path || item.id);
      });
      if (live && (item.installed || item.private || /\.crx(\.zip)?$/i.test(item.name || ''))) row.append(info, xBtn('Remove from the list', () => onDismiss?.(item.id)));
      else if (live) {
        // Its checksum, to compare with the one the publisher shows.
        const hash = el('button', 'dl-hash', 'SHA-256');
        hash.style.cssText = 'border:0;background:none;font:inherit;padding:6px 2px;margin:4px 0 0 0;cursor:pointer;font-size:12.5px;color:var(--text-soft);';
        hash.addEventListener('click', () => onHash?.(item.id));
        const folder = el('button', 'dl-folder', 'Show in folder');
        folder.style.cssText = hash.style.cssText;
        folder.style.marginRight = '12px';
        folder.addEventListener('click', () => onShow?.(item.path));
        const extras = el('div');
        if (item.path) extras.append(folder);
        if (!String(item.detail || '').startsWith('SHA-256 ')) extras.append(hash);
        info.append(extras);
        row.append(info, openBtn, xBtn('Remove from the list', () => onDismiss?.(item.id)));
      }
      else row.append(info, openBtn);
    }
    pop.append(row);
  });

  return pop;
}

/** The live answer card: your question, what the assistant is doing, the answer, then the footer. */
function renderLiveAnswer(answer, onOpenSource, onContinue, onClose) {
  const card = el('div', 'answer-card answer-live');
  card.style.cssText = 'position:absolute;left:var(--answer-x);bottom:90px;width:var(--answer-w, 560px);box-sizing:border-box;border-radius:var(--r-answer);font-family:var(--answer-font, inherit);background:var(--surface);box-shadow:var(--shadow-popover);padding:18px 24px 16px;max-height:calc(100% - 190px);overflow-y:auto;scrollbar-width:thin;scrollbar-color:var(--w-trail) transparent;';

  if (onClose) {
    const x = el('button', 'ans-close');
    x.setAttribute('aria-label', 'Close the answer');
    x.title = 'Close (Esc)';
    // Stays in reach while a long answer scrolls.
    x.style.cssText = 'position:sticky;top:0;float:right;margin:-6px -10px 0 8px;width:30px;height:30px;border:0;border-radius:50%;background:var(--surface);color:var(--text-soft);cursor:pointer;display:grid;place-items:center;padding:0;';
    x.append(ico('M6 6l12 12M18 6L6 18', 15));
    x.addEventListener('click', onClose);
    card.append(x);
  }

  if (answer.question) {
    const q = el('div', 'ans-q', answer.question);
    q.style.cssText = 'font-size:13px;color:var(--text-muted);margin-bottom:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
    card.append(q);
  }

  const steps = answer.steps || [];
  if (steps.length) {
    const box = el('div', 'ans-steps');
    box.style.cssText = 'display:flex;flex-direction:column;gap:6px;margin-bottom:12px;';
    steps.forEach((text, i) => {
      const active = !answer.done && i === steps.length - 1 && !answer.text;
      const row = el('div', `ans-step${active ? ' active' : ''}`);
      row.style.cssText = 'display:flex;align-items:center;gap:8px;font-size:13px;color:var(--text-soft);';
      const dot = el('span', 'ans-step-dot');
      dot.style.cssText = 'width:6px;height:6px;border-radius:3px;background:var(--accent);flex:none;' + (active ? '' : 'opacity:.45;');
      row.append(dot, el('span', null, text));
      box.append(row);
    });
    card.append(box);
  }

  const waiting = !answer.text && !answer.done;
  if (waiting) card.append(thinkingStars());

  if (answer.text) {
    const body = el('div', 'md ans-text');
    body.style.cssText = 'font-size:var(--answer-size, 15.5px);line-height:1.6;color:var(--text);';
    renderMarkdown(body, answer.text, onOpenSource);
    card.append(body);
  }

  if (answer.sources && answer.sources.length) {
    const row = el('div', 'ans-sources');
    row.style.cssText = 'display:flex;flex-wrap:wrap;align-items:center;gap:8px;margin-top:14px;';
    answer.sources.slice(0, 6).forEach((src) => {
      const chip = el(src.url ? 'button' : 'span', null, src.title || src.url);
      chip.style.cssText = 'height:26px;max-width:220px;padding:0 10px;border-radius:var(--r-chip);background:var(--w-field);display:inline-flex;align-items:center;font-size:12.5px;color:var(--text-soft);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;' + (src.url ? 'border:0;font:inherit;font-size:12.5px;cursor:pointer;' : '');
      if (src.url && onOpenSource) chip.addEventListener('click', () => onOpenSource(src.url));
      row.append(chip);
    });
    card.append(row);
  }

  // The footer only appears once the answer is complete, so it never sits before the answer.
  if (answer.done) {
    const footer = el('div', 'ans-footer');
    footer.style.cssText = 'display:flex;justify-content:space-between;align-items:center;margin-top:16px;font-size:12.5px;';
    const author = el('span', null, answer.footer);
    author.style.color = 'var(--text-muted)';
    footer.append(author);
    if (onContinue) {
      const btn = el('button', null, 'Continue in chat');
      btn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:4px 0;margin:0;cursor:pointer;color:var(--accent);font-size:13px;';
      btn.addEventListener('click', onContinue);
      footer.append(btn);
    }
    card.append(footer);
  }
  return card;
}

/** Three stars that link up and pulse while the assistant is working. */
export function thinkingStars() {
  const wrap = el('div', 'thinking');
  wrap.style.cssText = 'display:flex;align-items:center;gap:12px;color:var(--text-muted);font-size:13px;padding:2px 0 4px;';
  const s = svg('svg', { width: 76, height: 30, viewBox: '0 0 76 30', 'aria-hidden': 'true' });
  s.append(
    svg('line', { class: 'think-line l1', x1: 8, y1: 21, x2: 36, y2: 8, stroke: 'var(--white)', 'stroke-opacity': '.3' }),
    svg('line', { class: 'think-line l2', x1: 36, y1: 8, x2: 66, y2: 20, stroke: 'var(--white)', 'stroke-opacity': '.3' }),
    svg('circle', { class: 'think-star s1', cx: 8, cy: 21, r: 3, fill: 'var(--white)' }),
    svg('circle', { class: 'think-star s2', cx: 36, cy: 8, r: 3.4, fill: 'var(--accent)' }),
    svg('circle', { class: 'think-star s3', cx: 66, cy: 20, r: 2.6, fill: 'var(--white)' }),
  );
  wrap.append(s, el('span', 'think-label', 'Thinking'));
  return wrap;
}

/** Render asking answer card (HelmAnswer board, DESIGN.md §7). */
export function renderAnswerCard(answer, onOpenSource, onContinue, onClose) {
  if (answer.live) return renderLiveAnswer(answer, onOpenSource, onContinue, onClose);
  const card = el('div', 'answer-card');
  card.style.cssText = 'position:absolute;left:var(--answer-x);bottom:90px;width:var(--answer-w, 560px);box-sizing:border-box;border-radius:var(--r-answer);font-family:var(--answer-font, inherit);background:var(--surface);box-shadow:var(--shadow-popover);padding:22px 24px 16px;';

  const textEl = el('div', null, answer.text);
  textEl.style.cssText = 'font-size:var(--answer-size, 15.5px);line-height:1.6;color:var(--text);';
  card.append(textEl);

  // Sources row
  const sourcesRow = el('div');
  sourcesRow.style.cssText = 'display:flex;align-items:center;gap:10px;margin-top:18px;';

  const constel = svg('svg', {
    width: 76, height: 30, viewBox: '0 0 76 30', 'aria-hidden': 'true',
  });
  constel.append(
    svg('line', { x1: 8, y1: 21, x2: 36, y2: 8, stroke: 'var(--white)', 'stroke-opacity': '.25' }),
    svg('line', { x1: 36, y1: 8, x2: 66, y2: 20, stroke: 'var(--white)', 'stroke-opacity': '.25' }),
    svg('circle', { cx: 8, cy: 21, r: 3, fill: 'var(--white)', opacity: '.9' }),
    svg('circle', { cx: 36, cy: 8, r: 3.4, fill: 'var(--white)', opacity: '.9' }),
    svg('circle', { cx: 66, cy: 20, r: 2.6, fill: 'var(--white)', opacity: '.9' }),
  );
  sourcesRow.append(constel);

  if (answer.sources) {
    answer.sources.forEach((src) => {
      // A source is a name (fixtures) or { title, url } (live): with a URL it opens per Settings.
      const title = typeof src === 'string' ? src : src.title;
      const url = typeof src === 'string' ? '' : src.url;
      const chip = el(url ? 'button' : 'span', null, title);
      chip.style.cssText = 'height:26px;padding:0 10px;border-radius:8px;background:var(--w-field);display:inline-flex;align-items:center;font-size:12.5px;color:var(--text-soft);' + (url ? 'border:0;font:inherit;font-size:12.5px;cursor:pointer;' : '');
      if (url && onOpenSource) chip.addEventListener('click', () => onOpenSource(url));
      sourcesRow.append(chip);
    });
  }
  card.append(sourcesRow);

  // Footer
  const footer = el('div');
  footer.style.cssText = 'display:flex;justify-content:space-between;align-items:center;margin-top:18px;font-size:12.5px;';
  const author = el('span', null, answer.footer);
  author.style.color = 'var(--text-muted)';
  const actionBtn = el('button', null, answer.action);
  actionBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;padding:4px 0;margin:0;cursor:pointer;color:var(--accent);font-size:13px;';
  footer.append(author, actionBtn);
  card.append(footer);

  return card;
}

// Global keyboard handler for Ctrl+L
window.addEventListener('keydown', (e) => {
  if (e.ctrlKey && !e.metaKey && (e.key === 'l' || e.key === 'L')) {
    e.preventDefault();
    if (typeof window._focusHelm === 'function') {
      window._focusHelm();
    }
  }
});
