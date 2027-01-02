// The Notes page (H8): the notes as a small trail on the left, the one you write on in the middle of the page.
// It is built once and keeps itself up to date, so typing survives whatever else the window draws.

import { onMessage, send } from './bridge.js';
import { noteEditor, pictureLine, plain } from './noteeditor.js';
import { el } from './workparts.js';

const SVG = 'http://www.w3.org/2000/svg';
const STAR = 'M12 2C12.8 8.5 15.5 11.2 22 12C15.5 12.8 12.8 15.5 12 22C11.2 15.5 8.5 12.8 2 12C8.5 11.2 11.2 8.5 12 2Z';
const ICONS = {
  search: 'M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.500 15.500L20 20',
  add: 'M12 5v14M5 12h14',
  down: 'M6 9l6 6 6-6',
  back: 'M15 6l-6 6 6 6',
  task: 'M5 5h14v14H5zM8.500 12l2.500 2.500 4.500-5',
  heading: 'M6 5v14M18 5v14M6 12h12',
  list: 'M9 7h11M9 12h11M9 17h11M4.500 7h.01M4.500 12h.01M4.500 17h.01',
  picture: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M9 9h.01',
  more: 'M6 12h.01M12 12h.01M18 12h.01',
  folder: 'M4 6h6l2 2h8v10H4z',
};
const TRASH = '\u0000trash';
const WAIT = 600; // a pause in writing, then it is saved

function icon(name, size = 17) {
  const s = document.createElementNS(SVG, 'svg');
  for (const [k, v] of Object.entries({ width: size, height: size, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': name === 'more' ? 2.6 : 1.6, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) s.setAttribute(k, v);
  const p = document.createElementNS(SVG, 'path');
  p.setAttribute('d', name === 'star' ? STAR : ICONS[name]);
  if (name === 'star') { p.setAttribute('fill', 'currentColor'); p.setAttribute('stroke', 'none'); }
  s.append(p);
  return s;
}
function button(cls, label, name, run) {
  const b = el('button', cls);
  b.setAttribute('aria-label', label);
  b.title = label;
  b.append(icon(name));
  b.addEventListener('click', run);
  return b;
}

// What is known and where you are; it outlives the page being drawn.
const desk = { notes: new Map(), asks: false, loaded: false, open: null, folder: '', query: '', wanted: undefined, pictures: new Map(), waiting: new Map(), request: 0 };
let page = null; // the parts on the screen
let timer = 0;
let unsaved = null; // id of the note whose text isn't on the disk yet
let listening = false;

const newId = () => [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, '0')).join('');
const titleOf = (n) => plain(n.text.split('\n').find((l) => plain(l)) || '') || (n.text.includes('](note:') ? 'Picture' : 'Empty note');
function restOf(n) {
  const all = n.text.split('\n').filter((l) => plain(l));
  return all.slice(1).map(plain).join(' ').slice(0, 140);
}
function when(ms) {
  const d = new Date(ms);
  const now = new Date();
  if (d.toDateString() === now.toDateString()) return d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
  return d.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', ...(d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }) });
}
const live = () => [...desk.notes.values()].filter((n) => !n.trashed);
const folders = () => [...new Set(live().map((n) => n.folder).filter(Boolean))].sort((a, b) => a.localeCompare(b));
function shown() {
  const words = desk.query.toLowerCase().split(/\s+/).filter(Boolean);
  return [...desk.notes.values()]
    .filter((n) => (desk.folder === TRASH ? n.trashed : !n.trashed && (!desk.folder || n.folder === desk.folder)))
    .filter((n) => { const t = `${n.text} ${n.folder}`.toLowerCase(); return words.every((w) => t.includes(w)); })
    .sort((a, b) => (!n0(a) - !n0(b)) || b.changed - a.changed);
}
const n0 = (n) => n.pinned && !n.trashed;

// --- saving
export function saveNotes() {
  clearTimeout(timer);
  const n = unsaved && desk.notes.get(unsaved);
  unsaved = null;
  if (n) send({ type: 'save-note', id: n.id, text: n.text, folder: n.folder, pinned: n.pinned });
}
function touched(n) {
  if (unsaved && unsaved !== n.id) saveNotes();
  unsaved = n.id;
  clearTimeout(timer);
  timer = setTimeout(saveNotes, WAIT);
  say('');
}
function say(text, bad) { if (page) { page.state.textContent = text; page.state.classList.toggle('bad', !!bad); } }

// --- pictures
function picture(name, img) {
  const known = desk.pictures.get(name);
  if (known) img.src = known;
  else if (known === null) img.classList.add('gone');
  else { const all = desk.waiting.get(name); if (all) all.push(img); else { desk.waiting.set(name, [img]); send({ type: 'query-note-picture', name }); } }
}
/** Small enough to keep: at most 1600 wide or high, and under 700 KB. */
async function smaller(file) {
  const b = await createImageBitmap(file);
  let share = Math.min(1, 1600 / Math.max(b.width, b.height));
  for (let quality = 0.86; ; quality -= 0.12) {
    const c = new OffscreenCanvas(Math.max(1, Math.round(b.width * share)), Math.max(1, Math.round(b.height * share)));
    c.getContext('2d').drawImage(b, 0, 0, c.width, c.height);
    const out = await c.convertToBlob({ type: 'image/webp', quality });
    if (out.size < 700 * 1024) return out;
    if (quality < 0.5) { share *= 0.7; quality = 0.86; }
  }
}
const address = (blob) => new Promise((done, failed) => { const r = new FileReader(); r.onload = () => done(r.result); r.onerror = () => failed(r.error); r.readAsDataURL(blob); });
async function addPictures(files) {
  const to = desk.open;
  for (const f of files.slice(0, 10)) {
    try {
      const data = await address(await smaller(f));
      desk.request += 1;
      const request = desk.request;
      const name = await new Promise((done, failed) => { desk.waiting.set(request, (m) => (m.error ? failed(new Error(m.error)) : done(m.name))); send({ type: 'add-note-picture', request, data }); });
      if (desk.open === to && page) page.editor.addLine(pictureLine(name, f.name.replace(/\.\w+$/, '')));
    } catch (e) { say(e.message || 'That picture can’t be read.', true); }
  }
}

// --- what you can do
function open(id, focus = true) {
  saveNotes();
  desk.open = id;
  const n = desk.notes.get(id);
  if (!page) return;
  page.root.dataset.at = id ? 'note' : 'list';
  fill();
  page.editor.set(n?.text || '', !!n?.trashed || desk.asks);
  head();
  if (focus && id && !n?.trashed) page.editor.focus(true);
  page.sheet.scrollTop = 0;
}
function fresh() {
  if (desk.asks) return;
  if (desk.folder === TRASH) desk.folder = '';
  desk.query = '';
  const empty = live().find((n) => !n.text.trim());
  const id = empty?.id || newId();
  const now = Date.now();
  if (!empty) desk.notes.set(id, { id, text: '', folder: desk.folder, pinned: false, made: now, changed: now, trashed: 0, draft: true });
  if (page) page.query.value = '';
  open(id);
}
/** A note that never got a word is no note. */
function dropDrafts(but) {
  for (const n of desk.notes.values()) if (n.draft && n.id !== but && !n.text.trim()) desk.notes.delete(n.id);
}
function update(n, change) { Object.assign(n, change); if (!n.draft || n.text.trim()) { touched(n); saveNotes(); } fill(); head(); }
function trash(n, gone) {
  saveNotes();
  n.trashed = gone ? Date.now() : 0;
  if (n.draft) desk.notes.delete(n.id); else send({ type: 'trash-note', id: n.id, trash: gone });
  desk.open = null;
  page.root.dataset.at = 'list';
  start(false);
  if (gone && !n.draft) note('In the trash.', 'Undo', () => { trash(n, false); open(n.id); }); else note('');
}
/** One line under the list, with something to do about it. */
function note(text, label, run) {
  if (!page) return;
  page.note.replaceChildren();
  page.note.hidden = !text;
  if (!text) return;
  page.note.append(el('span', null, text));
  if (label) { const b = el('button', null, label); b.addEventListener('click', run); page.note.append(b); }
}

// --- a small menu at a button
function menu(at, name, items) {
  const m = el('div', 'note-menu');
  m.popover = 'auto';
  m.setAttribute('role', 'menu');
  m.setAttribute('aria-label', name);
  for (const i of items.filter(Boolean)) {
    if (i.node) { m.append(i.node); continue; }
    const b = el('button', i.bad ? 'bad' : null);
    b.setAttribute('role', i.on == null ? 'menuitem' : 'menuitemradio');
    if (i.on != null) b.setAttribute('aria-checked', i.on);
    b.append(el('span', null, i.label));
    if (i.count != null) b.append(el('small', null, String(i.count)));
    b.addEventListener('click', () => { m.hidePopover(); i.run(); });
    m.append(b);
  }
  m.addEventListener('keydown', (e) => {
    const all = [...m.querySelectorAll('button')];
    const to = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (to) { e.preventDefault(); all[(all.indexOf(document.activeElement) + to + all.length) % all.length]?.focus(); }
  });
  m.addEventListener('toggle', (e) => { if (e.newState === 'closed') { m.remove(); at.setAttribute('aria-expanded', 'false'); if (!document.activeElement || document.activeElement === document.body) at.focus(); } });
  page.root.append(m);
  m.showPopover();
  at.setAttribute('aria-expanded', 'true');
  // The interface can be drawn larger or smaller; the menu lies in the same measure.
  const z = m.currentCSSZoom || 1;
  const r = at.getBoundingClientRect();
  const w = m.getBoundingClientRect();
  m.style.left = `${Math.max(8, Math.min(r.left, innerWidth - w.width - 12)) / z}px`;
  m.style.top = `${(r.bottom + 6 + w.height > innerHeight - 12 ? Math.max(8, r.top - w.height - 6) : r.bottom + 6) / z}px`;
  (m.querySelector('[aria-checked=true]') || m.querySelector('button, input'))?.focus({ preventScroll: true });
}
function pickFolder(at) {
  const all = live();
  const to = (f) => () => { desk.folder = f; saveNotes(); start(false); };
  menu(at, 'Folders', [
    { label: 'All notes', count: all.filter((n) => !n.draft).length, on: desk.folder === '', run: to('') },
    ...folders().map((f) => ({ label: f, count: all.filter((n) => n.folder === f).length, on: desk.folder === f, run: to(f) })),
    { label: 'Trash', count: desk.notes.size - all.length, on: desk.folder === TRASH, run: to(TRASH) },
  ]);
}
function nameField(words, value, done) {
  const f = el('input');
  f.placeholder = words;
  f.setAttribute('aria-label', words);
  f.maxLength = 40;
  f.value = value;
  f.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); f.closest('.note-menu').hidePopover(); done(f.value.replace(/\s+/g, ' ').trim()); } });
  return f;
}
function moveMenu(at, n) {
  menu(at, 'Folder of this note', [
    { label: 'No folder', on: !n.folder, run: () => update(n, { folder: '' }) },
    ...folders().map((f) => ({ label: f, on: n.folder === f, run: () => update(n, { folder: f }) })),
    { node: nameField('New folder', '', (f) => { if (f) update(n, { folder: f }); }) },
  ]);
}
function moreMenu(at, n) {
  const words = (n.text.match(/[\p{L}\p{N}]+/gu) || []).length;
  const facts = el('p', null, `${words} ${words === 1 ? 'word' : 'words'}. Written ${when(n.made)}, changed ${when(n.changed)}.`);
  menu(at, 'More', [
    { label: 'Save as Markdown', run: () => { saveNotes(); send({ type: 'export-notes', ids: [n.id] }); } },
    { label: 'Save all notes as Markdown', run: () => { saveNotes(); send({ type: 'export-notes', ids: live().map((x) => x.id) }); } },
    { label: 'Undo', run: () => { page.editor.undo(); page.editor.focus(); } },
    { label: 'Redo', run: () => { page.editor.redo(); page.editor.focus(); } },
    { label: 'Move to trash', bad: true, run: () => trash(n, true) },
    { node: facts },
  ]);
}

// --- drawing
function fill() {
  const list = shown();
  const title = desk.folder === TRASH ? 'Trash' : desk.folder || 'Notes';
  page.title.replaceChildren(el('span', null, title), icon('down', 18));
  page.add.hidden = desk.asks;
  page.rename.hidden = !desk.folder || desk.folder === TRASH || desk.asks;
  const at = page.list.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  page.list.replaceChildren(...list.map((n) => {
    const b = el('button', 'note-item');
    b.dataset.id = n.id;
    if (n0(n)) b.classList.add('pinned');
    if (n.id === desk.open) b.setAttribute('aria-current', 'true');
    const node = el('i');
    if (n0(n)) node.append(icon('star', 13));
    const name = el('b', null, titleOf(n));
    const rest = restOf(n);
    const sub = el('span', null, [when(n.changed), !desk.folder && n.folder, rest].filter(Boolean).join('  '));
    b.append(node, name, sub);
    b.setAttribute('aria-label', [titleOf(n), n0(n) ? 'pinned' : '', when(n.changed), n.folder].filter(Boolean).join(', '));
    b.addEventListener('click', () => { dropDrafts(n.id); open(n.id); });
    return b;
  }));
  if (at) page.list.querySelector(`[data-id="${at}"]`)?.focus({ preventScroll: true });
  const none = desk.query ? `No note has “${desk.query}” in it.` : desk.folder === TRASH ? 'The trash is empty. Notes thrown away stay here for 30 days.' : desk.loaded ? '' : ' ';
  page.none.textContent = none;
  page.none.hidden = !!list.length || !none;
  page.empty.hidden = desk.folder !== TRASH || !list.length || desk.asks;
  page.asks.hidden = !desk.asks;
}
function head() {
  const n = desk.notes.get(desk.open);
  page.root.dataset.has = n ? '1' : '0';
  page.blank.hidden = !!n;
  if (!n) { page.blank.textContent = desk.asks || desk.folder === TRASH ? 'Pick a note to read it.' : 'Pick a note, or start a new one.'; return; }
  const gone = !!n.trashed;
  page.tools.hidden = gone || desk.asks;
  page.gone.hidden = !gone || desk.asks;
  page.pin.setAttribute('aria-pressed', !!n.pinned);
  page.pin.title = n.pinned ? 'Unpin' : 'Pin to the top';
  page.pin.setAttribute('aria-label', page.pin.title);
  page.folder.replaceChildren(icon('folder', 16), el('span', null, n.folder || 'No folder'));
}
/** Shows a note when none is open: the one that was, else a new one, or the first where nothing can be written. */
function start(focus) {
  const n = desk.notes.get(desk.open);
  const fits = n && (desk.folder === TRASH ? n.trashed : !n.trashed && (!desk.folder || n.folder === desk.folder));
  const wide = page.root.clientWidth > 760;
  if (fits && wide) { open(n.id, focus); return; }
  const first = shown()[0];
  if (wide && first) open(first.id, false);
  else if (wide && !live().length && !desk.folder && !desk.asks && desk.loaded) fresh();
  else open(null);
}

function hear(msg) {
  if (msg.type === 'notes') {
    // What is being written here is newer than what comes.
    const mine = [...desk.notes.values()].filter((n) => n.draft || n.id === unsaved);
    desk.notes = new Map([...msg.items.map((n) => [n.id, n]), ...mine.map((n) => [n.id, n])]);
    const was = desk.asks;
    desk.asks = msg.asks;
    const first = !desk.loaded;
    desk.loaded = true;
    if (!page?.root.isConnected) return;
    if (desk.wanted !== undefined) { const w = desk.wanted; desk.wanted = undefined; if (w === null) fresh(); else if (desk.notes.has(w)) { desk.folder = ''; open(w, false); } return; }
    if (first || was !== desk.asks || (desk.open && !desk.notes.has(desk.open))) { start(!was && first); return; }
    const now = desk.notes.get(desk.open);
    if (now && now.id !== unsaved && now.text !== page.editor.text) page.editor.set(now.text, !!now.trashed || desk.asks);
    fill();
    head();
  } else if (msg.type === 'note-saved') {
    const n = desk.notes.get(msg.id);
    if (!msg.error && n) n.draft = false;
    if (msg.error) { if (n) { unsaved = msg.id; } say(msg.error, true); } else if (!unsaved && msg.id === desk.open) say('Saved');
  } else if (msg.type === 'note-picture') {
    if (msg.request) { desk.waiting.get(msg.request)?.(msg); desk.waiting.delete(msg.request); }
    if (!msg.name) return;
    desk.pictures.set(msg.name, msg.data);
    for (const img of desk.waiting.get(msg.name) || []) { if (msg.data) img.src = msg.data; else img.classList.add('gone'); }
    desk.waiting.delete(msg.name);
  } else if (msg.type === 'note-note') {
    note(msg.text, msg.path ? 'Show in folder' : null, () => send({ type: 'show-in-folder', path: msg.path }));
  } else if (msg.type === 'note-open') {
    desk.wanted = msg.id;
    if (page?.root.isConnected) send({ type: 'query-notes' });
  }
}

/** Opens this note the next time the page is there (`null`: a new one). */
export function wantNote(id) { desk.wanted = id; if (page?.root.isConnected) send({ type: 'query-notes' }); }

/** Listens from the start, so that a note asked for before the page is drawn is not missed. */
export function hearNotes() {
  if (listening) return;
  listening = true;
  onMessage(hear);
  addEventListener('blur', saveNotes);
  addEventListener('pagehide', saveNotes);
  document.addEventListener('visibilitychange', () => { if (document.hidden) saveNotes(); });
}

export function renderNotesPage(container, callbacks) {
  hearNotes();
  container.replaceChildren();
  const root = el('div', 'notes');
  const p = { root };

  // The list
  const side = el('section', 'notes-side');
  side.setAttribute('aria-label', 'All notes');
  const top = el('div', 'notes-top');
  p.title = el('button', 'notes-title');
  p.title.setAttribute('aria-haspopup', 'menu');
  p.title.addEventListener('click', () => pickFolder(p.title));
  p.add = button('note-tool', 'New note', 'add', fresh);
  p.rename = el('button', 'notes-rename', 'Rename');
  p.rename.addEventListener('click', () => {
    const was = desk.folder;
    menu(p.rename, 'Rename the folder', [{ node: nameField('Name of the folder', was, (f) => {
      for (const n of live().filter((x) => x.folder === was)) { n.folder = f; if (!n.draft) send({ type: 'save-note', id: n.id, text: n.text, folder: f, pinned: n.pinned }); }
      desk.folder = f;
      fill(); head();
    }) }]);
  });
  const h = el('h1');
  h.append(p.title);
  top.append(h, p.rename, p.add);
  const find = el('label', 'settings-find notes-find');
  p.query = el('input');
  p.query.type = 'search';
  p.query.placeholder = 'Search notes';
  p.query.setAttribute('aria-label', 'Search notes');
  p.query.value = desk.query;
  p.query.addEventListener('input', () => { desk.query = p.query.value; fill(); });
  p.query.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && desk.query) { e.preventDefault(); e.stopPropagation(); p.query.value = ''; desk.query = ''; fill(); }
    if (e.key === 'Enter' && shown()[0]) { e.preventDefault(); open(shown()[0].id); }
  });
  find.append(icon('search', 16), p.query);
  p.list = el('nav', 'notes-list');
  p.list.setAttribute('aria-label', 'Notes');
  p.list.addEventListener('keydown', (e) => {
    const to = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!to) return;
    e.preventDefault();
    const all = [...p.list.children];
    all[Math.max(0, Math.min(all.length - 1, all.indexOf(document.activeElement) + to))]?.focus();
  });
  p.none = el('p', 'notes-none');
  p.note = el('div', 'notes-note');
  p.note.setAttribute('role', 'status');
  p.note.hidden = true;
  p.asks = el('div', 'notes-asks');
  const allow = el('button', null, 'Write here anyway');
  allow.addEventListener('click', () => send({ type: 'allow-notes' }));
  p.asks.append(el('p', null, 'This window is private and keeps nothing. Notes you write stay on this computer after it closes.'), allow);
  p.empty = el('button', 'notes-empty', 'Empty the trash');
  p.empty.addEventListener('click', () => {
    if (p.empty.dataset.sure) { send({ type: 'delete-notes', ids: shown().map((n) => n.id) }); desk.open = null; delete p.empty.dataset.sure; p.empty.textContent = 'Empty the trash'; } else { p.empty.dataset.sure = '1'; p.empty.textContent = 'Delete them for good?'; }
  });
  p.empty.addEventListener('blur', () => { delete p.empty.dataset.sure; p.empty.textContent = 'Empty the trash'; });
  side.append(top, find, p.asks, p.list, p.none, p.empty, p.note);

  // The note
  p.sheet = el('section', 'notes-sheet');
  p.sheet.setAttribute('aria-label', 'The note');
  const bar = el('div', 'notes-bar');
  const back = button('note-tool notes-back', 'All notes', 'back', () => { dropDrafts(); open(null); });
  const now = () => desk.notes.get(desk.open);
  p.tools = el('div', 'notes-tools');
  const file = el('input');
  file.type = 'file';
  file.accept = 'image/png,image/jpeg,image/webp,image/gif,image/avif';
  file.multiple = true;
  file.hidden = true;
  file.addEventListener('change', () => { addPictures([...file.files]); file.value = ''; });
  p.pin = button('note-tool', 'Pin to the top', 'star', () => update(now(), { pinned: !now().pinned }));
  p.folder = el('button', 'note-folder');
  p.folder.setAttribute('aria-haspopup', 'menu');
  p.folder.addEventListener('click', () => moveMenu(p.folder, now()));
  const more = button('note-tool', 'More', 'more', () => moreMenu(more, now()));
  more.setAttribute('aria-haspopup', 'menu');
  p.state = el('span', 'notes-state');
  p.state.setAttribute('role', 'status');
  const gap = el('span', 'gap');
  p.tools.append(
    button('note-tool', 'Checklist', 'task', () => p.editor.lines('- [ ] ')),
    button('note-tool', 'Heading', 'heading', () => p.editor.lines('## ')),
    button('note-tool', 'List', 'list', () => p.editor.lines('- ')),
    button('note-tool', 'Picture', 'picture', () => file.click()),
    file, gap, p.state, p.folder, p.pin, more,
  );
  p.gone = el('div', 'notes-tools');
  const restore = el('button', 'note-folder', 'Put it back');
  restore.addEventListener('click', () => { const n = now(); desk.folder = ''; trash(n, false); open(n.id); });
  const kill = el('button', 'note-folder bad', 'Delete for good');
  kill.addEventListener('click', () => {
    if (!kill.dataset.sure) { kill.dataset.sure = '1'; kill.textContent = 'Really delete?'; return; }
    send({ type: 'delete-notes', ids: [desk.open] });
    desk.open = null;
  });
  kill.addEventListener('blur', () => { delete kill.dataset.sure; kill.textContent = 'Delete for good'; });
  p.gone.append(restore, kill);
  bar.append(back, p.tools, p.gone);
  p.editor = noteEditor({
    change: (text) => {
      const n = now();
      if (!n) return;
      n.text = text;
      n.changed = Date.now();
      touched(n);
      fill();
    },
    link: callbacks.onLink,
    pictures: addPictures,
    picture,
  });
  // Below the last line is still the note.
  p.sheet.addEventListener('mousedown', (e) => { if (e.target === p.sheet && now() && !now().trashed && !desk.asks) { e.preventDefault(); p.editor.focus(true); } });
  p.blank = el('p', 'notes-blank');
  p.sheet.append(bar, p.editor.node, p.blank);

  root.append(side, p.sheet);
  container.append(root);
  page = p;
  p.root.dataset.at = 'list';
  fill();
  head();
  // The container isn't in the window yet.
  requestAnimationFrame(() => { if (page === p && p.root.isConnected && desk.loaded && desk.wanted === undefined) start(true); });
}
