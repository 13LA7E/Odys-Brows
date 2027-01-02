// The browser chrome's layout: sky, rail area, page panel, Helm, notch (DESIGN.md §4).
// Used by fixture mode now and by the live UI from Phase 2. Everything is built with DOM
// methods (never innerHTML with data), except the fixture's sample website, which is our own
// file from design/preview.

import { createSky } from './sky.js';
import { renderCollapsedRail, renderExpandedRail, railPins, spaceMotion } from './rail.js';
import { goings, looks, readShare, renderDeck, renderFilms, renderLive, renderSign, tickDeck } from './deck.js';
import { paintLoading, renderHelm, renderDownloadsPopover, renderAnswerCard, setSearchEngine } from './helm.js';
import { renderSettings, applyAccent, saveSettings } from './settings.js';
import { placeStill, stillSoon } from './still.js';
import { sharedLook, shownSettings } from './systemlook.js';
import { applySavedTheme, forgetAppliedTheme, resolveTheme, spaceLook, spaceName, starColour } from './themes.js';
import { applyInterface, interfaceScale, WINDOW_BUTTON_LOOKS } from './interface.js';
import { watchScrollbars } from './scrollbars.js';
import { dim, flowIn, flowOn, flowOut, jelly, onSprings, springsMove, springy } from './spring.js';
import { renderHistory, formatDayGroups } from './history.js';
import { leaveDownloads, renderDownloadsPage, updateDownloadRow } from './downloads.js';
import { renderBookmarksPage } from './bookmarks.js';
import { renderPicturesPage } from './pictures.js';
import { renderPdfPage } from './pdfpage.js';
import { renderNewTab, wallpaperVersion } from './newtab.js';
import { renderNotesPage, wantNote } from './notes.js';
import { renderChatPage, chatUpdate } from './chat.js';
import { renderErrorPage, renderPromptCard } from './pagebasics.js';
import { renderExtensionsPage } from './extensions.js';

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

function notch(count, onToggleShields, onOpenExtensions, showExtensions = true, pinned = [], windowButtons = 'Default') {
  const n = el('div', 'notch');
  // Pinned extensions get their own button, so the notch grows with each one (AUDIT: owner request).
  for (const ext of pinned) {
    const b = el('button', 'notch-pinned');
    b.setAttribute('aria-label', ext.name);
    b.title = ext.name;
    b.dataset.extId = ext.id;
    b.style.cssText = 'padding:0 6px;height:34px;background:transparent;border:none;color:var(--text-soft);cursor:pointer;display:flex;align-items:center;justify-content:center;';
    if (ext.icon) {
      // Its own icon, as in other browsers
      const img = el('img');
      img.src = ext.icon;
      img.alt = '';
      img.style.cssText = 'width:20px;height:20px;object-fit:contain;border-radius:4px;';
      b.append(img);
    } else {
      const chip = el('span', null, (ext.name || '?').trim().charAt(0).toUpperCase());
      chip.style.cssText = 'width:20px;height:20px;border-radius:6px;background:var(--w-field);color:var(--accent);font-size:12px;font-weight:600;display:flex;align-items:center;justify-content:center;';
      b.append(chip);
    }
    // The button opens the extension's own popup when it has one, else its side panel, else its
    // settings page, else the Extensions page.
    b.addEventListener('click', () => {
      if (!ext.popup && ext.side_panel) window.odysseyBridge?.(JSON.stringify({ type: 'side-panel', id: ext.id }));
      else if (ext.popup) window.odysseyBridge?.(JSON.stringify({ type: 'open-extension-popup', id: ext.id }));
      else if (ext.options && ext.chrome_id) window.odysseyBridge?.(JSON.stringify({ type: 'open', url: `chrome-extension://${ext.chrome_id}/${ext.options}` }));
      else if (typeof onOpenExtensions === 'function') onOpenExtensions();
    });
    n.append(b);
  }
  if (showExtensions) {
    const extBtn = el('button', 'notch-extensions');
    extBtn.setAttribute('aria-label', 'Extensions');
    extBtn.style.cssText =
      'padding:0 8px;height:34px;background:transparent;border:none;color:var(--text-soft);cursor:pointer;display:flex;align-items:center;justify-content:center;';
    const extSvg = svg('svg', {
      width: 15,
      height: 15,
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '1.6',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    });
    extSvg.append(
      svg('path', {
        d: 'M4 11a2 2 0 0 1 .4-1.2l2.6-3.8A2 2 0 0 1 8.6 5H19a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H8.6a2 2 0 0 1-1.6-.8L4.4 14.2A2 2 0 0 1 4 13v-2z',
      })
    );
    extBtn.append(extSvg);
    extBtn.addEventListener('click', () => {
      if (typeof onOpenExtensions === 'function') onOpenExtensions();
    });
    n.append(extBtn);
  }

  const shields = el('button', 'notch-shields');
  shields.setAttribute('aria-label', `Shields, ${count} blocked`);
  shields.addEventListener('click', () => {
    if (typeof onToggleShields === 'function') onToggleShields();
  });
  const shieldIcon = svg('svg', {
    width: 16, height: 16, viewBox: '0 0 24 24', fill: 'none',
    stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linecap': 'round',
    'stroke-linejoin': 'round', 'aria-hidden': 'true'
  });
  shieldIcon.append(svg('path', { d: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z' }));
  shields.append(shieldIcon, el('span', null, String(count)));
  n.append(shields);

  const actions = {
    Minimize: 'minimize-window',
    Maximize: 'maximize-window',
    Close: 'close-window',
  };

  // Window buttons: the design's, or the look of another desktop (Settings > Appearance, N-03).
  const look = WINDOW_BUTTON_LOOKS[windowButtons] || WINDOW_BUTTON_LOOKS.Default;
  if (windowButtons !== 'Default') n.dataset.winButtons = windowButtons;
  for (const label of Object.keys(actions)) {
    const info = { label };
    const b = el('button', `notch-button win-${label.toLowerCase()}`);
    b.setAttribute('aria-label', info.label);
    const s = svg('svg', {
      width: look.size, height: look.size, viewBox: '0 0 24 24', fill: 'none',
      stroke: 'currentColor', 'stroke-width': look.stroke, 'stroke-linecap': 'round',
      'stroke-linejoin': 'round', 'aria-hidden': 'true'
    });
    const shape = look[label];
    s.append(shape.rect ? svg('rect', { x: 5, y: 5, width: 14, height: 14, rx: shape.rect }) : svg('path', { d: shape.d }));
    b.append(s);
    b.addEventListener('click', () => {
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: actions[info.label] }));
      }
    });
    n.append(b);
  }
  return n;
}

export function renderPrivateCopy(copy = {}) {
  const container = el('div', 'private-copy');
  container.style.cssText = 'position:absolute;left:150px;top:214px;width:520px;';

  const title = el('div', 'private-title', copy.title || 'Private voyage');
  title.style.cssText = 'font-size:46px;font-weight:600;letter-spacing:-1px;line-height:1.1;color:var(--text-strong);';

  const body = el('div', 'private-body', copy.body || 'This window leaves no trail behind. Nothing you open here is kept once you close it.');
  body.style.cssText = 'font-size:16px;line-height:1.6;color:var(--text-muted);margin-top:18px;';

  const bulletsWrapper = el('div', 'private-bullets');
  bulletsWrapper.style.cssText = 'margin-top:28px;';

  const bullets = copy.bullets || [
    'History is not saved',
    'Cookies and site data are cleared on close',
    'Shields stay on',
  ];

  bullets.forEach((bText) => {
    const row = el('div', 'private-bullet');
    row.style.cssText = 'display:flex;align-items:center;gap:12px;font-size:15px;color:var(--text-soft);height:34px;';
    const ringSvg = svg('svg', {
      width: 14, height: 14, viewBox: '0 0 14 14', 'aria-hidden': 'true',
    });
    ringSvg.append(svg('circle', {
      cx: 7, cy: 7, r: 4.5, fill: 'none', stroke: 'var(--accent)', 'stroke-width': '1.3',
    }));
    row.append(ringSvg, document.createTextNode(bText));
    bulletsWrapper.append(row);
  });

  container.append(title, body, bulletsWrapper);
  return container;
}

// --- Rendering helpers (AUDIT-03, AUDIT-04) -------------------------------------------------
// The window is still rebuilt from state, but: renders are coalesced and skipped when nothing
// that is drawn changed; the sky is one long-lived instance; the rail width is only sent when it
// changes; and a text field the user is typing in keeps its text and caret.

let skyHandle = null;
let skyKey = '';
let lastRailWidth = null;
let lastPanelKind = null;
let lastSignature = '';
let renderQueued = false;
window.__renderCount = 0;

function signature(state) {
  try {
    // The window size is part of what is drawn (the sky is made for it), so a resize must render.
    return JSON.stringify(state, (k, v) => (k === 'sky' ? undefined : v)) + `|${window.innerWidth}x${window.innerHeight}`;
  } catch (_) {
    return String(Math.random());
  }
}

// --- Regions (AUDIT-03) ----------------------------------------------------------------------
// Every region of the window (rail, panel, Helm, notch, popovers...) is built once and kept while
// the data it draws is unchanged. renderShell only decides which nodes should be there and
// reconcile() puts them in order, so untouched nodes are never removed or re-inserted: their
// hover state, scroll position and running transitions survive any number of renders.
const regionCache = new Map();
let regionsUsed = new Set();

function region(key, sig, build, opts = {}) {
  regionsUsed.add(key);
  const s = JSON.stringify(sig);
  const cached = regionCache.get(key);
  if (cached && cached.sig === s) return cached.el;
  const el = build();
  if (cached) {
    // Same region, new data: swap without any enter or exit animation.
    cached.el.dataset.exit = '0';
    flowOn(key, el, interfaceScale());
  } else if (opts.flow && springy()) {
    el.flowsIn = true; // once it has a place (reconcile)
  } else if (opts.enter && document.documentElement.dataset.motion !== 'off') {
    el.classList.add('enter');
    el.addEventListener('animationend', () => el.classList.remove('enter'), { once: true });
  }
  if (opts.exit) el.dataset.exit = '1';
  if (opts.flow) el.flow = key;
  regionCache.set(key, { sig: s, el });
  return el;
}

function cssMs(name, fallback) {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const n = parseFloat(v);
  if (Number.isNaN(n)) return fallback;
  return v.endsWith('ms') ? n : v.endsWith('s') ? n * 1000 : n;
}

/** Make root's children exactly `nodes`, in order, moving or removing only what differs. */
function reconcile(root, nodes) {
  const want = new Set(nodes);
  const motionOff = document.documentElement.dataset.motion === 'off';
  const out = [];
  for (const child of [...root.children]) {
    if (want.has(child)) {
      child.classList.remove('leaving');
      continue;
    }
    if (child.dataset && child.dataset.exit === '1' && !motionOff) {
      if (!child.classList.contains('leaving')) {
        child.classList.add('leaving');
        if (child.flow && springy()) {
          out.push(child); // when the Helm it goes back into has its place again
          continue;
        }
        setTimeout(() => {
          if (child.classList.contains('leaving') && !want.has(child)) child.remove();
        }, cssMs('--dur-base', 200) + 30);
      }
      continue;
    }
    child.remove();
  }
  let ref = root.firstChild;
  const skip = () => {
    while (ref && ref.classList && ref.classList.contains('leaving') && !want.has(ref)) ref = ref.nextSibling;
  };
  skip();
  for (const n of nodes) {
    if (n === ref) {
      ref = ref.nextSibling;
      skip();
    } else {
      root.insertBefore(n, ref);
    }
  }
  for (const c of out) flowOut(c.flow, c, () => c.remove(), interfaceScale());
  for (const n of nodes) if (n.flowsIn) { n.flowsIn = false; flowIn(n.flow, n, interfaceScale()); }
}

const PANEL_EXCLUDE = new Set([
  'sky', 'tabs', 'activeTab', 'closed', 'helm', 'savedHelm', 'answer', 'dimPage', 'downloads',
  'downloadsOpen', 'shields', 'shieldsOpen', 'shieldsEnabled', 'prompts', 'isLoading',
  'canGoBack', 'canGoForward', 'activeSpace', 'minute', 'tabCount',
  'places', 'chat', 'chatList', 'chatStream', 'aiOrigin', 'helmChat', 'chatOpenId',
]);
/** Closes the answer and the question field, wherever the keyboard is. */
function leaveAsk(root, state) {
  if (state.helm?.kind !== 'asking') { state.savedHelm = state.helm; state.helm = { kind: 'asking' }; }
  toggleAsk(root, state);
}
let escWired = false;
/** Esc leaves the answer also when the question field has lost the keyboard. */
export function wireAskEscape(root, state) {
  if (escWired) return;
  escWired = true;
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || e.isComposing || (state.prompts || []).length) return;
    if (!state.answer && state.helm?.kind !== 'asking') return;
    e.preventDefault();
    e.stopPropagation();
    leaveAsk(root, state);
  }, true);
}

/** Switches the Helm between your address bar and asking the assistant (Ctrl+J, or the star button). */
export function toggleAsk(root, state) {
  if (state.helm?.kind === 'asking') {
    state.helm = state.savedHelm || { kind: 'empty' };
    state.answer = null;
    state.helmChat = null;
    state.dimPage = false;
    if (typeof window.odysseyBridge === 'function') {
      window.odysseyBridge(JSON.stringify({ type: 'ai-cancel' }));
    }
  } else {
    state.savedHelm = state.helm;
    state.helm = { kind: 'asking', question: '' };
    state.dimPage = true;
  }
  renderShell(root, state);
}

/** The Downloads page shows the field for an address. */
let downloadAddressOpen = false;

/** Pause, resume or cancel, from the card or the Downloads page. */
function controlDownload(root, state, id, action) {
  if (typeof window.odysseyBridge === 'function') {
    window.odysseyBridge(JSON.stringify({ type: 'download-control', id: String(id), action }));
  }
  // The engine does not report "paused", so the card remembers what was asked.
  const d = state.downloads.find((x) => x.id === String(id));
  if (d && (action === 'pause' || action === 'resume')) {
    d.paused = action === 'pause';
    if (d.paused) d.detail = 'Paused';
    updateDownloadRow(d);
    renderShell(root, state);
  }
}

const WORK_PAGES = new Set(['pictures', 'pdf']);
const workPage = (state) => (state.page === 'internal' && !state.pageError ? state.pageName : '');

function isChatPage(state) {
  return state.page === 'internal' && (state.pageName === 'chat' || state.pageName === 'ai');
}

/** What the assistant page can do (it talks to Rust through the bridge). */
function chatActions(root, state) {
  // Where a message stands in what is kept: answers that failed are only on the page.
  const at = (index) => index - (state.chat?.messages || []).slice(0, index).filter((m) => m.failed).length;
  const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
  let captureId = 0;
  return {
    /** opts: { text, images, usePage, editFrom, regenerate } */
    send: (opts) => {
      const o = typeof opts === 'string' ? { text: opts } : opts;
      const text = o.text || '';
      state.chat = state.chat || { id: null, title: 'New chat', messages: [] };
      let msgs = state.chat.messages;
      if (o.editFrom != null) msgs = msgs.slice(0, o.editFrom);
      if (o.regenerate) { while (msgs.length && msgs[msgs.length - 1].role === 'assistant') msgs = msgs.slice(0, -1); }
      if (!o.regenerate) msgs = [...msgs, { role: 'user', text, images: o.images || [], files: (o.files || []).map((f) => f.name), time: Math.floor(Date.now() / 1000) }];
      state.chat.messages = msgs;
      state.chatStream = { text: '', steps: [], sources: [], tools: [], images: [], done: false };
      state.aiOrigin = 'chat';
      // a new version or answer changes what the saved conversation looks like: reload it afterwards
      state.chatRefresh ||= !!(o.regenerate || o.editFrom != null);
      send({
        type: 'ai-ask', prompt: text, chat: state.chat.id,
        images: o.images || [], use_page: !!o.usePage,
        files: (o.files || []).map((f) => ({ name: f.name, data: f.data })),
        edit_from: o.editFrom == null ? null : at(o.editFrom),
        regenerate: !!o.regenerate,
        make: o.make || '', hands_off: !!o.handsOff,
      });
      chatUpdate(state);
    },
    stop: () => {
      // What is kept of it is read again once it is written down.
      state.chatRefresh = true;
      send({ type: 'ai-cancel' });
      const s = state.chatStream;
      if (s && (s.text || s.images?.length)) state.chat.messages = [...state.chat.messages, { role: 'assistant', text: s.text, steps: s.steps, sources: s.sources, tools: s.tools, images: s.images, time: Math.floor(Date.now() / 1000) }];
      state.chatStream = null;
      // A question to you is void with it.
      if (state.prompts?.some((p) => p.kind === 'agent-confirm')) { state.prompts = state.prompts.filter((p) => p.kind !== 'agent-confirm'); renderShell(root, state); }
      chatUpdate(state);
    },
    openChat: (id) => { state.chatStream = null; send({ type: 'chat-open', id }); },
    newChat: () => { state.chat = null; state.chatStream = null; chatUpdate(state); send({ type: 'ai-about', chat: null }); },
    deleteChat: (id) => {
      if (state.chat?.id === id) { state.chat = null; state.chatStream = null; }
      send({ type: 'chat-delete', id });
    },
    clearAll: () => { state.chat = null; state.chatStream = null; send({ type: 'chat-clear-all' }); },
    rename: (id, title) => { if (state.chat?.id === id) state.chat.title = title; send({ type: 'chat-rename', id, title }); chatUpdate(state); },
    pin: (id, pinned) => { if (state.chat?.id === id) state.chat.pinned = pinned; send({ type: 'chat-pin', id, pinned }); chatUpdate(state); },
    search: (query) => { state.chatQuery = query; if (query) send({ type: 'chat-search', query }); else { state.chatFound = null; chatUpdate(state); } },
    exportChat: (id) => send({ type: 'chat-export', id }),
    switchAlt: (index, to) => { if (state.chat?.id) send({ type: 'chat-switch-alt', id: state.chat.id, at: at(index), to }); },
    switchVariant: (index, to) => { if (state.chat?.id) send({ type: 'chat-switch-variant', id: state.chat.id, index: at(index), to }); },
    about: () => send({ type: 'ai-about', chat: state.chat?.id || null }),
    seen: (at, piece, seen) => { if (state.chat?.id) send({ type: 'chat-seen', id: state.chat.id, at, piece, seen }); },
    branch: (index) => { if (state.chat?.id) send({ type: 'chat-branch', id: state.chat.id, at: at(index) }); },
    openTools: () => { state.settingsSection = 'Odysseus'; send({ type: 'open', url: 'constellations://settings' }); },
    transcribe: (audio, mime) => { captureId += 1; send({ type: 'transcribe', audio, mime, request: captureId }); },
    listModels: () => send({ type: 'ai-list-models' }),
    setModel: (model) => send({ type: 'ai-set-model', model }),
    setSetting: (key, value) => {
      state.settings = { ...(state.settings || {}), [key]: value };
      saveSettings(state.settings);
      chatUpdate(state);
    },
    capture: (full) => { captureId += 1; send({ type: 'capture-page', full: !!full, request: captureId }); },
    openLink: (url) => openLink(state, url),
  };
}

/** What the page panel draws: everything except the data only other regions use. */
function panelSig(state) {
  // The assistant page updates itself in place (so typing and scrolling survive); it is built once.
  if (isChatPage(state)) return { page: 'chat' };
  if (state.live && state.page === 'internal' && state.pageName === 'notes') return { page: 'notes' };
  // So does the page you work on a file with; each tab has its own.
  if (WORK_PAGES.has(workPage(state))) return { page: workPage(state), tab: state.activeTab, given: state.given?.url };
  const o = {};
  for (const k of Object.keys(state)) if (!PANEL_EXCLUDE.has(k)) o[k] = state[k];
  if (state.pageName !== 'bookmarks') delete o.bookmarks; // can be thousands
  return o;
}

/** Sky options from live state, falling back to the saved settings. */
function skyOptions(state) {
  const set = shownSettings(state) || {};
  const shared = sharedLook(state);
  let mode = String(shared?.stars || state.starsMode || set.stars || 'still').toLowerCase();
  let comets = !!(shared?.shootingStars ?? state.shootingStars ?? set.shootingStars ?? false);
  let cursor = set.starsFollowCursor !== false;
  // Low power (AUDIT-36): a still sky, no comets, no cursor links: nothing runs.
  // Reduce motion (AUDIT-42) does the same: a still sky, nothing runs. Auto follows the system.
  const reduced = set.reduceMotion === 'On' || (set.reduceMotion !== 'Off' && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  if ((set.lowPower === true || state.savingPower || reduced) && mode !== 'off') { mode = 'still'; comets = false; cursor = false; }
  return { mode, comets, cursor, density: set.skyDensity || '100%', speed: set.skySpeed || 'Normal', cometRate: set.cometRate || 'Normal' };
}

function mountSky(state, add) {
  const first = state.sky && state.sky[0];
  const so = skyOptions(state);
  const shown = shownSettings(state);
  const key = JSON.stringify([
    so.mode, so.comets, so.cursor, shown?.reduceMotion || 'Auto', so.density, so.speed, so.cometRate, !!state.private, starColour(spaceLook(shown, state.activeSpace, !!state.private), !!state.private),
    window.innerWidth, window.innerHeight, interfaceScale(), state.sky ? state.sky.length : 0,
    first ? [first.x, first.y] : 0,
  ]);
  if (!(skyHandle && skyKey === key)) {
    if (skyHandle) skyHandle.destroy();
    skyHandle = createSky(null, {
      stars: state.sky,
      ...(state.live ? { width: window.innerWidth / interfaceScale(), height: window.innerHeight / interfaceScale(), scale: interfaceScale() } : {}),
      mode: so.mode,
      shootingStars: so.comets,
      cursor: so.cursor,
      density: so.density,
      speed: so.speed,
      cometRate: so.cometRate,
      starColor: starColour(spaceLook(shown, state.activeSpace, !!state.private), !!state.private),
      private: state.private,
    });
    skyKey = key;
  }
  skyHandle.recolour();
  window.__skyInfo = () => skyHandle?.info();
  add(skyHandle.canvas);
  // A web page covers the sky; don't animate what nobody can see (AUDIT-34).
  skyHandle.setPaused(state.live === true && state.page === 'web');
}

let renderedTab = null; // the tab the window was last drawn for

function captureFocus(root) {
  const a = document.activeElement;
  const live = a?.closest?.('.deck') ? '.deck' : a?.closest?.('.helm-live') ? '.helm-live' : '';
  if (live) return { live, name: a.getAttribute('aria-label') || a.textContent };
  if (!a || !root.contains(a) || !(a.tagName === 'INPUT' || a.tagName === 'TEXTAREA')) return null;
  // The address field was just put away: it keeps the focus until the next frame.
  if (a.classList.contains('helm-input') && a.style.display === 'none') return null;
  return {
    tag: a.tagName, cls: a.className, ph: a.placeholder, value: a.value,
    start: a.selectionStart, end: a.selectionEnd, page: a.dataset.page,
  };
}

function restoreFocus(root, f) {
  if (!f) return;
  if (f.live) { // a button that is the same one drawn anew, "Pause" that has become "Play" too
    const other = { Play: 'Pause', Pause: 'Play' }[f.name], of = (b) => b.getAttribute('aria-label') || b.textContent;
    const list = [...root.querySelectorAll(`${f.live} button`)];
    (list.find((b) => of(b) === f.name) || list.find((b) => other && of(b) === other))?.focus({ preventScroll: true });
    return;
  }
  const target = [...root.querySelectorAll(f.tag.toLowerCase())]
    .find((e) => e.className === f.cls && e.placeholder === f.ph);
  if (!target) return;
  // Another tab: what was typed belonged to the one before, and the keys go to this page now.
  if (target.classList.contains('helm-input') && f.otherTab) return;
  // Another page while nothing was typed: show its address instead of an empty field.
  if (target.classList.contains('helm-input') && !f.value && target.dataset.page !== f.page) return;
  if (target.classList.contains('helm-input') && target.style.display === 'none') {
    // The address field was being used: show it again, as it was
    target.style.display = 'block';
    const shown = target.parentNode && target.parentNode.querySelector('.helm-display');
    if (shown) shown.style.display = 'none';
  }
  if (target.value !== f.value) target.value = f.value;
  target.focus({ preventScroll: true });
  try { target.setSelectionRange(f.start, f.end); } catch (_) { /* not a text field */ }
}

/**
 * Live mode: ask for a render. Several calls in one task become one render, nothing is drawn if
 * the state is unchanged, and the Helm's address field is never replaced while it is being edited.
 */
export function requestRender(root, state) {
  if (renderQueued) return;
  renderQueued = true;
  Promise.resolve().then(() => {
    renderQueued = false;
    const a = document.activeElement;
    // A redraw while you type is fine: renderShell puts the address field back as it was (text, caret).
    if (signature(state) === lastSignature) return;
    renderShell(root, state);
  });
}

/** Render the whole window for one state (a fixture now, live state later). */
/** Opens a link from our own pages (History, answer sources): a new tab, or this tab, per Settings. */
export function openLink(state, url) {
  if (typeof window.odysseyBridge !== 'function' || !url) return;
  const same = state.settings?.linkTarget === 'Same tab' && state.activeTab;
  window.odysseyBridge(JSON.stringify(same
    ? { type: 'navigate', view: state.activeTab, url }
    : { type: 'open', url }));
}

/** The tabs of the space you are in (Home, Work, Personal); tabs without a space belong to Home. */
/** The enabled extensions you pinned (in the order they were pinned). */
function pinnedExtensions(state) {
  const ids = state.settings?.pinnedExtensions;
  if (!Array.isArray(ids) || !state.extensions) return [];
  return ids.map((id) => state.extensions.find((e) => e.id === id && e.enabled)).filter(Boolean);
}

function isBookmarked(state, url) {
  return !!url && (state.bookmarks || []).some((b) => b.url === url);
}

/** Forgetting can't be undone, so the first click only says what it does. */
function forgetItem(menu, tab, close) {
  const b = el('button', null, 'Forget this site');
  b.setAttribute('role', 'menuitem');
  b.style.cssText = 'border:0;background:none;color:var(--text);font:inherit;font-size:13px;text-align:left;width:100%;min-height:32px;padding:0 12px;display:flex;align-items:center;cursor:pointer;';
  let sure = false;
  b.addEventListener('click', () => {
    if (!sure) {
      sure = true;
      b.textContent = 'Sign out and forget?';
      b.style.color = 'var(--accent)';
      return;
    }
    window.odysseyBridge?.(JSON.stringify({ type: 'forget-site', view: tab.id }));
    close();
  });
  menu.append(b);
}

/** What you can do with the tab that was right-clicked, beside it. A click elsewhere or Esc closes it. */
function tabMenu(root, state, tab) {
  const menu = el('div', 'tab-menu');
  menu.setAttribute('role', 'menu');
  menu.style.cssText = `position:absolute;left:${Math.round(state.tabMenu.x) + 6}px;top:${Math.round(state.tabMenu.y)}px;min-width:150px;padding:4px 0;border-radius:10px;background:var(--surface);box-shadow:var(--shadow-popover);z-index:120;`;
  const close = () => {
    if (!state.tabMenu) return;
    state.tabMenu = null;
    window.removeEventListener('blur', close);
    document.removeEventListener('pointerdown', outside, true);
    document.removeEventListener('keydown', escape, true);
    renderShell(root, state);
  };
  const outside = (e) => { if (!menu.contains(e.target)) close(); };
  const escape = (e) => { if (e.key === 'Escape') { e.preventDefault(); close(); } };
  const item = (label, message, then) => {
    const b = el('button', null, label);
    b.setAttribute('role', 'menuitem');
    b.style.cssText = 'border:0;background:none;color:var(--text);font:inherit;font-size:13px;width:100%;height:32px;padding:0 12px;display:flex;align-items:center;cursor:pointer;';
    b.addEventListener('click', () => {
      if (message) window.odysseyBridge?.(JSON.stringify(message));
      then?.();
      close();
    });
    menu.append(b);
  };
  if (!tab.app) item(tab.pinned ? 'Unpin tab' : 'Pin tab', { type: 'pin-tab', view: tab.id, pinned: !tab.pinned });
  if (/^(https?|file):/.test(tab.url || '')) {
    const now = (state.tabs || []).find((t) => t.id === state.activeTab);
    if (state.split && (state.split.left === tab.id || state.split.right === tab.id)) item('End split view', { type: 'end-split' });
    else if (now && now !== tab && /^(https?|file):/.test(now.url || '')) item('Open beside this page', { type: 'split', view: tab.id });
    item('Duplicate tab', { type: 'duplicate-tab', view: tab.id });
    item(tab.muted ? 'Unmute tab' : 'Mute tab', { type: 'mute-tab', view: tab.id, muted: !tab.muted }, () => { tab.muted = !tab.muted; });
    item('Copy address', null, () => { navigator.clipboard?.writeText(tab.url); });
  }
  if (/^https?:/.test(tab.url || '')) {
    if (state.settings?.syncTabs !== false) for (const d of (state.devices?.items || []).slice(0, 4)) item(`Send to ${d.name}`, { type: 'send-tab', view: tab.id, device: d.id });
    if (!state.bookmarksReadOnly) item(isBookmarked(state, tab.url) ? 'Remove bookmark' : 'Bookmark', { type: 'toggle-bookmark', view: tab.id });
    // Reading needs the page on screen.
    const show = () => { if (state.activeTab !== tab.id) window.odysseyBridge?.(JSON.stringify({ type: 'show', view: tab.id })); };
    item('Reading view', null, () => { show(); window.odysseyBridge?.(JSON.stringify({ type: 'reading-view', view: tab.id })); });
    item('Translate', null, () => { show(); window.odysseyBridge?.(JSON.stringify({ type: 'translate-page', view: tab.id })); });
    item('Picture in picture', { type: 'picture-in-picture', view: tab.id });
    item('Save as picture', { type: 'save-picture', view: tab.id });
    if (!state.bookmarksReadOnly) { // a private window forgets everything anyway
      const site = tab.url.split('/')[2].replace(/:\d+$/, '');
      const on = (state.sitePermissions || []).some((p) => p.kind === 'close' && (site === p.site || site.endsWith(`.${p.site}`)));
      item(on ? 'Keep after closing' : 'Forget on close', { type: 'forget-on-close', view: tab.id, on: !on });
    }
    forgetItem(menu, tab, close);
  }
  const others = (state.tabs || []).some((t) => t.id !== tab.id && !t.pinned && !t.app && (t.space ?? 0) === (tab.space ?? 0));
  if (others) item('Close other tabs', { type: 'close-other-tabs', view: tab.id });
  if (tab.pinned) item('Unpin and close', { type: 'pin-tab', view: tab.id, pinned: false }, () => window.odysseyBridge?.(JSON.stringify({ type: 'close', view: tab.id })));
  // Closing a pinned tab only lets its page go; one whose page is gone has nothing to close.
  if (!(tab.pinned && tab.sleeping)) item('Close tab', { type: 'close', view: tab.id });
  // For a tab low in the trail it moves up, so that its last lines stay in the window.
  const room = window.innerHeight / interfaceScale() - menu.children.length * 32 - 16;
  menu.style.top = `${Math.round(Math.max(8, Math.min(state.tabMenu.y, room)))}px`;
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('keydown', escape, true);
  // A click on the web page lands in another window: our own only loses the focus.
  window.addEventListener('blur', close);
  return menu;
}

/** Two pages side by side (Q-12): our window shows in the gap between them; drag it, or double-click
    for two equal halves. */
function splitHandle(root, state) {
  const handle = el('div', 'split-handle');
  handle.setAttribute('role', 'separator');
  handle.setAttribute('aria-orientation', 'vertical');
  handle.setAttribute('aria-label', 'Between the two pages');
  handle.setAttribute('aria-valuemin', '20');
  handle.setAttribute('aria-valuemax', '80');
  handle.tabIndex = 0;
  handle.append(el('span'));
  const show = (at) => { handle.style.setProperty('--at', at); handle.setAttribute('aria-valuenow', String(Math.round(at * 100))); };
  show(state.split.at);
  let asked = 0;
  const move = (to) => {
    const at = Math.min(0.8, Math.max(0.2, to));
    show(at);
    handle.dataset.at = at;
    // The pages follow once per frame at most.
    if (!asked) asked = requestAnimationFrame(() => { asked = 0; window.odysseyBridge?.(JSON.stringify({ type: 'split-at', at: Number(handle.dataset.at) })); });
  };
  handle.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    handle.setPointerCapture(e.pointerId);
    const area = handle.parentElement.getBoundingClientRect();
    const drag = (m) => move((m.clientX - area.left) / area.width);
    const end = () => { handle.removeEventListener('pointermove', drag); handle.classList.remove('dragging'); };
    handle.classList.add('dragging');
    handle.addEventListener('pointermove', drag);
    handle.addEventListener('pointerup', end, { once: true });
    handle.addEventListener('pointercancel', end, { once: true });
  });
  handle.addEventListener('dblclick', () => move(0.5));
  handle.addEventListener('keydown', (e) => {
    const step = { ArrowLeft: -0.02, ArrowRight: 0.02 }[e.key];
    if (step) { e.preventDefault(); move(Number(handle.style.getPropertyValue('--at')) + step); }
  });
  const area = el('div', 'split-area');
  area.append(handle);
  return area;
}

function tabsInSpace(state) {
  if (!state.tabs) return state.tabs;
  const space = state.activeSpace ?? 0;
  return state.tabs.filter((t) => (t.space ?? 0) === space);
}

export function renderShell(root, state) {
  window.__renderCount += 1;
  lastSignature = signature(state);
  const focused = captureFocus(root);
  if (focused) focused.otherTab = !!renderedTab && !!state.activeTab && renderedTab !== state.activeTab;
  renderedTab = state.activeTab;
  const nodes = [];
  const add = (n) => { if (n) nodes.push(n); };
  regionsUsed = new Set();
  root.classList.toggle('private', !!state.private);
  if (placeStill(root, state)) stillSoon(state);
  root.dataset.overPage = state.page === 'web' ? '1' : '0';
  // Floating trail (a setting): over a page, a website or one of ours, it takes no width and floats above it. On a new tab
  // there is only the sky, which is where it stands anyway.
  const floating = state.live === true && !!state.settings?.floatingRail;
  const floatNow = floating && (state.page === 'web' || state.page === 'internal');
  root.dataset.railFloat = floatNow ? '1' : '0';
  syncNotch(root, state);
  setSearchEngine(state.settings);
  const shown = shownSettings(state);
  const look = spaceLook(shown, state.activeSpace, !!state.private);
  applySavedTheme(look, !!state.private);
  applyInterface(shown, root, !!state.savingPower);
  // A theme sets its own accent; without one, or in a space with its own, the swatch applies.
  if (look.accent && (look.ownAccent || state.private || !resolveTheme(look))) applyAccent(look.accent);
  // Room for an extension's side panel: its width is in window units, our CSS may be scaled.
  root.style.setProperty('--panel', `${(state.sidePanel?.width || 0) / interfaceScale()}px`);
  const railCss = wholePixels((state.rail === 'expanded' ? 264 : 56) * interfaceScale()) / interfaceScale();
  root.style.setProperty('--rail', `${floatNow ? 0 : railCss}px`);
  root.style.setProperty('--rail-w', `${railCss}px`);
  // The page windows sit right of the rail on the screen, so tell Rust the width as drawn (scaled).
  const railWidth = floating ? 0 : Math.round(railCss * interfaceScale());
  if (typeof window.odysseyBridge === 'function' && railWidth !== lastRailWidth) {
    const grow = railWidth > (lastRailWidth ?? 0);
    lastRailWidth = railWidth;
    const send = () => window.odysseyBridge(JSON.stringify({ type: 'set-rail-width', width: railWidth }));
    // The page window jumps at once; when the rail shrinks, wait so the rail's width animation
    // isn't cut off by it.
    if (grow || document.documentElement.dataset.motion === 'off') send();
    else setTimeout(send, cssMs('--dur-slow', 320));
  }

  mountSky(state, add);
  const sideBySide = state.split && state.page === 'web' && [state.split.left, state.split.right].includes(state.activeTab);
  const beside = sideBySide ? (state.split.left === state.activeTab ? state.split.right : state.split.left) : null;
  if (sideBySide) add(region('split', [state.split.left, state.split.right], () => splitHandle(root, state)));
  if (state.sidePanel) {
    // The header above the panel's own window (which starts 76 units down).
    const s = interfaceScale();
    const head = el('div', 'side-head');
    head.style.cssText = `position:absolute;right:0;top:${36 / s}px;width:var(--panel);height:${40 / s}px;box-sizing:border-box;display:flex;align-items:center;justify-content:space-between;padding:0 8px 0 14px;background:var(--surface);font-size:13px;color:var(--text);border-radius:var(--r-row) 0 0 0;z-index:5;`;
    const name = el('span', null, state.sidePanel.name);
    name.style.cssText = 'white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
    const close = el('button', 'side-close', '×');
    close.setAttribute('aria-label', 'Close side panel');
    close.style.cssText = 'border:0;background:none;color:var(--text-soft);font:inherit;font-size:18px;width:28px;height:28px;border-radius:8px;cursor:pointer;flex:none;';
    close.addEventListener('click', () => window.odysseyBridge?.(JSON.stringify({ type: 'side-panel' })));
    head.append(name, close);
    add(head);
  }
  const places = Object.keys(state.places || {}).map(Number);
  // The trail closes up when the window is too low for all tabs.
  const railHeight = Math.round(window.innerHeight / interfaceScale()) - (state.live && state.settings?.floatingRail ? 16 : 0);
  const onPlaceStars = (stars) => {
    const places = { ...(state.settings?.railPlaces || {}) };
    for (const a of stars) {
      if (a.pin) places[a.key] = a.place;
      else {
        a.tab.place = a.place;
        window.odysseyBridge?.(JSON.stringify({ type: 'place-tab', view: a.tab.id, place: a.place }));
      }
    }
    if (stars.some((a) => a.pin)) {
      state.settings = { ...(state.settings || {}), railPlaces: places };
      window.odysseyBridge?.(JSON.stringify({ type: 'save-settings', settings: state.settings }));
    }
    renderShell(root, state);
  };
  const railNode = region('rail', {
    height: railHeight,
    rail: state.rail, tabs: state.tabs ?? state.tabCount, activeTab: state.activeTab,
    activeSpace: state.activeSpace, closed: state.closed, priv: !!state.private,
    spaceNames: [0, 1, 2].map((i) => spaceName(state.settings, i)),
    // The design boards carry sample settings; they keep the design's own shortcuts.
    pins: railPins(state.live ? state.settings : null, state.rail === 'expanded', tabsInSpace(state)),
    pinPlaces: state.settings?.railPlaces, free: !!state.live,
    siteIcons: state.settings?.tabIcons === 'Site icons',
    marks: (state.tabs || []).map((t) => [t.icon || '', !!t.pinned]),
    beside, places,
  }, () => {
  const rail = el('nav', `rail rail-${state.rail}`);
  rail.setAttribute('aria-label', 'Trail');
  if (state.rail === 'collapsed' || state.rail === 'private') {
    const tabs = tabsInSpace(state) || Array.from({ length: state.tabCount || 1 }, (_, i) => ({ id: i + 1 }));
    renderCollapsedRail(rail, {
      pins: railPins(state.live ? state.settings : null, false, tabsInSpace(state)),
      pinPlaces: state.settings?.railPlaces,
      free: !!state.live,
      onPlaceStars,
      siteIcons: state.settings?.tabIcons === 'Site icons',
      height: railHeight,
      beside,
      places,
      onTabMenu: (id, x, y) => {
        state.tabMenu = { id, x, y };
        renderShell(root, state);
      },
      tabs,
      activeTab: state.activeTab ?? 1,
      activeSpace: state.activeSpace ?? 0,
      spaceNames: [0, 1, 2].map((i) => spaceName(state.settings, i)),
      isPrivate: !!state.private,
      onSelectTab: (id) => {
        state.activeTab = id;
        const current = state.tabs?.find((t) => t.id === id);
        if (current?.url && current.url !== 'about:blank' && !current.url.startsWith('constellations://')) {
          state.page = 'web';
          try {
            const u = new URL(current.url);
            state.helm = { kind: 'address', address: { kind: 'web', host: u.host, path: u.pathname } };
          } catch (_) {
            state.helm = { kind: 'address', address: { kind: 'web', host: current.url, path: '' } };
          }
        } else if (current?.url?.startsWith('constellations://')) {
          state.page = 'internal';
          try {
            const u = new URL(current.url);
            state.pageName = u.hostname;
            state.helm = { kind: 'address', address: { kind: 'internal', name: u.hostname } };
          } catch (_) {
            state.helm = { kind: 'empty' };
          }
        } else {
          state.page = 'none';
          state.helm = { kind: 'empty' };
        }
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'show', view: id }));
        }
      },
      onNewTab: () => {
        state.page = 'none';
        state.helm = { kind: 'empty' };
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open', url: '' }));
        } else {
          const nextId = (state.tabs ? Math.max(...state.tabs.map((t) => t.id), 0) : (state.tabCount || 1)) + 1;
          if (state.tabs) {
            state.tabs.push({ id: nextId, title: 'New tab' });
          } else {
            state.tabCount = (state.tabCount || 1) + 1;
          }
          state.activeTab = nextId;
          renderShell(root, state);
        }
      },
      onExpand: () => {
        state.rail = 'expanded';
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          /* the width is sent by renderShell */
        }
      },
      onOpenSettings: () => {
        state.page = 'internal';
        state.pageName = 'settings';
        state.helm = { kind: 'address', address: { kind: 'internal', name: 'settings' } };
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open', url: 'constellations://settings' }));
        }
      },
      onSwitchSpace: (space) => {
        state.activeSpace = space;
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'switch-space', space }));
        }
      },
      onOpenPinnedSite: (name) => {
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open-pinned-site', name }));
        }
      },
    });
  } else if (state.rail === 'expanded') {
    renderExpandedRail(rail, {
      pins: railPins(state.live ? state.settings : null, true),
      pinPlaces: state.settings?.railPlaces,
      free: !!state.live,
      onPlaceStars,
      siteIcons: state.settings?.tabIcons === 'Site icons',
      height: railHeight,
      beside,
      places,
      onTabMenu: (id, x, y) => {
        state.tabMenu = { id, x, y };
        renderShell(root, state);
      },
      tabs: tabsInSpace(state) || [],
      activeTab: state.activeTab ?? 1,
      activeSpace: state.activeSpace ?? 0,
      spaceNames: [0, 1, 2].map((i) => spaceName(state.settings, i)),
      closed: state.closed || [],
      isPrivate: !!state.private,
      onSelectTab: (id) => {
        state.activeTab = id;
        const current = state.tabs?.find((t) => t.id === id);
        if (current?.url && current.url !== 'about:blank' && !current.url.startsWith('constellations://')) {
          state.page = 'web';
          try {
            const u = new URL(current.url);
            state.helm = { kind: 'address', address: { kind: 'web', host: u.host, path: u.pathname } };
          } catch (_) {
            state.helm = { kind: 'address', address: { kind: 'web', host: current.url, path: '' } };
          }
        } else if (current?.url?.startsWith('constellations://')) {
          state.page = 'internal';
          try {
            const u = new URL(current.url);
            state.pageName = u.hostname;
            state.helm = { kind: 'address', address: { kind: 'internal', name: u.hostname } };
          } catch (_) {
            state.helm = { kind: 'empty' };
          }
        } else {
          state.page = 'none';
          state.helm = { kind: 'empty' };
        }
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'show', view: id }));
        }
      },
      onNewTab: () => {
        state.page = 'none';
        state.helm = { kind: 'empty' };
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open', url: '' }));
        } else {
          const nextId = (state.tabs ? Math.max(...state.tabs.map((t) => t.id), 0) : 0) + 1;
          state.tabs.push({ id: nextId, title: 'New tab' });
          state.activeTab = nextId;
          renderShell(root, state);
        }
      },
      onCollapse: () => {
        state.rail = 'collapsed';
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          /* the width is sent by renderShell (after the rail has shrunk) */
        }
      },
      onOpenSettings: () => {
        state.page = 'internal';
        state.pageName = 'settings';
        state.helm = { kind: 'address', address: { kind: 'internal', name: 'settings' } };
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open', url: 'constellations://settings' }));
        }
      },
      onSwitchSpace: (space) => {
        state.activeSpace = space;
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'switch-space', space }));
        }
      },
      onOpenPinnedSite: (name) => {
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open-pinned-site', name }));
        }
      },
    });
  }
  return rail;
  });
  add(railNode);

  // The tab's right-click menu (N-05).
  const menuTab = state.tabMenu && (state.tabs || []).find((t) => t.id === state.tabMenu.id);
  if (menuTab) {
    add(region('tab-menu', { at: state.tabMenu, pinned: !!menuTab.pinned }, () => tabMenu(root, state, menuTab), { enter: true }));
  }

  if (state.page !== 'none') {
    const panelNode = region('panel', panelSig(state), () => {
    const panel = el('section', `page page-${state.page}`);
    const panelKind = `${state.page}:${state.pageName || ''}`;
    if (panelKind !== lastPanelKind) {
      if (lastPanelKind !== null && document.documentElement.dataset.motion !== 'off') panel.classList.add('page-in');
      lastPanelKind = panelKind;
    }
    panel.setAttribute('aria-label', 'Page');
    if (state.pageError) {
      renderErrorPage(panel, state.pageError, () => {
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'reload' }));
        }
      });
    } else if (state.page === 'web' && state.pageHtml) {
      // The fixture's sample website: our own file extracted from design/preview.
      const site = el('div', 'page-site');
      site.innerHTML = state.pageHtml;
      panel.append(site);
    } else if (state.page === 'internal') {
      const pageName = state.pageName || state.helm?.address?.name;
      // Fixtures have no page name and pick by the data they carry; live mode goes by name only.
      const byData = state.live !== true;
      if (pageName === 'history' || (byData && state.history)) {
        let historyView = state.history;
        if (state.live) {
          // Live data arrives as day groups from Rust (AUDIT-09).
          const days = formatDayGroups(Array.isArray(state.history) ? state.history : []);
          const rows = days.flatMap((d) => d.rows);
          const branches = rows.filter((r) => r.branch).length;
          historyView = {
            days,
            searchQuery: state.historyQuery || '',
            side: {
              title: days[0]?.label || 'History',
              summary: rows.length
                ? `${rows.length} ${rows.length === 1 ? 'page' : 'pages'}, ${branches} ${branches === 1 ? 'branch' : 'branches'}.`
                : 'Nothing here yet. Pages you visit will appear on your trail.',
            },
          };
        }
        renderHistory(panel, historyView, {
          onSearch: (q) => {
            state.historyQuery = q;
            if (typeof window.odysseyBridge === 'function') {
              window.odysseyBridge(JSON.stringify(q.trim()
                ? { type: 'search-history', query: q }
                : { type: 'query-history' }));
            }
          },
          onOpen: (url) => openLink(state, url),
          onForget: (id) => {
            if (typeof window.odysseyBridge === 'function') {
              window.odysseyBridge(JSON.stringify({ type: 'forget-visit', id }));
            }
          },
          onClearDay: (dayStart) => {
            if (typeof window.odysseyBridge === 'function') {
              window.odysseyBridge(JSON.stringify({ type: 'clear-history-day', day_start_secs: dayStart }));
            }
          },
        });
      } else if (pageName === 'downloads') {
        const send = (msg) => {
          if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify(msg));
        };
        renderDownloadsPage(panel, { items: state.downloadList || [], query: state.downloadQuery || '', convert: state.convertNote, live: state.downloads, address: downloadAddressOpen, privateFolder: state.privateFolder }, {
          onSearch: (q) => { state.downloadQuery = q; },
          onOpen: (path) => send({ type: 'open-download', path }),
          onShow: (path) => send({ type: 'show-in-folder', path }),
          onConvert: (key) => send({ type: 'convert-file', key }),
          onEdit: (key) => send({ type: 'edit-file', key }),
          onOffice: () => send({ type: 'open', url: 'https://www.libreoffice.org/download/' }),
          onRetry: (key) => send({ type: 'retry-download', key }),
          onResume: (key) => send({ type: 'resume-download', key }),
          onControl: (id, act) => controlDownload(root, state, id, act),
          onAddress: (url, hidden) => send({ type: 'download-address', url, private: hidden }),
          onAddressOpen: (open) => { downloadAddressOpen = open; },
          onRemove: (key) => send({ type: 'remove-download', key }),
          onClear: () => send({ type: 'clear-downloads' }),
          onAddFiles: () => send({ type: 'add-files' }),
          onPrivate: (key) => send({ type: 'private-take', key }),
          onPrivateOpen: () => send({ type: 'private-open' }),
          onPrivateAdd: () => send({ type: 'private-add' }),
          onPrivateBack: (id) => send({ type: 'private-back', id }),
          onPrivateDelete: (id) => send({ type: 'private-delete', id }),
          onPrivateLock: () => { leaveDownloads(state); renderShell(root, state); send({ type: 'query-downloads' }); },
        });
      } else if (pageName === 'notes') {
        renderNotesPage(panel, { onLink: (url) => openLink(state, url) });
      } else if (pageName === 'bookmarks') {
        const send = (msg) => window.odysseyBridge?.(JSON.stringify(msg));
        const say = (text) => { state.bookmarkNote = { text }; renderShell(root, state); };
        renderBookmarksPage(panel, {
          items: state.bookmarks || [], query: state.bookmarkQuery || '', sources: state.bookmarkSources,
          undo: state.bookmarkUndo, readOnly: state.bookmarksReadOnly, note: state.bookmarkNote,
        }, {
          onSearch: (q) => { state.bookmarkQuery = q; },
          onOpen: (url) => openLink(state, url),
          onShow: (path) => send({ type: 'show-in-folder', path }),
          onEdit: (key, title, folder) => send({ type: 'edit-bookmark', key, title, folder }),
          onRemove: (key) => { state.bookmarkNote = null; send({ type: 'remove-bookmark', key }); },
          onUndo: () => send({ type: 'undo-bookmark' }),
          onImport: (source) => { state.bookmarkNote = null; send({ type: 'import-bookmarks', source }); },
          onExport: () => send({ type: 'export-bookmarks' }),
          onFile: (items) => {
            if (!items) { say('That file is too large.'); return; }
            if (!items.length) { say('No bookmarks in that file.'); return; }
            state.bookmarkNote = null;
            // Last part first, as each goes in front; a message has a size limit.
            const parts = [];
            let part = [];
            let bytes = 0;
            for (const i of items) {
              const it = { url: i.url.slice(0, 5000), title: i.title.slice(0, 300), folder: i.folder.slice(0, 100) };
              const n = JSON.stringify(it).length * 3;
              if (part.length && bytes + n > 200000) { parts.push(part); part = []; bytes = 0; }
              part.push(it);
              bytes += n;
            }
            parts.push(part);
            parts.reverse().forEach((p) => send({ type: 'add-bookmarks', items: p }));
          },
        });
      } else if (WORK_PAGES.has(pageName)) {
        const given = state.given?.page === pageName ? state.given : null;
        const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
        const convert = (key) => { send({ type: 'convert-file', key }); send({ type: 'open', url: 'constellations://downloads' }); };
        const entry = (path) => (state.downloadList || []).find((d) => d.path === path);
        (pageName === 'pdf' ? renderPdfPage : renderPicturesPage)(panel, { tab: state.activeTab, tabs: (state.tabs || []).map((t) => t.id), given }, {
          onShow: (path) => send({ type: 'show-in-folder', path }),
          onTaken: () => { state.given = null; },
          canWord: (path) => !!entry(path),
          onWord: (path) => convert(entry(path).key),
          onFromWord: () => convert(null),
        });
      } else if (pageName === 'chat' || pageName === 'ai') {
        renderChatPage(panel, state, chatActions(root, state));
      } else if (pageName === 'settings' || (byData && state.settings)) {
        renderSettings(panel, state, (field, val) => {
          if (field === 'stars') {
            state.starsMode = val.toLowerCase();
          } else if (field === 'shootingStars') {
            state.shootingStars = val;
          } else if (field === 'restoreLook') {
            forgetAppliedTheme();
          } else if (field === 'trail') {
            state.rail = val === 'Wide' ? 'expanded' : 'collapsed';
          }
          renderShell(root, state);
        });
      } else if (pageName === 'extensions') {
        renderExtensionsPage(panel, state.extensions || [], {
          onSidePanel: (id) => {
            if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'side-panel', id }));
          },
          onToggle: (id, enabled) => {
            if (typeof window.odysseyBridge === 'function') {
              window.odysseyBridge(JSON.stringify({ type: 'toggle-extension', id, enabled }));
            }
          },
          onRemove: (id) => {
            if (typeof window.odysseyBridge === 'function') {
              window.odysseyBridge(JSON.stringify({ type: 'remove-extension', id }));
            }
          },
          pinned: state.settings?.pinnedExtensions || [],
          onPin: (id, pin) => {
            const cur = (state.settings?.pinnedExtensions || []).filter((x) => x !== id);
            if (pin) cur.push(id);
            state.settings = { ...(state.settings || {}), pinnedExtensions: cur.slice(-24) };
            saveSettings(state.settings);
            renderShell(root, state);
          },
          onLoadUnpacked: (path) => {
            if (typeof window.odysseyBridge === 'function') {
              window.odysseyBridge(JSON.stringify({ type: 'load-unpacked-extension', path }));
            }
          },
        });
      }
    }
    return panel;
    });
    add(panelNode);
    if (state.dimPage && !state.pageHtml?.includes('rgba(0,0,0,.5)')) {
      add(region('dim', 1, () => {
        const dim = el('div', 'page-dim');
        dim.addEventListener('click', () => leaveAsk(root, state));
        return dim;
      }, { enter: true, exit: true }));
    }
  }

  if (state.private && (state.page === 'none' || state.privateCopy)) {
    add(region('private-copy', state.privateCopy || {}, () => renderPrivateCopy(state.privateCopy || {})));
  } else if (state.page === 'none') {
    add(region('newtab', {
      tabs: (tabsInSpace(state) || []).map((t) => [t.id, t.title, t.url, t.parent]),
      space: state.activeSpace ?? 0,
      activeTab: state.activeTab, newTab: state.newTab, minute: state.minute,
      marks: state.settings?.tabIcons === 'Site icons' ? (state.tabs || []).map((t) => t.icon || '') : 0,
      opts: [state.settings?.showClock, state.settings?.clockFormat, state.settings?.showGreeting,
        state.settings?.greetingName, state.settings?.showTrailHint, state.settings?.wallpaperDim,
        state.settings?.wallpaperBlur, wallpaperVersion()],
    }, () => {
    const wrap = el('div', 'newtab-region');
    wrap.style.display = 'contents';
    spaceMotion(wrap, state.activeSpace ?? 0);
    renderNewTab(wrap, state, (tabId) => {
      state.activeTab = tabId;
      const current = state.tabs?.find((t) => t.id === tabId);
      if (current?.url && current.url !== 'about:blank' && !current.url.startsWith('constellations://')) {
        state.page = 'web';
      } else if (current?.url?.startsWith('constellations://')) {
        state.page = 'internal';
      } else {
        state.page = 'none';
      }
      renderShell(root, state);
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: 'show', view: tabId }));
      }
    });
    return wrap;
    }));
  }

  // Answer card (HelmAnswer board, DESIGN.md §7)
  if (state.answer) {
    add(region('answer', state.answer, () => renderAnswerCard(state.answer, (url) => openLink(state, url), state.answer.live ? () => {
      state.chatOpenId = state.helmChat || null;
      state.helm = state.savedHelm || { kind: 'empty' };
      state.answer = null;
      state.dimPage = false;
      state.helmChat = null;
      window.odysseyBridge?.(JSON.stringify({ type: 'open', url: 'constellations://chat' }));
      renderShell(root, state);
    } : null, () => leaveAsk(root, state)), { enter: true, exit: true, flow: true }));
  }

  // Permission and certificate questions for the tab being shown (AUDIT-21).
  // The assistant's "allow this?" question shows whatever tab it is working in, and so does
  // "couldn't save your password" (it can arrive after you have moved on).
  const prompt = (state.prompts || []).find((p) => p.view === state.activeTab || p.kind === 'agent-confirm' || p.kind === 'vault-error' || p.kind === 'arrived' || p.kind === 'many-deleted' || p.kind === 'run-file');
  if (prompt) {
    add(region('prompt', prompt, () => renderPromptCard(prompt, (answer) => {
      // The same error twice reuses the card on screen, so close every error card.
      state.prompts = state.prompts.filter((p) => p !== prompt && !(prompt.kind === 'vault-error' && p.kind === 'vault-error'));
      // An error card has nothing to answer.
      if (prompt.kind === 'note-kept') {
        if (answer) { wantNote(prompt.id); window.odysseyBridge?.(JSON.stringify({ type: 'open', url: 'constellations://notes' })); }
      } else if (typeof window.odysseyBridge === 'function' && prompt.kind !== 'vault-error') {
        const msgs = {
          permission: { type: 'answer-permission', request: prompt.request, allow: answer },
          certificate: { type: 'answer-certificate', request: prompt.request, proceed: answer },
          'save-login': { type: 'answer-save-login', request: prompt.request, action: answer },
          'fill-choice': { type: 'answer-fill', request: prompt.request, id: answer },
          'agent-confirm': { type: 'agent-answer', request: prompt.request, allow: !!answer },
          arrived: { type: 'arrived-tab', id: prompt.id, what: answer },
          'many-deleted': { type: 'device-deletes', delete: !!answer },
          'run-file': { type: 'answer-run-file', request: prompt.request, action: answer },
          'note-ask': { type: 'answer-note', keep: !!answer },
        };
        window.odysseyBridge(JSON.stringify(msgs[prompt.kind]));
      }
      renderShell(root, state);
    }), { enter: true, exit: true, flow: true }));
  }

  // Helm toolbar. The download ring follows the active download (AUDIT-05).
  const activeDl = (state.downloads || []).find((d) => d.active);
  const recentlyDone = !activeDl && state.dlDoneAt && Date.now() - state.dlDoneAt < 1200;
  // Live: the download button stays while there is something to see (running, or finished and not cleared yet).
  const shownDls = state.live ? (state.downloads || []).filter((d) => !d.dismissed) : (state.downloads || []);
  const keepBtn = state.live && shownDls.length > 0;
  let helm = state.helm?.kind === 'address' && isBookmarked(state, state.helm.address?.url)
    ? { ...state.helm, bookmarked: true } : state.helm;
  if (helm?.kind === 'address' && places.includes(state.activeTab)) helm = { ...helm, located: true };
  const helmState = (activeDl || recentlyDone || keepBtn) && helm?.kind === 'address'
    ? { ...helm, download: activeDl ? (activeDl.progress ?? 0) : 1, downloadDone: !activeDl && !!recentlyDone, downloadCount: shownDls.length }
    : (helm || { kind: 'empty' });
  // The ring's progress is updated in place below (so it can animate), not by rebuilding the Helm.
  const goesOn = state.live ? looks(goings(state)) : [];
  const redraw = () => renderShell(root, state);
  const openDownloads = () => { state.deckOpen = false; state.downloadsOpen = !state.downloadsOpen; redraw(); };
  const helmSig = { ...helmState, goesOn: goesOn[0], deck: !!state.deckOpen, download: helmState.download != null ? 'ring' : null, downloadDone: !!helmState.downloadDone };
  add(region('helm', helmSig, () => renderHelm(helmState, {
    onBack: () => {
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: 'back', view: state.activeTab }));
      }
    },
    onForward: () => {
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: 'forward', view: state.activeTab }));
      }
    },
    onReload: () => {
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: 'reload', view: state.activeTab }));
      }
    },
    onShowTab: (view) => {
      window.odysseyBridge?.(JSON.stringify({ type: 'show', view }));
    },
    onSuggest: (query) => {
      if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'suggest', query }));
    },
    onNavigate: (target) => {
      const url = typeof target === 'string' ? target : (target?.url || '');
      if (!url) return;
      if (typeof window.odysseyBridge === 'function') {
        if (state.activeTab) {
          window.odysseyBridge(JSON.stringify({ type: 'navigate', view: state.activeTab, url }));
        } else {
          window.odysseyBridge(JSON.stringify({ type: 'open', url }));
        }
      }
    },
    onOpenDownloads: openDownloads,
    live: state.live ? () => renderLive(state, { redraw, onDownloads: openDownloads, onDeck: () => { state.deckOpen = !state.deckOpen; state.downloadsOpen = false; redraw(); } }) : null,
    onToggleAsk: () => toggleAsk(root, state),
    canAsk: () => !!state.aiConfig?.provider && state.aiConfig.provider !== 'none',
    onAsk: (question) => {
      state.dimPage = true;
      state.aiOrigin = 'helm';
      // Your question stays above the answer; the footer comes only when the answer is complete.
      state.answer = {
        live: true,
        question,
        text: '',
        steps: [],
        sources: [],
        done: false,
        footer: state.aiConfig?.provider === 'odysseus'
          ? 'Answered by your Odysseus server'
          : (state.aiConfig?.provider === 'cloud'
            ? 'Answered by Cloud AI'
            : (state.aiConfig?.provider === 'local' ? 'Answered by local AI' : 'AI not configured')),
      };
      // The box empties so you can follow up.
      state.helm = { kind: 'asking', question: '' };
      renderShell(root, state);
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: 'ai-ask', prompt: question, chat: state.helmChat || null }));
      }
    },
  })));

  // What goes on, with all its buttons
  if (state.deckOpen && state.live) {
    add(region('deck', looks(goings(state, true)), () => renderDeck(state, { redraw, onDownloads: openDownloads, onClose: () => { state.deckOpen = false; redraw(); focusLive(root); } }), { enter: true, exit: true, flow: true }));
  }
  if (state.films && state.live) {
    if (renderedTab !== state.activeTab && renderedTab != null) state.films = null;
    else add(region('films', state.films, () => renderFilms(state, () => { state.films = null; redraw(); focusLive(root); }), { enter: true, exit: true, flow: true }));
  }
  if (goesOn[0]?.kind === 'uses') add(region('live-sign', goesOn[0], () => renderSign(state, redraw), { enter: true }));

  // Downloads popover (Browsing board)
  if (state.downloadsOpen && shownDls.length) {
    add(region('downloads', shownDls.map((d) => ({ ...d })), () => renderDownloadsPopover(shownDls, {
      live: state.live === true,
      onClose: () => { state.downloadsOpen = false; renderShell(root, state); },
      onInstall: (id) => {
        const d = state.downloads.find((x) => x.id === String(id));
        if (d) d.offer = false;
        if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'install-extension', id: String(id) }));
        renderShell(root, state);
      },
      onShow: (path) => {
        if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'show-in-folder', path }));
      },
      onRetry: (id) => {
        if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'retry-download', id: String(id) }));
        const d = state.downloads.find((x) => x.id === String(id));
        if (d) d.dismissed = true;
        renderShell(root, state);
      },
      onAll: () => {
        state.downloadsOpen = false;
        if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'open', url: 'constellations://downloads' }));
        renderShell(root, state);
      },
      onHash: (id) => {
        if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'hash-download', id: String(id) }));
      },
      onDismiss: (id) => { const d = state.downloads.find((x) => x.id === String(id)); if (d) d.dismissed = true; renderShell(root, state); },
      onClear: () => { for (const d of state.downloads) if (!d.active) d.dismissed = true; renderShell(root, state); },
      onResume: (id) => {
        if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify({ type: 'resume-download', id: String(id) }));
        const d = state.downloads.find((x) => x.id === String(id));
        if (d) d.dismissed = true;
        renderShell(root, state);
      },
      onControl: (id, action) => controlDownload(root, state, id, action),
      onOpen: (path) => {
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'open-download', path }));
        }
      },
    }), { enter: true, exit: true, flow: true }));
  }

  if (floatNow && state.settings?.showGuideBar !== false) {
    add(region('rail-grip', 1, () => {
      const grip = el('div', 'rail-grip');
      grip.append(el('span'));
      return grip;
    }));
  }
  if (HIDERS.helm.auto && state.live && state.settings?.showGuideBar !== false) {
    add(region('notch-grip', 1, () => {
      const grip = el('div', 'notch-grip');
      grip.append(el('span'));
      return grip;
    }));
    add(region('helm-grip', 1, () => {
      const grip = el('div', 'helm-grip');
      grip.append(el('span'));
      return grip;
    }));
  }
  const pinnedExts = pinnedExtensions(state);
  add(region('notch', {
    count: state.live ? (state.page === 'web' ? state.shields ?? 0 : 0) : state.shields ?? 0,
    open: !!state.shieldsOpen,
    pinned: pinnedExts.map((e) => [e.id, e.name, !!e.icon]),
    buttons: state.settings?.windowButtons || 'Default',
  }, () =>
    notch(
      // Live: only a web page has a count (AUDIT-25).
      state.live ? (state.page === 'web' ? state.shields ?? 0 : 0) : state.shields ?? 0,
      () => {
        state.shieldsOpen = !state.shieldsOpen;
        renderShell(root, state);
      },
      () => {
        if (state.live) {
          // A real tab: the Extensions page opens in a new tab (or switches to the one that is open).
          window.odysseyBridge?.(JSON.stringify({ type: 'open', url: 'constellations://extensions' }));
          return;
        }
        state.page = 'internal';
        state.pageName = 'extensions';
        state.helm = { kind: 'address', address: { kind: 'internal', name: 'extensions' } };
        renderShell(root, state);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({ type: 'get-extensions' }));
        }
      },
      !document.documentElement.classList.contains('fixture'),
      pinnedExts,
      state.settings?.windowButtons || 'Default'
    )
  ));

  if (state.shieldsOpen) {
    add(region('shields', { c: state.shields, e: state.shieldsEnabled, h: state.helm?.address?.host }, () => renderShieldsPanel(state, () => {
      state.shieldsOpen = false;
      renderShell(root, state);
    }), { enter: true, exit: true, flow: true }));
  }

  for (const k of [...regionCache.keys()]) if (!regionsUsed.has(k)) regionCache.delete(k);
  reconcile(root, nodes);
  const ring = root.querySelector('.helm-dl-progress');
  if (ring && helmState.download != null) {
    const d = 69.1 * Math.max(0, Math.min(1, helmState.download));
    ring.setAttribute('stroke-dasharray', `${d.toFixed(1)} ${(69.1 - d).toFixed(1)}`);
  }
  paintLoading(!!state.isLoading && state.page === 'web');
  if (state.live) {
    tickDeck(root, state, () => root.dataset.helm !== 'hidden' || !!state.deckOpen);
    const read = root.querySelector('.helm-read rect'), share = readShare(state);
    if (read) { read.parentNode.classList.toggle('on', share > .02 && !state.isLoading); read.setAttribute('stroke-dasharray', `${((share || 0) * 100).toFixed(1)} 100`); }
  }
  restoreFocus(root, focused);
  watchOverlays(root, state);
}

// --- Auto-hide of the notch and the Helm over web pages (AUDIT-28) -----------------------------
// Over a web page the notch would cover the page's own top-right controls and the Helm its bottom.
// Each shows for a moment after the page appears, slides away, and comes back while the pointer is
// on its thin strip (or, for the Helm, while you type, ask, or a download is open). While one
// moves, the hole it has in the page window follows it frame by frame, so the page shows through
// as it goes: the slide is visible instead of a black box vanishing.
// Exported for the live checks only.
export const HIDERS = {
  notch: { auto: false, hidden: false, timer: 0, hover: false, edge: false, showMs: 2500, hideAfterMs: 700, sel: '.notch, .notch-grip' },
  helm: { auto: false, hidden: false, timer: 0, hover: false, edge: false, showMs: 4500, hideAfterMs: 1200, sel: '.helm, .helm-grip' },
  // The floating trail, also over our own pages; only the setting's CSS moves it, so "hidden" means nothing otherwise.
  rail: { auto: false, hidden: false, timer: 0, hover: false, edge: false, showMs: 3000, hideAfterMs: 900, sel: '.rail, .rail-grip, .tab-menu, .closed-preview-card' },
};
let railBusy = false;
let lastRailKey = '';
let helmBusy = false;
let hiderWired = false;
let lastHelmUrlKey = '';
let onWeb = false;
let shellRoot = null;

function setHidden(name, hidden) {
  const h = HIDERS[name];
  h.hidden = hidden;
  shellRoot.dataset[name] = hidden ? 'hidden' : 'shown';
  if (name === 'helm') helmOver(!hidden);
  // With motion off nothing animates, so the hole has to be told here.
  clearTimeout(overlayTimer);
  overlayTimer = setTimeout(settleOverlays, 30);
}

/** The card was closed: the keyboard goes back to where it was opened. */
const focusLive = (root) => requestAnimationFrame(() => root.querySelector('.helm-live-name')?.focus());

let helmSaid = false;
/** Pages lift what they keep at their bottom while the Helm lies there (page_lift.js). */
function helmOver(on) {
  const helm = shellRoot.querySelector('.helm');
  let room = null;
  if (on && onWeb && helm && !(shellRoot.dataset.helmAt || '').startsWith('top')) {
    // Where it stands when it is there, not where it is on its way.
    const r = helm.getBoundingClientRect();
    const way = new DOMMatrixReadOnly(getComputedStyle(helm).transform);
    room = [r.left - way.m41, r.top - way.m42, r.right - way.m41, r.bottom - way.m42].map(Math.round);
  }
  if (!room && !helmSaid) return;
  helmSaid = !!room;
  window.odysseyBridge?.(JSON.stringify({ type: 'helm-over', room }));
}

function scheduleHide(name, ms) {
  const h = HIDERS[name];
  clearTimeout(h.timer);
  h.timer = setTimeout(() => {
    const busy = (name === 'helm' && helmBusy) || (name === 'rail' && railBusy);
    if (h.auto && !h.hover && !h.edge && !h.typing && !busy) setHidden(name, true);
  }, ms);
}

/** The pointer is at the top-right corner ("top"), the bottom edge ("bottom"), on the page ("page",
 * Linux only) or none of these (""): from Rust. */
export function edgeHover(zone) {
  if (!shellRoot) return;
  const want = { notch: zone === 'top', helm: zone === 'bottom', rail: zone === 'left' };
  for (const name of Object.keys(HIDERS)) {
    const h = HIDERS[name];
    // Linux: Chromium can miss the pointer leaving a guide line for the page, so Rust says it.
    if (zone === 'page' && h.hover) {
      h.hover = false;
      if (name === 'helm') dim(shellRoot);
      if (h.auto) scheduleHide(name, h.hideAfterMs);
    }
    if (want[name] === h.edge) continue;
    h.edge = want[name];
    if (!h.auto) continue;
    if (h.edge) { clearTimeout(h.timer); setHidden(name, false); } else scheduleHide(name, h.hideAfterMs);
  }
}

let edgeWatching = '';
function watchEdges(on, helm = '') {
  const now = JSON.stringify({ type: 'edge-watch', on, helm });
  if (now === edgeWatching) return;
  edgeWatching = now;
  if (typeof window.odysseyBridge === 'function') window.odysseyBridge(now);
}

/** Bring the Helm back (Ctrl+L, typing, a new address) and let it hide again later. */
export function revealHelm() {
  if (!shellRoot || !HIDERS.helm.auto) return;
  setHidden('helm', false);
  scheduleHide('helm', HIDERS.helm.showMs);
}

function syncNotch(root, state) {
  shellRoot = root;
  onWeb = state.live === true && state.page === 'web';
  if (!onWeb && helmSaid) helmOver(false);
  const calm = state.live === true && !state.shieldsOpen
    && !(state.prompts || []).some((p) => p.view === state.activeTab || p.kind === 'vault-error' || p.kind === 'arrived' || p.kind === 'many-deleted' || p.kind === 'run-file');
  helmBusy = state.helm?.kind === 'asking' || !!state.answer || !!state.downloadsOpen || !!state.deckOpen || !!state.films;
  const railWasBusy = railBusy;
  railBusy = !!state.tabMenu; // its menu is open
  if (!hiderWired && state.live) {
    hiderWired = true;
    for (const name of Object.keys(HIDERS)) {
      const h = HIDERS[name];
      const near = (n) => n && n.closest && n.closest(h.sel);
      const enter = () => {
        h.hover = true;
        clearTimeout(h.timer);
        if (h.auto) setHidden(name, false);
      };
      // A bar that is away comes back for its guide line, or for a pointer that moves onto it.
      // Sliding down, it can pass under a resting pointer; Chromium reports that as `pointerover`
      // and a `pointermove` without movement, and it would come back up again and again.
      root.addEventListener('pointerover', (e) => {
        if (near(e.target) && (!h.hidden || e.target.closest(`.${name}-grip`))) enter();
      });
      root.addEventListener('pointermove', (e) => {
        if (h.hidden && (e.movementX || e.movementY) && near(e.target)) enter();
      });
      root.addEventListener('pointerout', (e) => {
        if (!near(e.target) || near(e.relatedTarget)) return;
        h.hover = false;
        if (h.auto) scheduleHide(name, h.hideAfterMs);
      });
    }
    // Typing in the address bar keeps the Helm up.
    root.addEventListener('focusin', (e) => {
      if (e.target.closest && e.target.closest('.helm')) {
        HIDERS.helm.typing = true;
        clearTimeout(HIDERS.helm.timer);
        if (HIDERS.helm.auto) setHidden('helm', false);
      }
    });
    root.addEventListener('focusout', (e) => {
      if (e.target.closest && e.target.closest('.helm')) {
        HIDERS.helm.typing = false;
        if (HIDERS.helm.auto) scheduleHide('helm', HIDERS.helm.hideAfterMs);
      }
    });
  }
  // A redraw can replace the address field while it has focus (no focusout then): don't stay "typing".
  const fa = document.activeElement;
  if (HIDERS.helm.typing && !(fa && fa.closest && fa.closest('.helm'))) {
    HIDERS.helm.typing = false;
    if (HIDERS.helm.auto) scheduleHide('helm', HIDERS.helm.hideAfterMs);
  }
  for (const [name, h] of Object.entries(HIDERS)) {
    const want = calm && (onWeb || (name === 'rail' && root.dataset.railFloat === '1'));
    if (want === h.auto) continue;
    h.auto = want;
    clearTimeout(h.timer);
    setHidden(name, false);
    if (want) scheduleHide(name, h.showMs); // visible for a moment when the page appears
  }
  watchEdges(HIDERS.rail.auto, HIDERS.rail.auto ? state.settings?.helmPosition || 'Bottom' : '');
  if (HIDERS.helm.auto) {
    if (helmBusy) {
      setHidden('helm', false);
    }
    // A new address or tab: show the Helm for a moment.
    const a = state.helm?.address;
    const key = `${state.activeTab}|${a ? `${a.host || ''}${a.path || ''}${a.name || ''}` : ''}`;
    if (key !== lastHelmUrlKey) {
      lastHelmUrlKey = key;
      revealHelm();
    }
  }
  if (HIDERS.rail.auto) {
    // Another tab, or one more or less: show the floating trail for a moment.
    const railKey = `${state.activeTab}|${state.tabs?.length ?? 0}`;
    if (railKey !== lastRailKey || (railWasBusy && !railBusy)) {
      lastRailKey = railKey;
      setHidden('rail', false);
      scheduleHide('rail', HIDERS.rail.showMs);
    }
  }
}

// --- Overlays over the page (AUDIT-06) ---------------------------------------------------
// Page windows cover our UI, so each open popover or card tells Rust where it is and a hole is
// cut there. A DOM observer keeps it current for things drawn outside renderShell (find bar,
// hover previews).
const OVERLAY_SELECTOR = '.live-sign, .deck, .deck-hint, .tab-menu, .helm-suggest, .notch-grip, .downloads-popover, .answer-card, .shields-popover, .find-bar, .closed-preview-card, .permission-card, .helm, .helm-grip, #app[data-rail-float="1"] .rail, .rail-grip';
let overlayObserver = null;
let lastOverlayJson = '{"rects":[]}';
let lastNotchHeight = 34;
let lastNotchWidth = 224;
let overlayTimer = 0;

/** A computed colour as [r, g, b, a], or null ("color(srgb …)", as color-mix gives, is in shares of 1). */
function rgba(css) {
  const n = (css.match(/-?[\d.]+/g) || []).map(Number);
  if (css.startsWith('color(srgb ')) return [n[0] * 255, n[1] * 255, n[2] * 255, n[3] ?? 1];
  return css.startsWith('rgb') && n.length >= 3 ? [n[0], n[1], n[2], n[3] ?? 1] : null;
}

/** The colour an element has at its edge, line around it included: the engine smooths its corners over
    a page with it (Q-52). Null if it isn't one plain colour. */
export function edgeColour(e) {
  const st = getComputedStyle(e);
  const base = rgba(st.backgroundColor);
  if (!base || base[3] < 1) return null;
  const ring = parseFloat(st.borderTopWidth) > 0 ? rgba(st.borderTopColor)
    : /inset/.test(st.boxShadow) ? rgba(st.boxShadow) : null;
  const a = ring ? ring[3] : 0;
  return [0, 1, 2].map((i) => Math.round(base[i] * (1 - a) + (ring ? ring[i] : 0) * a));
}

function reportOverlays(moving = false) {
  if (typeof window.odysseyBridge !== 'function') return;
  const fine = (n) => Math.round(n * 100) / 100; // whole ones miss the drawn edge on a scaled screen
  const rects = [...document.querySelectorAll(OVERLAY_SELECTOR)].map((e) => {
    const r = e.getBoundingClientRect();
    // As drawn: scaled with the interface, and never rounder than half the box.
    const css = (e.drawnRadius ?? (parseFloat(getComputedStyle(e).borderTopLeftRadius) || 0)) * interfaceScale();
    const radius = Math.min(css, r.width / 2, r.height / 2);
    return { x: fine(r.left), y: fine(r.top), width: fine(r.width), height: fine(r.height), radius: fine(radius), colour: radius >= 2 ? edgeColour(e) : null, ...(e.classList.contains('live-sign') ? { always: true } : {}) };
  }).filter((r) => r.width > 0 && r.height > 0);
  // How much of the notch is showing (it slides away): the page window's notch hole follows.
  const notch = document.querySelector('.notch');
  if (notch) {
    const bottom = notch.getBoundingClientRect().bottom;
    // Slid away: no hole at all (0.01 tells Rust). The line you can hover is its own tiny hole.
    const h = bottom <= 1 ? 0.01 : fine(bottom);
    const box = notch.getBoundingClientRect();
    document.documentElement.style.setProperty('--notch-w', `${Math.round(box.width)}px`);
    // From the window's right edge as Rust counts it, in whole units.
    const w = fine(innerWidth - box.left);
    if (h !== lastNotchHeight || w !== lastNotchWidth) {
      lastNotchHeight = h;
      lastNotchWidth = w;
      (window.__notchHeights = window.__notchHeights || []).push(h);
      window.odysseyBridge(JSON.stringify({ type: 'set-notch-height', height: h, width: w }));
    }
  }
  const app = document.getElementById('app');
  const json = JSON.stringify({ rects, around: app && edgeColour(app), size: interfaceScale(), moving });
  if (json === lastOverlayJson) return;
  lastOverlayJson = json;
  window.odysseyBridge(`{"type":"set-overlay-rects",${json.slice(1)}`);
}

/** The nearest length in whole window units that is whole pixels on a scaled screen too. Page windows
    start only there, so our own side of the edge has to as well (F1). */
function wholePixels(length) {
  const near = Math.round(length);
  const whole = (n) => Math.abs(n * devicePixelRatio - Math.round(n * devicePixelRatio)) < 0.01;
  return [0, -1, 1, -2, 2].map((d) => near + d).filter(whole)
    .sort((a, b) => Math.abs(a - length) - Math.abs(b - length))[0] ?? near;
}

/** After a change that isn't an animation; one that is running reports by itself. */
function settleOverlays() {
  if (!trackingOverlays && !springsMove()) reportOverlays();
}

// While a card animates its rectangle moves every frame: keep the hole glued to it.
let trackingOverlays = false;
function trackOverlayAnimations() {
  if (trackingOverlays) return;
  trackingOverlays = true;
  let frames = 0;
  const tick = () => {
    // The notch is tracked too: its hole height follows it while it slides. The trail's width slides
    // on #app itself (motion.css).
    const animating = frames < 120
      && [...document.querySelectorAll(`${OVERLAY_SELECTOR}, .notch, #app`)].some((e) => e.getAnimations().length > 0);
    if (animating) reportOverlays(true);
    frames += 1;
    if (animating) {
      requestAnimationFrame(tick);
    } else {
      trackingOverlays = false;
      reportOverlays(springsMove());
    }
  };
  requestAnimationFrame(tick);
}

function watchOverlays(root, state) {
  if (!state.live) return;
  window.__overlayRects = () => JSON.parse(lastOverlayJson).rects;
  if (!overlayObserver) {
    overlayObserver = new MutationObserver(() => {
      clearTimeout(overlayTimer);
      overlayTimer = setTimeout(settleOverlays, 30);
    });
    overlayObserver.observe(root, { childList: true, subtree: true });
    onSprings(() => reportOverlays(springsMove()));
    jelly(root);
    watchScrollbars(root);
    root.addEventListener('animationstart', trackOverlayAnimations, true);
    root.addEventListener('transitionrun', (e) => { if (!e.propertyName.startsWith('--light')) trackOverlayAnimations(); }, true);
    window.addEventListener('resize', () => { clearTimeout(overlayTimer); overlayTimer = setTimeout(() => { settleOverlays(); if (helmSaid) helmOver(true); }, 60); });
  }
  clearTimeout(overlayTimer);
  overlayTimer = setTimeout(settleOverlays, 30);
}

export function renderShieldsPanel(state, onClose) {
  const panel = el('div', 'shields-popover');
  panel.style.cssText = 'position:absolute;top:42px;right:12px;width:280px;border-radius:var(--r-popover);background:var(--surface);box-shadow:var(--shadow-popover);padding:16px;z-index:200;display:flex;flex-direction:column;gap:12px;';

  const header = el('div');
  header.style.cssText = 'display:flex;align-items:center;justify-content:space-between;';
  const title = el('div', null, 'Shields');
  title.style.cssText = 'font-size:15px;font-weight:600;color:var(--text-strong);';
  const close = el('button', null, '✕');
  close.style.cssText = 'color:var(--text-soft);cursor:pointer;font-size:13px;';
  close.addEventListener('click', onClose);
  header.append(title, close);

  const blockedRow = el('div');
  blockedRow.style.cssText = 'display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:8px;background:var(--w-field);';
  const countText = el('div', null, `${state.shields ?? 0} ads & trackers blocked`);
  countText.style.cssText = 'font-size:13.5px;color:var(--text);';
  blockedRow.append(countText);

  const host = state.helm?.address?.host || 'this site';
  const toggleRow = el('div');
  toggleRow.style.cssText = 'display:flex;align-items:center;justify-content:space-between;padding:4px 0;';
  const label = el('div');
  label.style.cssText = 'font-size:13.5px;color:var(--text-soft);';
  label.textContent = `Shields for ${host}`;

  const switchBtn = el('button', 'shields-toggle-btn');
  const isEnabled = state.shieldsEnabled !== false;
  switchBtn.style.cssText = `width:42px;height:24px;border-radius:12px;background:${isEnabled ? 'var(--accent)' : 'var(--w-toggle-off)'};position:relative;cursor:pointer;transition:background 0.15s;`;
  const knob = el('span');
  knob.style.cssText = `position:absolute;top:3px;${isEnabled ? 'right:3px;' : 'left:3px;'}width:18px;height:18px;border-radius:9px;background:${isEnabled ? 'var(--toggle-knob, var(--white))' : 'var(--white)'};transition:all 0.15s;display:block;`;
  switchBtn.append(knob);
  switchBtn.addEventListener('click', () => {
    state.shieldsEnabled = !isEnabled;
    if (typeof window.odysseyBridge === 'function') {
      window.odysseyBridge(JSON.stringify({ type: 'toggle-shields-exception', host }));
    }
    onClose();
  });
  toggleRow.append(label, switchBtn);

  const footer = el('div', null, 'EasyList & EasyPrivacy active');
  footer.style.cssText = 'font-size:12px;color:var(--text-muted);border-top:1px solid var(--w-trail);padding-top:8px;';

  panel.append(header, blockedRow, toggleRow, footer);
  return panel;
}
