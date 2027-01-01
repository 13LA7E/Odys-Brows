// What goes on in the tabs, in the Helm and its card: the camera and the microphone, what plays, downloads, how far an article is
// read, a page in another language. The same things, words and order as in the phone's pill (android/.../MainActivity.kt, `goings`).

const NS = 'http://www.w3.org/2000/svg';
const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };
const svg = (tag, attrs, ...kids) => { const n = document.createElementNS(NS, tag); for (const k in attrs) n.setAttribute(k, attrs[k]); n.append(...kids); return n; };
const SIGNS = {
  camera: 'M4 7h11v10H4zM15 11l5-3v8l-5-3', voice: 'M9 6a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0zM6 11a6 6 0 0 0 12 0M12 17v4', halt: 'M7 7h10v10H7z',
  play: 'M8 5v14l11-7z', pause: 'M9 6v12M15 6v12', next: 'M6 6l8 6-8 6zM18 6v12', previous: 'M18 6l-8 6 8 6zM6 6v12',
  back10: 'M4 5v5h5M4.5 10a8 8 0 1 1-.4 4', on10: 'M20 5v5h-5M19.5 10a8 8 0 1 0 .4 4', save: 'M12 4v11m0 0l-4-4m4 4l4-4M5 20h14', globe: 'M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c5 5 5 13 0 18c-5-5-5-13 0-18',
  page: 'M6 3h9l4 4v14H6zM9 11h7M9 15h7', forward: 'M9 6l6 6-6 6', close: 'M6 6l12 12M18 6L6 18',
};
const sign = (name, size = 18) => {
  const s = svg('svg', { width: size, height: size, viewBox: '0 0 24 24', fill: name === 'play' || name === 'halt' ? 'currentColor' : 'none', stroke: 'currentColor', 'stroke-width': 1.6, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' }, svg('path', { d: SIGNS[name] }));
  if (name.endsWith('10')) { const t = svg('text', { x: 12, y: 15.4, 'text-anchor': 'middle', 'font-size': 8, 'font-weight': 600, fill: 'currentColor', stroke: 'none' }); t.textContent = '10'; s.append(t); }
  return s;
};
const post = (m) => window.odysseyBridge?.(JSON.stringify(m));
const press = (view, what, frame = '', by = 0) => post({ type: 'live-do', view, press: what, frame, by });

// --- What the shell says (live.js gives every message here first) ---

const of = (state, view) => ((state.goes ??= {})[view] ??= { media: {}, uses: 0 });
/** True when it was about this, and something has to be drawn again. */
export function deckHears(state, msg) {
  if (msg.type === 'films') { state.films = msg; state.deckOpen = false; return true; }
  if (!/^(live-|closed$)/.test(msg.type)) return false;
  if (msg.type === 'closed') { if (state.goes) delete state.goes[msg.view]; return false; }
  const g = of(state, msg.view);
  if (msg.type === 'live-gone') { g.media = {}; g.frames = {}; g.uses = 0; g.holds = false; g.read = null; g.language = ''; g.cover = ''; g.passed = false; }
  else if (msg.type === 'live-media') { if (msg.media) g.media[msg.frame] = { ...msg.media, heard: performance.now() }; else delete g.media[msg.frame]; }
  else if (msg.type === 'live-read') { g.read = msg.read; g.left = msg.left; }
  else if (msg.type === 'live-passed') g.passed = true;
  else if (msg.type === 'live-language') g.language = msg.name;
  else if (msg.type === 'live-cover') g.cover = msg.cover || '';
  else if (msg.type === 'live-uses') { (g.frames ??= {})[msg.frame] = msg.uses; g.uses = Object.values(g.frames).reduce((a, b) => a | b, 0); if (!g.uses) g.holds = false; }
  else return false;
  return true;
}

const place = (m) => { const at = m.at + (m.going ? (performance.now() - m.heard) / 1000 * (m.rate || 1) : 0); return m.length ? Math.min(at, m.length) : at; };
const host = (tab) => { try { return new URL(tab.url).hostname.replace(/^www\./, ''); } catch { return ''; } };
const clock = (s) => { s = Math.max(0, Math.round(s)); const p = (n) => String(n).padStart(2, '0'); return s >= 3600 ? `${Math.floor(s / 3600)}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}` : `${Math.floor(s / 60)}:${p(s % 60)}`; };
const using = (n) => (n === 1 ? 'Camera in use' : n === 2 ? 'Microphone in use' : 'Camera and microphone in use');

/** Everything that goes on, what matters most first. `all`: for the card, which also says what the Helm only hints at. */
export function goings(state, all = false) {
  const list = [], tabs = state.tabs || [], goes = state.goes || {}, active = state.activeTab;
  const play = (id) => Object.entries(goes[id]?.media || {}).filter(([, m]) => !m.ended).sort((a, b) => b[1].going - a[1].going || b[1].weight - a[1].weight)[0];
  // First, and never left out: somebody is being seen or heard.
  for (const t of tabs) if (goes[t.id]?.uses) list.push({ kind: 'uses', view: t.id, uses: goes[t.id].uses, title: using(goes[t.id].uses), note: state.private ? 'A private tab' : host(t), holds: !!goes[t.id].holds });
  // The page in front before the others, and what runs before what stands still.
  const found = tabs.map((t) => [t, play(t.id)]).filter(([, p]) => p && (p[1].going || p[1].at > 0)).sort((a, b) => b[1][1].going - a[1][1].going || (b[0].id === active) - (a[0].id === active));
  if (found.length) {
    const [t, [frame, m]] = found[0];
    list.push({ kind: 'plays', view: t.id, frame, media: m, title: m.title || t.title || host(t), note: [m.artist || host(t), m.live ? 'Live' : m.length ? clock(m.length) : ''].filter(Boolean).join('  '), cover: goes[t.id].cover || '', here: t.id === active });
  }
  const loads = (state.downloads || []).filter((d) => d.active);
  if (loads.length) {
    const known = loads.filter((d) => d.progress != null);
    list.push({ kind: 'loads', title: loads.length === 1 ? loads[0].name : `${loads.length} downloads`, note: 'Downloading', share: known.length ? known.reduce((n, d) => n + d.progress, 0) / known.length : null });
  }
  const here = goes[active];
  if (here && state.page === 'web') {
    if (here.language && (all || !here.passed)) list.push({ kind: 'speaks', view: active, title: `This page is in ${here.language}`, note: '' });
    if (all && here.read != null) list.push({ kind: 'reads', title: `Reading, ${Math.round(here.read * 100)} %`, note: here.left > 1 ? `About ${Math.round(here.left)} minutes left` : here.read < .98 ? 'About a minute left' : 'Read to the end', share: here.read });
  }
  // What stands still comes after what is coming in, and in another tab after everything else.
  const at = list.findIndex((x) => x.kind === 'plays'), x = list[at];
  if (x && !x.media.going && (!x.here || list[at + 1]?.kind === 'loads')) { list.splice(at, 1); list.splice(x.here ? at + 1 : list.length, 0, x); }
  return list;
}
/** What is drawn of it, but for how far it is: a redraw only when this changes. */
export const looks = (list) => list.map(({ media: m, share, ...x }) => ({ ...x, known: share != null, ...(m ? { m: [m.going, m.next, m.previous, m.live, !!m.length] } : {}), ...(x.kind === 'reads' ? { title: '', note: '' } : {}) }));
/** How much of the page in front is read, for the light around the Helm. */
export const readShare = (state) => (state.page === 'web' ? state.goes?.[state.activeTab]?.read ?? null : null);

/** Ends what the page sees and hears. If it goes on all the same, only loading the page again helps, and that is asked first. */
function halt(state, view, redraw) {
  press(view, 'stop');
  setTimeout(() => { const g = state.goes?.[view]; if (g?.uses) { g.holds = true; redraw(); } }, 1500);
}
const again = (view) => post({ type: 'reload', view });
const turn = (x) => press(x.view, x.media.going ? 'pause' : 'play', x.frame);

function button(name, icon, act, cls = '') {
  const b = el('button', `deck-btn ${cls}`);
  b.type = 'button'; b.title = name; b.setAttribute('aria-label', name);
  b.append(typeof icon === 'string' ? sign(icon) : icon);
  b.addEventListener('click', (e) => { e.stopPropagation(); act(); });
  return b;
}
/** A round button with how far it is drawn around it. */
function ring(x, size, act) {
  const c = 2 * Math.PI * 14, kind = x.kind, icon = kind === 'plays' ? (x.media.going ? 'pause' : 'play') : kind === 'uses' ? 'halt' : kind === 'speaks' ? 'globe' : 'save';
  const b = button(kind === 'plays' ? (x.media.going ? 'Pause' : 'Play') : kind === 'uses' ? `Stop the ${x.title.toLowerCase().replace(' in use', '')}` : kind === 'speaks' ? 'Translate the page' : 'Show the downloads', sign(icon, size > 40 ? 22 : 14), act, `deck-ring ${kind === 'uses' ? 'is-warn' : ''}`);
  b.style.setProperty('--size', `${size}px`);
  if (kind === 'plays' || kind === 'loads') b.append(svg('svg', { viewBox: '0 0 32 32', class: 'deck-round', 'aria-hidden': 'true' },
    svg('circle', { cx: 16, cy: 16, r: 14 }), svg('circle', { cx: 16, cy: 16, r: 14, class: 'deck-share', 'data-of': kind, 'stroke-dasharray': `0 ${c}`, transform: 'rotate(-90 16 16)' })));
  return b;
}

/** In the Helm: what matters most, with its button, and the way to the card. */
export function renderLive(state, handlers) {
  const list = goings(state), x = list[0];
  if (!x) return null;
  const box = el('div', 'helm-live');
  const act = { plays: () => turn(x), uses: () => halt(state, x.view, handlers.redraw), loads: handlers.onDownloads, speaks: () => { of(state, x.view).passed = true; post({ type: 'translate-page', view: x.view }); handlers.redraw(); } }[x.kind];
  box.append(ring(x, 32, act));
  const name = el('button', 'helm-live-name', x.title);
  name.type = 'button'; name.title = 'Show all that goes on'; name.setAttribute('aria-expanded', String(!!state.deckOpen));
  name.setAttribute('aria-label', `${x.title}. Show all that goes on`);
  name.addEventListener('click', handlers.onDeck);
  box.append(name);
  if (x.kind === 'plays' && x.media.next) box.append(button('Next', 'next', () => press(x.view, 'next', x.frame), 'helm-live-side'));
  return box;
}

/** The card: everything that goes on, with all its buttons. */
export function renderDeck(state, handlers) {
  const card = el('div', 'deck');
  card.setAttribute('role', 'dialog'); card.setAttribute('aria-label', 'What goes on');
  card.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); handlers.onClose(); } });
  const list = goings(state, true);
  for (const x of list) {
    const row = el('div', `deck-row is-${x.kind}`), head = el('div', 'deck-head');
    if (x.cover) { const i = el('img', 'deck-cover'); i.src = x.cover; i.alt = ''; head.append(i); }
    else if (x.kind !== 'plays') { const s = sign({ uses: x.uses === 2 ? 'voice' : 'camera', loads: 'save', reads: 'page', speaks: 'globe' }[x.kind], 20); s.classList.add('deck-sign'); head.append(s); }
    const words = el('div', 'deck-words');
    words.append(el('div', 'deck-title', x.title), ...(x.note ? [el('div', 'deck-note', x.note)] : []));
    head.append(words);
    const word = (text, act, cls = '') => { const b = el('button', `deck-word ${cls}`, text); b.type = 'button'; b.addEventListener('click', act); head.append(b); return b; };
    if (x.kind === 'uses') {
      if (x.holds) { words.append(el('div', 'deck-warn', 'This page lets go of it only when it is loaded again. A call ends, and what you typed there is lost.')); word('Load it again', () => again(x.view), 'is-warn'); }
      else word('Stop', () => halt(state, x.view, handlers.redraw), 'is-warn').setAttribute('aria-label', `Stop the ${x.title.toLowerCase().replace(' in use', '')}`);
    }
    if (x.kind === 'speaks') word('Translate', () => { of(state, x.view).passed = true; post({ type: 'translate-page', view: x.view }); handlers.onClose(); });
    if ((x.kind === 'uses' || x.kind === 'plays') && x.view !== state.activeTab) head.append(button('Show its tab', 'forward', () => { handlers.onClose(); post({ type: 'show', view: x.view }); }));
    if (x.kind === 'loads') head.append(button('Show the downloads', 'forward', handlers.onDownloads));
    row.append(head);
    if (x.kind === 'plays') {
      const line = el('div', 'deck-buttons'), far = x.media.length > 0 && !x.media.live, go = (what, by) => () => press(x.view, what, x.frame, by);
      if (x.media.previous) line.append(button('Previous', 'previous', go('previous')));
      if (far) line.append(button('Back 10 seconds', 'back10', go('skip', -10)));
      line.append(ring(x, 48, () => turn(x)));
      if (far) line.append(button('On 10 seconds', 'on10', go('skip', 10)));
      if (x.media.next) line.append(button('Next', 'next', go('next')));
      if (x.media.film && !x.media.live && !x.media.guarded) line.append(button('Download the video', 'save', () => post({ type: 'film-find', view: x.view, frame: x.frame }), 'deck-keep'));
      row.append(line);
    } else if (x.kind === 'loads' || x.kind === 'reads') { const line = el('div', 'deck-line'); line.append(el('div', `deck-fill of-${x.kind}`)); row.append(line); }
    card.append(row);
  }
  if (!list.length) card.append(el('div', 'deck-none', 'Nothing plays or loads right now'));
  return card;
}

/** "Download the video": in which sizes, and whether into Downloads or straight into the private folder. */
export function renderFilms(state, onClose) {
  const { n, title, time, ways, more, note, busy } = state.films, card = el('div', 'deck films');
  card.setAttribute('role', 'dialog'); card.setAttribute('aria-label', 'Download the video');
  card.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); onClose(); } });
  const head = el('div', 'deck-row'), line = el('div', 'deck-head'), words = el('div', 'deck-words');
  words.append(el('div', 'deck-title', title || 'Download the video'), ...(time && title ? [el('div', 'deck-note', time)] : []));
  line.append(words, button('Close', 'close', onClose)); head.append(line); card.append(head);
  if (note) { const t = el('div', 'deck-none', note); t.setAttribute('role', 'status'); card.append(t); }
  if (busy) return card;
  const list = el('div', 'films-list');
  ways.forEach((w, way) => {
    const row = el('div', 'deck-row'), in_ = el('div', 'deck-head'), about = el('div', 'deck-words');
    about.append(el('div', 'deck-title', w.name), ...(w.note ? [el('div', 'deck-note', w.note)] : []));
    const keep = (text, hidden) => { const b = el('button', `deck-word${hidden ? ' is-quiet' : ''}`, text); b.type = 'button'; b.setAttribute('aria-label', `${text}, ${w.name}`); b.addEventListener('click', () => { post({ type: 'film-keep', n, way, private: hidden }); onClose(); }); return b; };
    const hidden = keep('Privately', true); hidden.title = 'Straight into the private folder';
    in_.append(about, hidden, keep('Download', false)); row.append(in_); list.append(row);
  });
  if (ways.length) card.append(list);
  if (more) { const b = el('button', 'films-more', 'Other videos on this page'); b.type = 'button'; b.addEventListener('click', () => post({ type: 'film-more' })); card.append(b); }
  return card;
}

/**
 * That a page sees or hears somebody, in the middle at the top, over every page, in full screen too: it can't be put away. Pointed at
 * or reached with the keyboard it opens and has Stop.
 */
export function renderSign(state, redraw) {
  const list = goings(state).filter((x) => x.kind === 'uses');
  if (!list.length) return null;
  const x = list[0], box = el('div', `live-sign${x.holds ? ' is-open' : ''}`);
  box.setAttribute('role', 'status'); box.tabIndex = 0; box.setAttribute('aria-label', `${x.title}, ${x.note}`);
  if (x.uses & 1) box.append(sign('camera', 16));
  if (x.uses & 2) box.append(sign('voice', 16));
  const more = el('span', 'live-sign-more');
  more.append(el('span', null, x.holds ? 'Only loading the page again ends it' : x.note));
  const b = el('button', null, x.holds ? 'Load it again' : 'Stop'); b.type = 'button';
  b.addEventListener('click', () => (x.holds ? again(x.view) : halt(state, x.view, redraw)));
  more.append(b); box.append(more);
  return box;
}

/** Brings up to now what moves: once a second, and only while something plays and can be seen. */
let timer = 0;
export function tickDeck(root, state, seen) {
  const paint = () => {
    const list = goings(state, true), share = { plays: 0, loads: 0, reads: 0 };
    for (const x of list) share[x.kind] = x.kind === 'plays' ? (x.media.length ? place(x.media) / x.media.length : 0) : x.share || 0;
    const c = 2 * Math.PI * 14;
    for (const n of root.querySelectorAll('.deck-share')) { const d = Math.max(0, Math.min(1, share[n.dataset.of])) * c; n.setAttribute('stroke-dasharray', `${d.toFixed(1)} ${(c - d).toFixed(1)}`); }
    for (const kind of ['loads', 'reads']) { const n = root.querySelector(`.of-${kind}`); if (n) n.style.width = `${(share[kind] * 100).toFixed(1)}%`; }
    const reads = list.find((x) => x.kind === 'reads'), row = root.querySelector('.deck-row.is-reads');
    if (reads && row) { row.querySelector('.deck-title').textContent = reads.title; row.querySelector('.deck-note').textContent = reads.note; }
  };
  paint();
  clearInterval(timer); timer = 0;
  if (seen() && goings(state).some((x) => x.kind === 'plays' && x.media.going)) timer = setInterval(() => { if (seen()) paint(); }, 1000);
}

/** Said once, when something goes on for the first time and the Helm is there. */
let hinting = false;
export function deckHint(root, state) {
  if (hinting || localStorage.getItem('deck_hint') || !goings(state).length) return;
  hinting = true;
  setTimeout(() => {
    const name = root.querySelector('.helm-live-name');
    if (!name || root.dataset.helm === 'hidden' || state.deckOpen) { hinting = false; return; }
    localStorage.setItem('deck_hint', '1');
    const hint = el('div', 'deck-hint', 'Select the name to see all it can do');
    hint.setAttribute('role', 'status');
    document.body.append(hint);
    root.querySelector('.helm').after(hint);
    setTimeout(() => hint.remove(), 6000);
  }, 900);
}
