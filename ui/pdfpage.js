// The PDF page (Q-30): put files together, reorder, turn, delete and split pages; highlight, write,
// draw, sign and fill in. Laid out like Pictures; not one of the design boards. The files are read
// and written by pdfengine.js in a sealed frame; nothing leaves this computer.

import { pdfEngine } from './pdfengine.js';
import { boxOf, drawMark, forFile, geometry, moved, nearWords, overWords, putBox, scaled, seeBox, seenWords, textSize, withoutPaper } from './pdfmarks.js';
import { saveFile } from './savefile.js';
import { action, el, row, segments, size } from './workparts.js';

const LARGEST = 500e6;
const MOST_FILES = 50;
const TOOLS = ['Select', 'Highlight', 'Text', 'Draw', 'Sign'];
const MARKERS = ['yellow', 'green', 'pink', 'blue'];
const INKS = ['black', 'blue', 'red'];
const HINTS = {
  Select: 'Fill in the fields of a form, or click something you added to move it.',
  Highlight: 'Drag over the words. Where there are none, as on a scan, drag a box.',
  Text: 'Click where the text goes.',
  Draw: 'Draw on the page.',
  Sign: 'Click where the signature goes.',
};
const colour = (name) => getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim();
const sharp = () => window.devicePixelRatio || 1;
const stem = (name) => name.replace(/\.pdf$/i, '') || 'Document';

const desks = new Map(); // by tab: what is being worked on, kept while you look at other tabs
let signature = null;    // the last one, until the browser closes; never written to disk

function newDesk() {
  return {
    engine: null, docs: new Map(), pages: [], marks: [], values: {}, past: [], locks: [], notes: [], saved: null, busy: '',
    view: 'Pages', chosen: new Set(), anchor: null, focus: null, at: 0, zoom: 1, cells: new Map(), sheets: new Map(),
    tool: 'Select', marker: 'yellow', ink: 'black', pen: 2, letters: 14, held: null, writing: null, pad: false, next: 1,
    redraw: () => {}, head: () => {},
  };
}

function clear(desk) {
  desk.engine?.then((e) => e.end(), () => {});
  desk.watch?.disconnect();
  const { redraw, head } = desk;
  Object.assign(desk, newDesk(), { redraw, head });
}

async function ask(desk, work, what, more) {
  desk.engine ||= pdfEngine();
  const starting = desk.engine;
  try {
    const engine = await starting;
    return await engine.call(work, what, more);
  } catch (e) {
    const dead = await starting.then((x) => x.over, () => true);
    if (dead && desk.engine === starting) {
      clear(desk);
      desk.notes = ['The file could not be worked on any further. Open it again to start over.'];
      desk.redraw();
    }
    throw e;
  }
}

// ---- what can be undone ---------------------------------------------------------------

/** `quiet`: the page already shows it (a form field), so it is not built again. */
function change(desk, next, quiet) {
  desk.past.push({ pages: desk.pages, marks: desk.marks, values: desk.values });
  if (desk.past.length > 100) desk.past.shift();
  Object.assign(desk, next);
  desk.saved = null;
  if (quiet) desk.head(); else desk.redraw();
}

function undo(desk) {
  const before = desk.past.pop();
  if (!before) return;
  Object.assign(desk, before, { held: null, writing: null, saved: null });
  const there = new Set(desk.pages.map((p) => p.key));
  desk.chosen = new Set([...desk.chosen].filter((k) => there.has(k)));
  desk.at = Math.min(desk.at, desk.pages.length - 1);
  desk.redraw();
}

// ---- opening ----------------------------------------------------------------------------

async function openOne(desk, file, name, password) {
  if (file.size > LARGEST) throw new Error(`${name} is too large to work on here.`);
  const bytes = new Uint8Array(await file.arrayBuffer());
  let got;
  try {
    got = await ask(desk, 'open', { data: bytes, password }, { hand: [bytes.buffer] });
  } catch (e) {
    throw new Error(/InvalidPDF|Missing|root|Pages/i.test(e.message) ? `${name} is damaged or not a PDF.` : `${name} could not be opened.`);
  }
  if (got.locked) return got.locked;
  if (!(got.count > 0)) throw new Error(`${name} has no pages.`);
  desk.docs.set(got.id, { ...got, name, locked: password != null });
  const pages = Array.from({ length: got.count }, (_, n) => ({ key: `${got.id}/${n}`, doc: got.id, n, turn: 0 }));
  // Files that came in belong to the start: undoing goes back to them, not to before them.
  desk.past = desk.past.map((p) => ({ ...p, pages: [...p.pages, ...pages] }));
  desk.pages = [...desk.pages, ...pages];
  return '';
}

async function addFiles(desk, files) {
  Object.assign(desk, { notes: [], saved: null, busy: 'Opening…' });
  desk.redraw();
  for (const { file, name } of files.slice(0, MOST_FILES)) {
    try { if (await openOne(desk, file, name)) desk.locks.push({ file, name, wrong: false }); } catch (e) { desk.notes.push(e.message); }
  }
  desk.busy = '';
  desk.redraw();
}

async function unlock(desk, lock, password) {
  desk.busy = 'Opening…';
  desk.notes = [];
  desk.redraw();
  try {
    lock.wrong = !!(await openOne(desk, lock.file, lock.name, password));
    if (!lock.wrong) desk.locks = desk.locks.filter((l) => l !== lock);
  } catch (e) { desk.notes = [e.message]; desk.locks = desk.locks.filter((l) => l !== lock); }
  desk.busy = '';
  desk.redraw();
}

// ---- saving -----------------------------------------------------------------------------

async function make(desk, pages) {
  const marks = {};
  const values = {};
  for (const p of pages) {
    for (const m of desk.marks) if (m.page === p.key) (marks[p.doc] ||= []).push(await forFile(m, p.n));
    values[p.doc] = desk.values[p.doc];
  }
  const { file } = await ask(desk, 'save', { pages: pages.map((p) => ({ id: p.doc, n: p.n, turn: p.turn })), marks, values }, { patience: 300000 });
  const head = file instanceof Blob ? await file.slice(0, 5).text() : '';
  if (head !== '%PDF-') throw new Error('Not a PDF.');
  return file;
}

/** `sets`: the pages of each new file, with its name. */
async function save(desk, sets) {
  if (desk.busy) return;
  endWriting(desk);
  Object.assign(desk, { busy: 'Saving…', saved: null, notes: [] });
  desk.redraw();
  const saved = [];
  for (const { pages, name } of sets) {
    try {
      saved.push(await saveFile(await make(desk, pages), `${name}.pdf`));
    } catch (e) {
      desk.notes.push(/^Not saved/.test(e.message) ? e.message : `${name}.pdf could not be written.`);
      if (!desk.pages.length || desk.notes.length > 2) break;
    }
    if (sets.length > 1) { desk.busy = `Saving ${saved.length} of ${sets.length}…`; if (desk.busyLine) desk.busyLine.textContent = desk.busy; }
  }
  desk.busy = '';
  if (saved.length) desk.saved = { path: saved[0].path, one: saved.length === 1, text: saved.length === 1 ? `Saved ${saved[0].name}, ${size(saved[0].size)}.` : `Saved ${saved.length} files.` };
  desk.redraw();
}

const nameOf = (desk) => stem(desk.docs.get(desk.pages[0].doc).name);
const chosenPages = (desk) => desk.pages.filter((p) => desk.chosen.has(p.key));
function partName(desk, pages) {
  const numbers = pages.map((p) => desk.pages.indexOf(p) + 1);
  const together = numbers.every((n, i) => !i || n === numbers[i - 1] + 1);
  return `${nameOf(desk)} ${numbers.length === 1 ? `page ${numbers[0]}` : together ? `pages ${numbers[0]}-${numbers.at(-1)}` : 'pages'}`;
}

// ---- all pages ----------------------------------------------------------------------------

const THUMB = [112, 150];

/** Draws the small pictures that can be seen, one after the other. */
async function drawCells(desk) {
  if (desk.drawing) return;
  desk.drawing = true;
  try {
    for (;;) {
      const cell = [...desk.cells.values()].find((c) => c.seen && c.page && c.made !== c.page.turn && !c.failed);
      if (!cell) break;
      const { doc, n, turn, key } = cell.page;
      try {
        cell.shape ||= await ask(desk, 'look', { id: doc, n });
        const g = geometry(cell.shape, cell.shape.rotate + turn);
        const scale = Math.min(THUMB[0] / g.w, THUMB[1] / g.h);
        const { picture } = await ask(desk, 'draw', { id: doc, n, turn, scale: scale * sharp(), forms: false });
        // Scrolled away while it was being drawn: nothing would take it back later.
        if (!cell.seen) { picture.close(); continue; }
        cell.picture?.close();
        cell.picture = picture;
        cell.made = turn;
        if (desk.cells.get(key) === cell) paintCell(desk, cell);
      } catch (_) { cell.failed = true; cell.canvas.setAttribute('aria-label', 'This page can’t be shown.'); }
    }
  } finally { desk.drawing = false; }
}

function paintCell(desk, cell) {
  if (!cell.picture) return;
  const { canvas, picture, page, shape } = cell;
  const g = geometry(shape, shape.rotate + cell.made);
  const scale = Math.min(THUMB[0] / g.w, THUMB[1] / g.h);
  canvas.width = picture.width;
  canvas.height = picture.height;
  canvas.style.width = `${g.w * scale}px`;
  canvas.style.height = `${g.h * scale}px`;
  const ctx = canvas.getContext('2d');
  ctx.drawImage(picture, 0, 0);
  const seen = geometry(shape, shape.rotate + cell.made, picture.width / g.w);
  desk.marks.forEach((m) => { if (m.page === page.key) drawMark(ctx, seen, m); });
}

function cellFor(desk, page) {
  let cell = desk.cells.get(page.key);
  if (cell) { cell.page = page; return cell; }
  const node = el('button', 'pdf-cell');
  node.dataset.key = page.key;
  node.style.cssText = `border:0;background:none;font:inherit;color:var(--text-muted);font-size:12.5px;padding:10px 8px 8px;border-radius:10px;width:${THUMB[0] + 16}px;cursor:pointer;touch-action:none;user-select:none;`;
  const hold = el('div');
  hold.style.cssText = `height:${THUMB[1]}px;display:grid;place-items:center;margin-bottom:8px;`;
  const canvas = el('canvas');
  canvas.width = 1;
  canvas.height = 1;
  canvas.style.cssText = `display:block;width:${THUMB[0]}px;height:${THUMB[1]}px;border-radius:3px;background:var(--w-field);`;
  hold.append(canvas);
  const number = el('div');
  node.append(hold, number);
  cell = { node, canvas, number, page, made: null, seen: false };
  desk.cells.set(page.key, cell);
  desk.watch.observe(node);
  return cell;
}

function movePages(desk, keys, before) {
  const going = desk.pages.filter((p) => keys.has(p.key));
  const rest = desk.pages.filter((p) => !keys.has(p.key));
  const at = before == null ? rest.length : rest.findIndex((p) => p.key === before);
  const pages = [...rest.slice(0, at), ...going, ...rest.slice(at)];
  if (pages.every((p, i) => p === desk.pages[i])) { desk.redraw(); return; }
  change(desk, { pages });
}

/** One place forward or back, together. */
function shift(desk, keys, by) {
  const at = desk.pages.map((p, i) => (keys.has(p.key) ? i : -1)).filter((i) => i >= 0);
  const to = by < 0 ? at[0] - 1 : at.at(-1) + 2;
  if (to < 0 || to > desk.pages.length) return;
  movePages(desk, keys, desk.pages[to]?.key ?? null);
}

function turnPages(desk, keys, by) {
  change(desk, { pages: desk.pages.map((p) => (keys.has(p.key) ? { ...p, turn: (p.turn + by + 360) % 360 } : p)) });
}

function deletePages(desk) {
  const pages = desk.pages.filter((p) => !desk.chosen.has(p.key));
  if (!pages.length || pages.length === desk.pages.length) return;
  desk.chosen = new Set();
  desk.at = Math.min(desk.at, pages.length - 1);
  change(desk, { pages });
}

function choose(desk, key, { ctrl, shiftKey }) {
  const at = (k) => desk.pages.findIndex((p) => p.key === k);
  if (shiftKey && at(desk.anchor) >= 0) {
    const [a, b] = [at(desk.anchor), at(key)].sort((x, y) => x - y);
    desk.chosen = new Set(desk.pages.slice(a, b + 1).map((p) => p.key));
  } else {
    if (ctrl) { if (!desk.chosen.delete(key)) desk.chosen.add(key); } else desk.chosen = new Set(desk.chosen.size === 1 && desk.chosen.has(key) ? [] : [key]);
    desk.anchor = key;
  }
  desk.focus = key;
  desk.redraw();
}

function openPage(desk, key) {
  desk.at = Math.max(0, desk.pages.findIndex((p) => p.key === key));
  desk.view = 'One page';
  desk.redraw();
}

function dragPages(desk, grid, e) {
  const from = e.target.closest?.('.pdf-cell');
  if (!from || e.button !== 0 || desk.busy) return;
  const { key } = from.dataset;
  let line = null;
  let before = null;
  let scroller = grid;
  while (scroller && scroller.scrollHeight <= scroller.clientHeight + 1) scroller = scroller.parentElement;
  let roll = 0;
  let timer = 0;
  const move = (m) => {
    if (!line) {
      if (Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < 6) return;
      if (!desk.chosen.has(key)) { desk.chosen = new Set([key]); marked(desk); }
      line = el('div', 'pdf-insert');
      line.style.cssText = 'position:absolute;width:2px;border-radius:1px;background:var(--accent);pointer-events:none;';
      grid.append(line);
      from.setPointerCapture(m.pointerId);
      timer = setInterval(() => { if (roll) scroller?.scrollBy(0, roll); }, 16);
    }
    const area = scroller?.getBoundingClientRect() || { top: 0, bottom: window.innerHeight };
    roll = m.clientY < area.top + 60 ? -14 : m.clientY > area.bottom - 60 ? 14 : 0;
    const over = document.elementFromPoint(m.clientX, m.clientY)?.closest('.pdf-cell');
    if (!over) return;
    const r = over.getBoundingClientRect();
    const g = grid.getBoundingClientRect();
    const after = m.clientX > r.left + r.width / 2;
    const at = desk.pages.findIndex((p) => p.key === over.dataset.key) + (after ? 1 : 0);
    // The place in front of the first page that stays.
    before = desk.pages.slice(at).find((p) => !desk.chosen.has(p.key))?.key ?? null;
    line.style.left = `${(after ? r.right : r.left) - g.left - 1}px`;
    line.style.top = `${r.top - g.top + 8}px`;
    line.style.height = `${r.height - 40}px`;
  };
  const up = (u) => {
    clearInterval(timer);
    from.removeEventListener('pointermove', move);
    from.removeEventListener('pointerup', up);
    from.removeEventListener('pointercancel', up);
    if (!line) return;
    line.remove();
    from.addEventListener('click', (c) => { c.stopImmediatePropagation(); c.preventDefault(); }, { capture: true, once: true });
    setTimeout(() => { if (u.type === 'pointerup') movePages(desk, desk.chosen, before); });
  };
  from.addEventListener('pointermove', move);
  from.addEventListener('pointerup', up);
  from.addEventListener('pointercancel', up);
}

function marked(desk) {
  desk.pages.forEach((p, i) => {
    const c = desk.cells.get(p.key);
    if (!c) return;
    const on = desk.chosen.has(p.key);
    c.number.textContent = String(i + 1);
    c.node.setAttribute('aria-pressed', on);
    c.node.setAttribute('aria-label', `Page ${i + 1}`);
    c.node.style.background = on ? 'var(--w-segment-selected)' : 'none';
    c.node.style.color = `var(${on ? '--text-strong' : '--text-muted'})`;
  });
}

function pagesView(desk) {
  if (!desk.watch) {
    desk.watch = new IntersectionObserver((all) => {
      for (const { target, isIntersecting } of all) {
        const c = desk.cells.get(target.dataset.key);
        if (!c) continue;
        c.seen = isIntersecting;
        // 500 pages: only those near the window keep their picture.
        if (!isIntersecting && c.picture) { c.picture.close(); c.picture = null; c.made = null; c.canvas.width = 1; c.canvas.height = 1; }
      }
      drawCells(desk);
    }, { root: desk.scroller, rootMargin: '400px' });
  }
  const grid = el('div', 'pdf-grid');
  grid.setAttribute('role', 'group');
  grid.setAttribute('aria-label', 'Pages. Enter opens one, Space chooses it, Ctrl with the arrow keys moves it.');
  grid.style.cssText = 'position:relative;display:flex;flex-wrap:wrap;gap:10px;margin:6px 0 0 -8px;';
  const there = new Set(desk.pages.map((p) => p.key));
  for (const [key, c] of desk.cells) if (!there.has(key)) { desk.watch.unobserve(c.node); c.picture?.close(); desk.cells.delete(key); }
  desk.pages.forEach((p) => { const c = cellFor(desk, p); grid.append(c.node); if (c.made === p.turn) paintCell(desk, c); });
  marked(desk);
  drawCells(desk);
  grid.addEventListener('pointerdown', (e) => dragPages(desk, grid, e));
  grid.addEventListener('click', (e) => {
    const c = e.target.closest('.pdf-cell');
    if (!c || desk.busy) return;
    // A click by keyboard (Space, Enter) has no position; Enter is taken below.
    choose(desk, c.dataset.key, { ctrl: e.ctrlKey || e.metaKey || e.detail === 0, shiftKey: e.shiftKey });
  });
  grid.addEventListener('dblclick', (e) => { const c = e.target.closest('.pdf-cell'); if (c && !desk.busy) openPage(desk, c.dataset.key); });
  grid.addEventListener('keydown', (e) => {
    const c = e.target.closest('.pdf-cell');
    if (!c || desk.busy) return;
    const { key } = c.dataset;
    const at = desk.pages.findIndex((p) => p.key === key);
    const across = Math.max(1, Math.floor((grid.clientWidth + 10) / (THUMB[0] + 26)));
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -across, ArrowDown: across }[e.key];
    if (by) {
      if (e.ctrlKey && Math.abs(by) === 1) { desk.focus = key; shift(desk, desk.chosen.has(key) ? desk.chosen : new Set([key]), by); } else desk.cells.get(desk.pages[at + by]?.key)?.node.focus();
    } else if (e.key === 'Enter') openPage(desk, key);
    else if (e.key === 'Delete') { if (!desk.chosen.size) desk.chosen = new Set([key]); deletePages(desk); } else if (e.key === 'a' && e.ctrlKey) { desk.chosen = new Set(desk.pages.map((p) => p.key)); desk.focus = key; desk.redraw(); } else return;
    e.preventDefault();
  });
  return grid;
}

// ---- one page -------------------------------------------------------------------------------

/** Text that is being written goes into the page; an empty one goes away. */
function endWriting(desk) {
  const w = desk.writing;
  if (!w) return;
  desk.writing = null;
  const value = w.value.replace(/\r/g, '').replace(/\s+$/, '');
  const old = desk.marks.find((m) => m.id === w.id);
  if (!value) { if (old) change(desk, { marks: desk.marks.filter((m) => m !== old) }); return; }
  if (old && old.value === value && old.size === w.size && old.color === w.color) return;
  const [wide, high] = textSize(value, w.size);
  const rect = putBox(w.g1, [w.x, w.y, w.x + wide * w.g1.s, w.y + high * w.g1.s]);
  const mark = { id: old?.id ?? desk.next++, page: w.page, type: 'text', rect, rotation: w.g1.r, value, size: w.size, color: w.color };
  change(desk, { marks: old ? desk.marks.map((m) => (m === old ? mark : m)) : [...desk.marks, mark] });
}

function setValue(desk, doc, f, value) {
  const now = desk.values[doc] || { named: {}, single: {} };
  const named = (f.kind === 'text' || f.kind === 'choice') && f.name;
  const next = named ? { ...now, named: { ...now.named, [f.name]: { value, id: f.id } } } : { ...now, single: { ...now.single, ...(f.kind === 'radio' ? Object.fromEntries(f.mates.map((id) => [id, false])) : {}), [f.id]: value } };
  change(desk, { values: { ...desk.values, [doc]: next } }, true);
}

function valueOf(desk, doc, f) {
  const now = desk.values[doc];
  if (f.kind === 'check' || f.kind === 'radio') return now?.single[f.id] ?? f.on;
  return (f.name ? now?.named[f.name]?.value : now?.single[f.id]) ?? f.value;
}

/** The fields of a form, to fill in, over their places on the page. */
function fieldsOver(desk, sheet, g, layer, live) {
  const { doc } = sheet;
  const nodes = [];
  for (const f of sheet.fields) {
    const [x, y, x1, y1] = seeBox(g, f.rect);
    const [w, h] = [x1 - x, y1 - y];
    const place = `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px;box-sizing:border-box;margin:0;`;
    const letters = Math.max(7, Math.min(f.size ? f.size * g.s : 12 * g.s, f.lines ? 14 * g.s : h * 0.75));
    let i;
    if (f.kind === 'signature') {
      i = el('div');
      i.style.cssText = `${place}border:1px dashed var(--ink-blue);pointer-events:none;`;
      layer.append(i);
      continue;
    }
    if (f.kind === 'check' || f.kind === 'radio') {
      i = el('input');
      i.type = f.kind === 'check' ? 'checkbox' : 'radio';
      i.checked = valueOf(desk, doc, f);
      if (f.kind === 'radio') i.name = `pdf-${doc}-${f.name}`;
      i.style.cssText = `${place}accent-color:var(--ink-blue);color-scheme:light;`;
      i.addEventListener('change', () => setValue(desk, doc, f, i.checked));
    } else if (f.kind === 'choice') {
      i = el('select');
      i.multiple = f.several;
      const now = [valueOf(desk, doc, f)].flat();
      if (!f.several && !f.options.some(([v]) => now.includes(v))) i.append(new Option(now[0] || '', now[0] || '', true, true));
      f.options.forEach(([v, shown]) => i.append(new Option(shown, v, false, now.includes(v))));
      i.addEventListener('change', () => setValue(desk, doc, f, f.several ? [...i.selectedOptions].map((o) => o.value) : i.value));
    } else {
      i = el(f.lines ? 'textarea' : 'input');
      if (!f.lines) i.type = f.secret ? 'password' : 'text';
      i.value = [valueOf(desk, doc, f)].flat().join('\n');
      if (f.most) i.maxLength = f.most;
      i.addEventListener('input', () => { nodes.forEach(([o, n]) => { if (n !== i && o.kind === 'text' && o.name === f.name && f.name) n.value = i.value; }); });
      i.addEventListener('change', () => setValue(desk, doc, f, i.value));
    }
    if (f.kind === 'text' || f.kind === 'choice') i.style.cssText = `${place}border:0;border-radius:2px;background:var(--paper-field);color:var(--ink-black);font:${letters}px Arial, "Liberation Sans", Helvetica, sans-serif;padding:0 ${Math.min(3, h / 6)}px;resize:none;color-scheme:light;`;
    i.classList.add('pdf-field');
    i.dataset.name = f.name;
    i.setAttribute('aria-label', f.title || f.name || 'Field');
    i.disabled = f.fixed;
    if (!live) i.style.pointerEvents = 'none';
    nodes.push([f, i]);
    layer.append(i);
  }
}

/** Shape, words, fields and picture of a page; asked once, the picture again when it grows. */
async function readSheet(desk, page, scale) {
  let sheet = desk.sheets.get(page.key);
  if (!sheet) {
    const what = { id: page.doc, n: page.n };
    const [shape, { words }, { fields }] = await Promise.all([
      ask(desk, 'look', what), ask(desk, 'words', what).catch(() => ({ words: [] })), ask(desk, 'fields', what).catch(() => ({ fields: [] })),
    ]);
    fields.forEach((f) => { f.mates = fields.filter((o) => o.kind === 'radio' && o.name === f.name).map((o) => o.id); });
    sheet = { doc: page.doc, shape, words, fields };
    desk.sheets.set(page.key, sheet);
  }
  const g = geometry(sheet.shape, sheet.shape.rotate + page.turn);
  const wide = scale(g);
  const best = Math.min(wide * sharp(), Math.sqrt(3e7 / (g.w * g.h)));
  if (sheet.made !== `${page.turn} ${best}`) {
    const { picture } = await ask(desk, 'draw', { id: page.doc, n: page.n, turn: page.turn, scale: best, forms: true });
    sheet.picture?.close();
    Object.assign(sheet, { picture, made: `${page.turn} ${best}` });
    // Only the last few pages keep their large picture.
    const old = [...desk.sheets.values()].filter((s) => s !== sheet && s.picture);
    old.slice(0, Math.max(0, old.length - 2)).forEach((s) => { s.picture.close(); s.picture = null; s.made = null; });
  }
  return { sheet, scale: wide };
}

const hit = (desk, page, g, x, y) => desk.marks.filter((m) => m.page === page.key).findLast((m) => {
  const [a, b, c, d] = seeBox(g, boxOf(m));
  return x >= a - 4 && x <= c + 4 && y >= b - 4 && y <= d + 4;
});

function pageView(desk, room) {
  const page = desk.pages[desk.at];
  const outer = el('div', 'pdf-stage');
  outer.style.cssText = 'overflow-x:auto;margin-top:12px;scrollbar-width:thin;scrollbar-color:var(--w-trail) transparent;';
  const box = el('div', 'pdf-page-box');
  box.style.cssText = `position:relative;background:var(--w-field);border-radius:4px;width:${desk.stageSize?.[0] || Math.min(room, 720)}px;height:${desk.stageSize?.[1] || 600}px;`;
  outer.append(box);
  const run = desk.run = (desk.run || 0) + 1;
  const scaleFor = (g) => (Math.min(room, 760, g.w > g.h ? room : 760) / g.w) * desk.zoom;
  readSheet(desk, page, scaleFor).then(({ sheet, scale }) => {
    if (run !== desk.run) return;
    fillStage(desk, page, sheet, scale, box);
  }).catch(() => { if (run === desk.run && desk.pages.length) box.append(el('div', 'pdf-problem', 'This page can’t be shown.')); });
  return outer;
}

function fillStage(desk, page, sheet, scale, box) {
  const turn = sheet.shape.rotate + page.turn;
  const g1 = geometry(sheet.shape, turn);
  const g = geometry(sheet.shape, turn, scale);
  desk.stageSize = [g.w, g.h];
  box.style.width = `${g.w}px`;
  box.style.height = `${g.h}px`;
  box.style.cursor = { Select: 'default', Highlight: 'text', Text: 'text', Draw: 'crosshair', Sign: 'copy' }[desk.tool];
  box.style.touchAction = desk.tool === 'Select' ? 'auto' : 'none';
  const canvas = el('canvas', 'pdf-sheet');
  canvas.width = sheet.picture.width;
  canvas.height = sheet.picture.height;
  canvas.style.cssText = 'display:block;width:100%;height:100%;border-radius:4px;';
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', `Page ${desk.at + 1}. ${sheet.words.map((w) => w.text).join(' ').slice(0, 2000)}`);
  const ctx = canvas.getContext('2d');
  const fine = geometry(sheet.shape, turn, canvas.width / g1.w);
  const paint = (extra, without) => {
    ctx.drawImage(sheet.picture, 0, 0);
    desk.marks.forEach((m) => { if (m.page === page.key && m.id !== without && m.id !== desk.writing?.id) drawMark(ctx, fine, m); });
    if (extra) drawMark(ctx, fine, extra);
  };
  paint();
  const layer = el('div', 'pdf-fields');
  fieldsOver(desk, sheet, g, layer, desk.tool === 'Select' && !desk.busy);
  box.replaceChildren(canvas, layer);
  const words = seenWords(g, sheet.words);
  // The box may be drawn larger or smaller than laid out (the interface size).
  const at = (e) => { const r = box.getBoundingClientRect(); return [Math.min(g.w, Math.max(0, ((e.clientX - r.left) * g.w) / r.width)), Math.min(g.h, Math.max(0, ((e.clientY - r.top) * g.h) / r.height))]; };
  const follow = (e, move, up) => {
    e.preventDefault();
    box.closest('.pdf-page')?.focus({ preventScroll: true }); // for Delete and Ctrl+Z
    box.setPointerCapture(e.pointerId);
    const end = (u) => { box.removeEventListener('pointermove', move); box.removeEventListener('pointerup', end); box.removeEventListener('pointercancel', end); up(u.type === 'pointerup'); };
    box.addEventListener('pointermove', move);
    box.addEventListener('pointerup', end);
    box.addEventListener('pointercancel', end);
  };
  const add = (mark, more = {}) => change(desk, { marks: [...desk.marks, { id: desk.next++, page: page.key, ...mark }], ...more });

  // What is chosen: a thin frame, and a corner to make it larger.
  const held = desk.marks.find((m) => m.id === desk.held && m.page === page.key);
  const frame = el('div', 'pdf-held');
  const showFrame = (m) => {
    const [a, b, c, d] = seeBox(g, boxOf(m));
    frame.style.cssText = `position:absolute;left:${a - 4}px;top:${b - 4}px;width:${c - a + 8}px;height:${d - b + 8}px;box-sizing:border-box;border:1px solid var(--ink-blue);border-radius:3px;pointer-events:none;`;
  };
  if (held && desk.tool === 'Select') {
    showFrame(held);
    box.append(frame);
    if (held.type === 'ink' || held.type === 'picture') {
      const grip = el('div', 'pdf-grip');
      grip.style.cssText = 'position:absolute;right:-7px;bottom:-7px;width:13px;height:13px;border-radius:50%;background:var(--ink-blue);cursor:nwse-resize;pointer-events:auto;';
      grip.addEventListener('pointerdown', (e) => {
        e.stopPropagation();
        const [a, b, c, d] = seeBox(g, boxOf(held));
        let now = held;
        follow(e, (m) => {
          const [x, y] = at(m);
          const by = Math.max(0.1, Math.min(10, Math.max((x - a) / (c - a), (y - b) / (d - b))));
          now = scaled(held, g.put(a, b), by);
          paint(now, held.id);
          showFrame(now);
        }, () => { if (now !== held) change(desk, { marks: desk.marks.map((m) => (m.id === held.id ? now : m)) }); });
      });
      frame.append(grip);
    }
  }

  const writeAt = (mark, x, y) => {
    const w = desk.writing = mark ? { id: mark.id, page: page.key, value: mark.value, size: mark.size, color: mark.color, g1 } : { id: null, page: page.key, value: '', size: desk.letters, color: colour(`ink-${desk.ink}`), g1 };
    [w.x, w.y] = mark ? seeBox(g1, mark.rect) : [x / g.s * g1.s, y / g.s * g1.s - desk.letters * g1.s * 0.7];
    w.y = Math.max(0, w.y);
    writeHere(w);
  };
  const writeHere = (w) => {
    paint();
    frame.remove();
    const area = el('textarea', 'pdf-writing');
    area.value = w.value;
    area.setAttribute('aria-label', 'Text');
    area.spellcheck = false;
    const fit = () => {
      const [a, b] = textSize(area.value || 'Text', w.size);
      const k = g.s / g1.s;
      area.style.cssText = `position:absolute;left:${w.x * k}px;top:${w.y * k}px;width:${Math.max(40, a * g.s + 12)}px;height:${b * g.s + 2}px;border:0;outline:1px solid var(--ink-blue);outline-offset:2px;background:none;color:${w.color};font:${w.size * g.s}px/1.35 Arial, "Liberation Sans", Helvetica, sans-serif;padding:0;margin:0;overflow:hidden;resize:none;white-space:pre;caret-color:var(--ink-black);`;
    };
    fit();
    area.addEventListener('input', () => { w.value = area.value; fit(); });
    area.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); endWriting(desk); desk.redraw(); } });
    area.addEventListener('pointerdown', (e) => e.stopPropagation());
    area.addEventListener('blur', () => { if (desk.writing === w && area.isConnected && document.hasFocus()) { endWriting(desk); desk.redraw(); } });
    box.append(area);
    area.focus({ preventScroll: true });
  };
  if (desk.writing?.page === page.key) writeHere(Object.assign(desk.writing, { g1 }));

  box.addEventListener('dblclick', (e) => {
    const m = desk.tool === 'Select' && !desk.busy && hit(desk, page, g, ...at(e));
    if (m && m.type === 'text') { desk.held = null; writeAt(m); }
  });
  box.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || desk.busy || (e.target !== canvas && e.target !== box && e.target !== layer)) return;
    const [x, y] = at(e);
    if (desk.writing) { e.preventDefault(); endWriting(desk); desk.redraw(); return; }
    if (desk.tool === 'Select') {
      const m = hit(desk, page, g, x, y);
      document.activeElement?.blur?.();
      if (!m) { if (desk.held != null) { desk.held = null; desk.redraw(); } return; }
      let now = m;
      const from = g.put(x, y);
      follow(e, (v) => {
        const to = g.put(...at(v));
        now = moved(m, to[0] - from[0], to[1] - from[1]);
        paint(now, m.id);
        frame.remove();
      }, () => {
        desk.held = m.id;
        if (now !== m) change(desk, { marks: desk.marks.map((o) => (o.id === m.id ? now : o)) }); else desk.redraw();
      });
    } else if (desk.tool === 'Highlight') {
      const text = nearWords(words, x, y, 14);
      let boxes = [];
      const mark = () => ({ type: 'highlight', color: colour(`mark-${desk.marker}`), boxes: boxes.map((b) => putBox(g, b)) });
      follow(e, (v) => {
        const to = at(v);
        boxes = text ? overWords(words, [x, y], to) : [[Math.min(x, to[0]), Math.min(y, to[1]), Math.max(x, to[0]), Math.max(y, to[1])]].filter(([a, b, c, d]) => c - a > 3 && d - b > 3);
        paint(boxes.length ? mark() : null);
      }, (whole) => { if (whole && boxes.length) add(mark()); else paint(); });
    } else if (desk.tool === 'Draw') {
      const line = [g.put(x, y)];
      const mark = () => ({ type: 'ink', color: colour(`ink-${desk.ink}`), width: desk.pen / g1.s, lines: [line] });
      paint(mark());
      follow(e, (v) => {
        for (const c of v.getCoalescedEvents?.().length ? v.getCoalescedEvents() : [v]) {
          const p = at(c);
          const [a, b] = g.see(...line.at(-1));
          if (Math.hypot(p[0] - a, p[1] - b) >= 2) line.push(g.put(...p));
        }
        paint(mark());
      }, (whole) => { if (whole) add(mark()); else paint(); });
    } else if (desk.tool === 'Text') {
      e.preventDefault();
      writeAt(null, x, y);
    } else if (desk.tool === 'Sign' && signature) {
      e.preventDefault();
      const wide = Math.min(170, g1.w / g1.s * 0.4) * g1.s;
      const high = (wide * signature.h) / signature.w;
      const [X, Y] = [x / g.s * g1.s - wide / 2, y / g.s * g1.s - high / 2];
      const id = desk.next;
      const by = wide / signature.w;
      const mark = signature.canvas
        ? { type: 'picture', canvas: signature.canvas, rotation: g1.r, rect: putBox(g1, [X, Y, X + wide, Y + high]) }
        : { type: 'ink', color: colour(`ink-${desk.ink}`), width: (2.6 * by) / g1.s, lines: signature.lines.map((l) => l.map(([a, b]) => g1.put(X + a * by, Y + b * by))) };
      add(mark, { tool: 'Select', held: id });
    }
  });
}

/** Where a signature is written, or taken from a photo of one. */
function signPad(desk) {
  const box = el('div', 'pdf-pad');
  box.style.cssText = 'margin-top:12px;';
  const [w, h] = [520, 170];
  const canvas = el('canvas');
  canvas.width = w * sharp();
  canvas.height = h * sharp();
  canvas.style.cssText = `display:block;width:${w}px;max-width:100%;height:${h}px;border-radius:12px;background:var(--panel-web);touch-action:none;cursor:crosshair;`;
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Write your signature here');
  const lines = [];
  const paper = geometry({ view: [0, 0, w, h] }, 0);
  const paint = () => {
    const ctx = canvas.getContext('2d');
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (lines.length) drawMark(ctx, geometry({ view: [0, 0, w, h] }, 0, canvas.width / w), { type: 'ink', color: colour(`ink-${desk.ink}`), width: 2.6, lines });
  };
  canvas.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    canvas.setPointerCapture(e.pointerId);
    const r = canvas.getBoundingClientRect();
    const at = (p) => paper.put(((p.clientX - r.left) * w) / r.width, ((p.clientY - r.top) * h) / r.height);
    const line = [at(e)];
    lines.push(line);
    paint();
    const move = (v) => {
      for (const c of v.getCoalescedEvents?.().length ? v.getCoalescedEvents() : [v]) { const p = at(c); const q = line.at(-1); if (Math.hypot(p[0] - q[0], p[1] - q[1]) >= 1.5) line.push(p); }
      paint();
    };
    const up = () => { canvas.removeEventListener('pointermove', move); canvas.removeEventListener('pointerup', up); canvas.removeEventListener('pointercancel', up); };
    canvas.addEventListener('pointermove', move);
    canvas.addEventListener('pointerup', up);
    canvas.addEventListener('pointercancel', up);
  });
  const done = (made) => { signature = made; desk.pad = false; desk.redraw(); };
  const use = () => {
    if (!lines.length) return;
    const seen = lines.map((l) => l.map((p) => paper.see(...p)));
    const xs = seen.flat().map((p) => p[0]);
    const ys = seen.flat().map((p) => p[1]);
    const [a, b] = [Math.min(...xs) - 3, Math.min(...ys) - 3];
    done({ w: Math.max(...xs) + 3 - a, h: Math.max(...ys) + 3 - b, lines: seen.map((l) => l.map(([x, y]) => [x - a, y - b])) });
  };
  const picker = el('input', 'pdf-signature-file');
  picker.type = 'file';
  picker.accept = 'image/*';
  picker.style.display = 'none';
  picker.addEventListener('change', async () => {
    const file = picker.files[0];
    if (!file) return;
    try {
      const img = await createImageBitmap(file);
      const by = Math.min(1, 1200 / Math.max(img.width, img.height));
      const c = el('canvas');
      c.width = Math.max(1, Math.round(img.width * by));
      c.height = Math.max(1, Math.round(img.height * by));
      c.getContext('2d').drawImage(img, 0, 0, c.width, c.height);
      img.close();
      withoutPaper(c);
      done({ w: c.width, h: c.height, canvas: c });
    } catch (_) { desk.notes = [`${file.name} is not a picture this browser can read.`]; desk.redraw(); }
  });
  const tools = el('div');
  tools.style.cssText = 'display:flex;gap:18px;margin-top:6px;';
  tools.append(action('Use it', use, true), action('Clear', () => { lines.length = 0; paint(); }), action('From a picture', () => picker.click()));
  if (signature) tools.append(action('Cancel', () => { desk.pad = false; desk.redraw(); }));
  const note = el('div', null, 'Write your signature above. It is kept until you close the browser, and not stored.');
  note.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:4px;';
  box.append(canvas, tools, note, picker);
  return box;
}

function dots(name, options, prefix, chosen, pick) {
  const box = el('div', 'pdf-colours');
  box.setAttribute('role', 'group');
  box.setAttribute('aria-label', name);
  box.style.cssText = 'display:flex;gap:10px;';
  options.forEach((o) => {
    const b = el('button');
    b.setAttribute('aria-label', o);
    b.setAttribute('aria-pressed', o === chosen);
    b.style.cssText = `border:0;padding:0;width:20px;height:20px;border-radius:50%;cursor:pointer;background:var(--${prefix}-${o});box-shadow:0 0 0 ${o === chosen ? '2px var(--panel-internal),0 0 0 4px var(--accent)' : '1px var(--w-newtab-ring)'};`;
    b.addEventListener('click', () => pick(o));
    box.append(b);
  });
  return box;
}

/** The tools for one page. */
function toolRows(desk) {
  const out = [];
  const { tool } = desk;
  const held = tool === 'Select' && desk.marks.find((m) => m.id === desk.held && m.page === desk.pages[desk.at].key);
  const set = (more) => { Object.assign(desk, more); desk.redraw(); };
  const alter = (more) => change(desk, { marks: desk.marks.map((m) => (m === held ? { ...m, ...more } : m)) });
  const line = row('Tool', segments('Tool', TOOLS, tool, (t) => { endWriting(desk); set({ tool: t, held: null, pad: t === 'Sign' && !signature }); }));
  const ink = (now, pick) => dots('Colour', INKS, 'ink', now, pick);
  const sizeRow = (now, pick) => ['10', '12', '14', '18', '24', '36'].map((n) => action(n, () => pick(Number(n)), Number(n) === now));
  if (tool === 'Highlight') line.append(dots('Colour', MARKERS, 'mark', desk.marker, (marker) => set({ marker })));
  if (tool === 'Draw' || (tool === 'Sign' && !signature?.canvas)) line.append(ink(desk.ink, (i) => set({ ink: i })));
  if (tool === 'Draw') line.append(...[['Thin', 1], ['Medium', 2], ['Thick', 5]].map(([name, pen]) => action(name, () => set({ pen }), desk.pen === pen)));
  if (tool === 'Text') {
    line.append(ink(desk.ink, (i) => { if (desk.writing) desk.writing.color = colour(`ink-${i}`); set({ ink: i }); }));
    out.push(row('Size', ...sizeRow(desk.letters, (letters) => { if (desk.writing) desk.writing.size = letters; set({ letters }); })));
  }
  if (tool === 'Sign' && signature && !desk.pad) line.append(action('Another signature', () => set({ pad: true })));
  if (held) {
    if (held.type === 'highlight') line.append(dots('Colour', MARKERS, 'mark', MARKERS.find((c) => colour(`mark-${c}`) === held.color), (c) => alter({ color: colour(`mark-${c}`) })));
    if (held.type === 'text' || held.type === 'ink') line.append(ink(INKS.find((c) => colour(`ink-${c}`) === held.color), (c) => alter({ color: colour(`ink-${c}`) })));
    line.append(action('Delete', () => { desk.held = null; change(desk, { marks: desk.marks.filter((m) => m !== held) }); }));
  }
  // A press on a tool must not end the text that is being written.
  [line, ...out].forEach((r) => r.addEventListener('pointerdown', (e) => { if (desk.writing && e.target.closest('button')) e.preventDefault(); }));
  const hint = el('div', 'pdf-hint', HINTS[tool]);
  hint.style.cssText = 'font-size:12.5px;color:var(--text-muted);';
  return [line, ...out, hint];
}

// ---- the page ---------------------------------------------------------------------------------

function noteLines(desk, callbacks) {
  const box = el('div', 'pdf-notes');
  box.setAttribute('role', 'status');
  box.style.cssText = 'font-size:13.5px;color:var(--text-soft);line-height:1.6;';
  if (desk.busy || desk.saved || desk.notes.length) box.style.marginBottom = '12px';
  if (desk.busy) box.append(desk.busyLine = el('div', null, desk.busy));
  if (desk.saved) {
    const line = el('div', 'pdf-saved');
    line.style.cssText = 'display:flex;gap:14px;align-items:baseline;';
    line.append(el('span', null, desk.saved.text), action('Show in folder', () => callbacks.onShow(desk.saved.path)));
    if (desk.saved.one && callbacks.canWord(desk.saved.path)) line.append(action('To Word', () => callbacks.onWord(desk.saved.path)));
    box.append(line);
  }
  desk.notes.slice(0, 6).forEach((n) => box.append(el('div', 'pdf-problem', n)));
  return box;
}

function lockLines(desk) {
  return desk.locks.map((lock) => {
    const form = el('form', 'pdf-lock');
    form.style.cssText = 'display:flex;align-items:center;flex-wrap:wrap;gap:8px 14px;margin-bottom:14px;font-size:13.5px;color:var(--text-soft);';
    const field = el('input');
    field.type = 'password';
    field.autocomplete = 'off';
    field.setAttribute('aria-label', `Password for ${lock.name}`);
    field.style.cssText = 'width:200px;height:36px;box-sizing:border-box;border:0;border-radius:10px;background:var(--w-field);color:var(--text);font:inherit;padding:0 12px;';
    const open = action('Open', () => {}, true, desk.busy);
    open.type = 'submit';
    const skip = action('Leave it out', () => { desk.locks = desk.locks.filter((l) => l !== lock); desk.redraw(); });
    skip.type = 'button';
    form.append(el('span', null, lock.wrong ? `That is not the password for ${lock.name}.` : `${lock.name} is locked. Its password:`), field, open, skip);
    form.addEventListener('submit', (e) => { e.preventDefault(); if (field.value && !desk.busy) unlock(desk, lock, field.value); });
    return form;
  });
}

/** What has to be known about the files before saving. */
function warnings(desk) {
  const used = new Set(desk.pages.map((p) => p.doc));
  const docs = [...desk.docs.values()].filter((d) => used.has(d.id));
  const out = [];
  if (docs.some((d) => d.signed)) out.push('This file carries a digital signature. A changed copy no longer counts as signed.');
  if (docs.some((d) => d.adobeOnly)) out.push('This form only works in Adobe’s own program.');
  if (docs.some((d) => d.sums)) out.push('Fields that add up others are not worked out here. Check them before you send the form.');
  if (docs.some((d) => d.locked)) out.push(docs.length > 1 ? 'Put together with other files, a locked one is saved without its password.' : 'What you save keeps the password of this file.');
  return out;
}

/** `given`: a PDF the shell hands over ({ url, name }), from "Edit" on the Downloads page. */
export function renderPdfPage(container, { tab, tabs, given }, callbacks) {
  for (const [id, d] of desks) if (!tabs.includes(id)) { clear(d); desks.delete(id); }
  if (!desks.has(tab)) desks.set(tab, newDesk());
  const desk = desks.get(tab);
  // Its cells were seen by the page that is gone.
  desk.watch?.disconnect();
  desk.watch = null;
  desk.cells.forEach((c) => c.picture?.close());
  desk.cells.clear();
  desk.scroller = container.closest('.page-internal');

  const page = el('div', 'pdf-page');
  page.style.cssText = 'position:absolute;left:120px;top:56px;width:min(820px, calc(100% - 200px));padding-bottom:140px;';
  container.replaceChildren(page);

  const picker = el('input', 'pdf-file');
  picker.type = 'file';
  picker.multiple = true;
  picker.accept = '.pdf,application/pdf';
  picker.style.display = 'none';
  const take = (list) => {
    const files = [...list].filter(Boolean).map((file) => ({ file, name: file.name || 'Document.pdf' }));
    if (files.length && !desk.busy) { endWriting(desk); addFiles(desk, files); }
  };
  picker.addEventListener('change', () => { take(picker.files); picker.value = ''; });
  page.addEventListener('dragover', (e) => { if (e.dataTransfer?.types?.includes('Files')) e.preventDefault(); });
  page.addEventListener('drop', (e) => { e.preventDefault(); take(e.dataTransfer?.files || []); });
  page.style.minHeight = 'calc(100vh - 220px)';
  page.style.outline = 'none';
  page.tabIndex = -1;

  const flip = (by) => {
    const to = desk.at + by;
    if (to < 0 || to >= desk.pages.length) return;
    endWriting(desk);
    desk.at = to;
    desk.held = null;
    desk.redraw();
  };
  page.addEventListener('keydown', (e) => {
    if (desk.busy || !desk.pages.length || e.target.matches('input,textarea,select')) return;
    if (e.key.toLowerCase() === 'z' && e.ctrlKey && !e.shiftKey) undo(desk);
    else if (desk.view === 'Pages') return;
    else if (e.key === 'PageDown') flip(1);
    else if (e.key === 'PageUp') flip(-1);
    else if (e.key === 'Delete' && desk.held != null) { const id = desk.held; desk.held = null; change(desk, { marks: desk.marks.filter((m) => m.id !== id) }); } else return;
    e.preventDefault();
  });

  const headLine = () => {
    const head = el('div', 'pdf-head');
    head.style.cssText = 'display:flex;align-items:baseline;flex-wrap:wrap;gap:4px 20px;margin-bottom:20px;';
    const title = el('div', 'pdf-title', 'PDF');
    title.style.cssText = 'flex:1;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    head.append(title);
    if (desk.pages.length) {
      head.append(
        action('Save', () => save(desk, [{ pages: desk.pages, name: nameOf(desk) }]), true, desk.busy),
        action('Undo', () => undo(desk), false, desk.busy || !desk.past.length),
        action('Add files', () => picker.click(), false, desk.busy),
        action('Close', () => { clear(desk); desk.redraw(); }, false, desk.busy));
    } else head.append(action('Word to PDF', callbacks.onFromWord));
    return head;
  };
  desk.head = () => page.querySelector('.pdf-head')?.replaceWith(headLine());

  desk.redraw = () => {
    // What had the keyboard gets it back, although everything is built again.
    const had = page.contains(document.activeElement) && document.activeElement;
    const label = (b) => b.getAttribute('aria-label') || b.textContent;
    const foot = el('div', 'pdf-foot', 'Your files stay on this computer. Saving makes a new file in your downloads folder; the old one is not changed.');
    foot.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:22px;';
    const parts = [headLine(), noteLines(desk, callbacks), ...lockLines(desk)];

    if (!desk.pages.length) {
      const drop = el('button', 'pdf-drop');
      drop.style.cssText = 'display:block;width:100%;height:240px;border:1px dashed var(--w-trail);border-radius:14px;background:none;color:var(--text-muted);font:inherit;font-size:15px;cursor:pointer;';
      drop.append(el('span', null, 'Drop PDF files here, or '));
      const s = el('span', null, 'choose them');
      s.style.color = 'var(--accent)';
      drop.append(s);
      drop.addEventListener('click', () => { if (!desk.busy) picker.click(); });
      page.replaceChildren(...parts, drop, foot, picker);
      return;
    }

    const about = el('div', 'pdf-about');
    about.style.cssText = 'font-size:12.5px;color:var(--text-muted);line-height:1.6;margin:-6px 0 10px;';
    const names = [...new Set(desk.pages.map((p) => p.doc))].map((id) => desk.docs.get(id).name);
    about.append(el('div', null, `${names.slice(0, 3).join(' + ')}${names.length > 3 ? ` and ${names.length - 3} more` : ''} · ${desk.pages.length} ${desk.pages.length === 1 ? 'page' : 'pages'}`));
    warnings(desk).forEach((w) => about.append(el('div', 'pdf-warning', w)));
    const show = row('Show', segments('Show', ['Pages', 'One page'], desk.view, (v) => {
      endWriting(desk);
      if (v === 'One page' && desk.chosen.size) desk.at = desk.pages.findIndex((p) => desk.chosen.has(p.key));
      Object.assign(desk, { view: v, held: null });
      desk.redraw();
    }));
    parts.push(about, show);

    if (desk.view === 'Pages') {
      const some = desk.chosen.size;
      const off = desk.busy || !some;
      const all = some === desk.pages.length;
      const words = el('span', 'pdf-chosen', some ? `${some} chosen` : 'Click a page to choose it, twice to open it. Drag to move.');
      words.style.cssText = 'font-size:12.5px;color:var(--text-muted);';
      show.append(action(all ? 'Choose none' : 'Choose all', () => { desk.chosen = new Set(all ? [] : desk.pages.map((p) => p.key)); desk.redraw(); }), words);
      parts.push(row('Chosen',
        action('Turn left', () => turnPages(desk, desk.chosen, -90), false, off), action('Turn right', () => turnPages(desk, desk.chosen, 90), false, off),
        action('Move forward', () => shift(desk, desk.chosen, -1), false, off || desk.chosen.has(desk.pages[0].key)), action('Move back', () => shift(desk, desk.chosen, 1), false, off || desk.chosen.has(desk.pages.at(-1).key)),
        action('Delete', () => deletePages(desk), false, off || all),
        action('Save as one file', () => { const pages = chosenPages(desk); save(desk, [{ pages, name: partName(desk, pages) }]); }, false, off),
        action('Save one by one', () => save(desk, chosenPages(desk).slice(0, 200).map((p) => ({ pages: [p], name: partName(desk, [p]) }))), false, off || some < 2)),
      pagesView(desk));
    } else {
      const which = el('span', 'pdf-which', `${desk.at + 1} of ${desk.pages.length}`);
      which.style.cssText = 'font-size:13px;color:var(--text-soft);';
      const grow = (by) => () => { endWriting(desk); desk.zoom = Math.min(4, Math.max(0.5, desk.zoom * by)); desk.redraw(); };
      show.append(action('Previous', () => flip(-1), false, desk.at === 0), which, action('Next', () => flip(1), false, desk.at === desk.pages.length - 1),
        action('Smaller', grow(0.8), false, desk.zoom <= 0.51), action('Larger', grow(1.25), false, desk.zoom >= 3.9),
        action('Turn', () => { endWriting(desk); turnPages(desk, new Set([desk.pages[desk.at].key]), 90); }, false, desk.busy));
      parts.push(...toolRows(desk));
      if (desk.tool === 'Sign' && desk.pad) parts.push(signPad(desk));
      parts.push(pageView(desk, Math.max(240, page.clientWidth || 640)));
    }
    page.replaceChildren(...parts, foot, picker);
    if (desk.view === 'Pages' && desk.focus) { desk.cells.get(desk.focus)?.node.focus({ preventScroll: true }); desk.focus = null; } else if (had && !page.contains(document.activeElement)) ((had.matches('button') && [...page.querySelectorAll('button:not(:disabled)')].find((b) => label(b) === label(had))) || page).focus({ preventScroll: true });
  };
  desk.redraw();

  if (given && desk.given !== given.url) {
    desk.given = given.url;
    callbacks.onTaken();
    fetch(given.url).then((r) => { if (!r.ok) throw new Error(); return r.blob(); })
      .then((b) => addFiles(desk, [{ file: b, name: given.name }]))
      .catch(() => { desk.notes = [`${given.name} could not be opened.`]; desk.redraw(); });
  }
}
