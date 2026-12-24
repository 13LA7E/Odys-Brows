// The Pictures page (Q-29): crop, turn, resize and convert pictures. Laid out like Downloads; not
// one of the design boards. The engine reads and writes the files; nothing leaves this computer.

import { hiddenDetails, withoutDetails } from './picturefile.js';
import { saveFile } from './savefile.js';

const FORMATS = { JPG: ['image/jpeg', 'jpg'], PNG: ['image/png', 'png'], WebP: ['image/webp', 'webp'] };
const LIMITS = { Any: 0, '5 MB': 5e6, '2 MB': 2e6, '1 MB': 1e6, '500 KB': 5e5 };
const SHAPES = { Free: 0, '1:1': 1, '4:3': 4 / 3, '3:2': 3 / 2, '16:9': 16 / 9 };
const LONGEST = 16384; // a side the engine can draw
const LARGEST = 120e6; // pixels: more than any phone takes, half a gigabyte of memory
const PLAIN = { turn: 0, flip: false, crop: null, width: null };

const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};
const size = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1e3))} KB`);

/** Width and height as it stands after turning, before cropping. */
const turned = (p) => (p.edit.turn % 2 ? [p.h, p.w] : [p.w, p.h]);
const cropOf = (p) => { const [w, h] = turned(p); return p.edit.crop || { x: 0, y: 0, w, h }; };
/** Width and height of what is saved. */
export function outSize(p) {
  const c = cropOf(p);
  const w = p.edit.width || Math.round(c.w);
  return [w, Math.max(1, Math.round((w * c.h) / c.w))];
}

/** Draws the part `c` of the turned picture over the whole canvas. */
function draw(canvas, p, c, w, h, paper) {
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (paper) { ctx.fillStyle = 'white'; ctx.fillRect(0, 0, w, h); } // a JPEG has no see-through parts
  ctx.imageSmoothingQuality = 'high';
  ctx.scale(w / c.w, h / c.h);
  ctx.translate(-c.x, -c.y);
  const [tw] = turned(p);
  if (p.edit.flip) { ctx.translate(tw, 0); ctx.scale(-1, 1); }
  if (p.edit.turn === 1) { ctx.translate(p.h, 0); ctx.rotate(Math.PI / 2); }
  if (p.edit.turn === 2) { ctx.translate(p.w, p.h); ctx.rotate(Math.PI); }
  if (p.edit.turn === 3) { ctx.translate(0, p.w); ctx.rotate(-Math.PI / 2); }
  ctx.drawImage(p.img, 0, 0, p.w, p.h);
}

async function encode(p, format, quality, limit) {
  const [type] = FORMATS[format];
  let [w, h] = outSize(p);
  const c = cropOf(p);
  const untouched = JSON.stringify(p.edit) === JSON.stringify(PLAIN);
  if (untouched && format === 'JPG' && p.type === 'image/jpeg' && !p.hidden.turned && quality == null) {
    const same = withoutDetails(new Uint8Array(await p.file.arrayBuffer()));
    if (same && (!limit || same.size <= limit)) return { blob: same, w, h, same: true };
  }
  const canvas = new OffscreenCanvas(1, 1);
  const best = quality ?? 0.9;
  for (let pass = 0; pass < 12; pass += 1) {
    draw(canvas, p, c, w, h, format === 'JPG');
    let blob = await canvas.convertToBlob({ type, quality: best });
    if (!limit || blob.size <= limit) return { blob, w, h };
    if (format !== 'PNG') {
      // The best quality that fits; below 0.45 a smaller picture looks better than a coarse one.
      let low = 0.45;
      let high = best;
      let fits = null;
      for (let i = 0; i < 6 && high > low; i += 1) {
        const q = i === 0 ? low : (low + high) / 2;
        blob = await canvas.convertToBlob({ type, quality: q });
        if (blob.size <= limit) { fits = blob; low = q; } else if (i === 0) break; else high = q;
      }
      if (fits) return { blob: fits, w, h };
    }
    const less = Math.min(0.9, Math.sqrt(limit / blob.size) * 0.97);
    w = Math.max(1, Math.round(w * less));
    h = Math.max(1, Math.round(h * less));
  }
  throw new Error('This picture could not be made that small.');
}

/** Reads one file. Throws a sentence for the person. */
async function open(file, name) {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let img;
  try {
    img = await createImageBitmap(file); // turned the way the camera was held
  } catch (_) {
    // A drawing (SVG) has to go through an image element, where it can run and load nothing.
    if (!/svg/.test(file.type) && !/\.svg$/i.test(name)) throw new Error(/\.(heic|heif)$/i.test(name) ? `${name} is a HEIC picture, which this browser can't read.` : `${name} is not a picture this browser can read.`);
    const url = URL.createObjectURL(new Blob([bytes], { type: 'image/svg+xml' }));
    try {
      const drawing = new Image();
      drawing.src = url;
      await drawing.decode();
      const w = drawing.naturalWidth || 1024;
      const h = drawing.naturalHeight || Math.round((w * 3) / 4);
      const canvas = new OffscreenCanvas(w, h);
      canvas.getContext('2d').drawImage(drawing, 0, 0, w, h);
      img = await createImageBitmap(canvas);
    } catch (__) { throw new Error(`${name} is not a picture this browser can read.`); } finally { URL.revokeObjectURL(url); }
  }
  if (img.width > LONGEST || img.height > LONGEST || img.width * img.height > LARGEST) {
    img.close();
    throw new Error(`${name} is too large to work on here.`);
  }
  let moving = false;
  if (/gif|webp|png/.test(file.type) && window.ImageDecoder) {
    try {
      const d = new ImageDecoder({ data: bytes, type: file.type });
      await d.tracks.ready;
      moving = d.tracks.selectedTrack.animated;
      d.close();
    } catch (_) { /* then it is a still picture to us */ }
  }
  return { w: img.width, h: img.height, img, hidden: hiddenDetails(bytes), moving };
}

const desks = new Map(); // by tab: what is being worked on, kept while you look at other tabs

function newDesk() {
  return { items: [], at: 0, format: null, quality: null, limit: 'Any', shape: 'Free', cropping: false, notes: [], saved: null, busy: '', result: null, run: 0, redraw: () => {} };
}

/** Shows only the picture in front decoded: twenty photos would fill the memory. */
async function bring(desk, at) {
  const p = desk.items[at];
  if (!p) return;
  if (!p.img) Object.assign(p, await open(p.file, p.name));
  desk.items.forEach((o) => { if (o !== p && o.img) { o.img.close(); o.img = null; } });
  desk.at = at;
}

async function addFiles(desk, files) {
  desk.notes = [];
  desk.saved = null;
  desk.busy = 'Opening…';
  desk.redraw();
  let first = null;
  for (const { file, name } of files.slice(0, 200)) {
    try {
      const p = { file, name, type: file.type, edit: { ...PLAIN }, past: [], ...(await open(file, name)) };
      const small = Math.min(1, 96 / Math.min(p.w, p.h));
      p.thumb = document.createElement('canvas');
      draw(p.thumb, p, { x: 0, y: 0, w: p.w, h: p.h }, Math.max(1, Math.round(p.w * small)), Math.max(1, Math.round(p.h * small)));
      desk.items.push(p);
      if (first == null) first = desk.items.length - 1; else { p.img.close(); p.img = null; }
    } catch (e) { desk.notes.push(e.message); }
  }
  desk.busy = '';
  if (first != null) await bring(desk, first);
  if (!desk.format && desk.items.length) {
    const p = desk.items[0];
    desk.format = p.type === 'image/png' || /svg|gif/.test(p.type) ? 'PNG' : 'JPG';
  }
  desk.cropping = false;
  desk.redraw();
}

function change(desk, edit) {
  const p = desk.items[desk.at];
  p.past.push(p.edit);
  if (p.past.length > 60) p.past.shift();
  p.edit = { ...p.edit, ...edit };
  desk.redraw();
}

function turn(desk, right) {
  const p = desk.items[desk.at];
  const [w, h] = turned(p);
  const c = p.edit.crop;
  const crop = c && (right ? { x: h - c.y - c.h, y: c.x, w: c.h, h: c.w } : { x: c.y, y: w - c.x - c.w, w: c.h, h: c.w });
  const step = right === p.edit.flip ? 3 : 1; // seen in a mirror, right is left
  const width = p.edit.width && outSize(p)[1];
  change(desk, { turn: (p.edit.turn + step) % 4, crop, width });
}

function mirror(desk, upright) {
  const p = desk.items[desk.at];
  const [w, h] = turned(p);
  const c = p.edit.crop;
  const crop = c && (upright ? { ...c, y: h - c.y - c.h } : { ...c, x: w - c.x - c.w });
  change(desk, { flip: !p.edit.flip, turn: (p.edit.turn + (upright ? 2 : 0)) % 4, crop });
}

/** The largest frame of a shape around the middle of `c`, inside the picture. */
function shaped(p, c, ratio) {
  if (!ratio) return c;
  const [tw, th] = turned(p);
  const w = Math.min(Math.max(c.w, c.h * ratio), tw, th * ratio);
  const h = w / ratio;
  const x = Math.min(Math.max(0, c.x + c.w / 2 - w / 2), tw - w);
  const y = Math.min(Math.max(0, c.y + c.h / 2 - h / 2), th - h);
  return { x, y, w, h };
}

/** Moves or stretches the frame by (dx, dy) picture pixels; `grip` is e.g. 'nw', 'e' or 'move'. */
export function stretch(start, grip, dx, dy, tw, th, ratio) {
  const least = Math.min(16, tw, th);
  if (grip === 'move') {
    return { ...start, x: Math.min(Math.max(0, start.x + dx), tw - start.w), y: Math.min(Math.max(0, start.y + dy), th - start.h) };
  }
  let left = start.x;
  let top = start.y;
  let right = start.x + start.w;
  let bottom = start.y + start.h;
  if (grip.includes('w')) left = Math.min(Math.max(0, left + dx), right - least);
  if (grip.includes('e')) right = Math.max(Math.min(tw, right + dx), left + least);
  if (grip.includes('n')) top = Math.min(Math.max(0, top + dy), bottom - least);
  if (grip.includes('s')) bottom = Math.max(Math.min(th, bottom + dy), top + least);
  if (ratio) {
    // The side being pulled decides; the other follows as far as the picture goes.
    let w = right - left;
    let h = bottom - top;
    if (grip === 'n' || grip === 's') w = h * ratio; else h = w / ratio;
    const roomX = grip.includes('w') ? right : tw - left;
    const roomY = grip.includes('n') ? bottom : th - top;
    const less = Math.min(1, roomX / w, roomY / h);
    w *= less;
    h *= less;
    if (grip.includes('w')) left = right - w; else right = left + w;
    if (grip.includes('n')) top = bottom - h; else bottom = top + h;
  }
  return { x: left, y: top, w: right - left, h: bottom - top };
}

// ---- drawing the page -------------------------------------------------------------

function action(label, run, strong, off) {
  const b = el('button', 'pictures-action', label);
  b.disabled = !!off;
  b.style.cssText = `border:0;background:none;font:inherit;font-size:13.5px;padding:6px 0;cursor:${off ? 'default' : 'pointer'};color:var(${off ? '--node' : strong ? '--accent' : '--text-soft'});flex:none;`;
  b.addEventListener('click', run);
  return b;
}

function segments(name, options, selected, pick) {
  const box = el('div', 'pictures-segments');
  box.setAttribute('role', 'group');
  box.setAttribute('aria-label', name);
  box.style.cssText = 'display:flex;padding:3px;border-radius:10px;background:var(--w-field);';
  options.forEach((o) => {
    const b = el('button', null, o);
    const on = o === selected;
    b.setAttribute('aria-pressed', on);
    b.style.cssText = `border:0;font:inherit;padding:0 13px;margin:0;cursor:pointer;height:30px;border-radius:7px;font-size:13px;background:${on ? 'var(--w-segment-selected)' : 'transparent'};color:var(${on ? '--text-strong' : '--text-muted'});`;
    b.addEventListener('click', () => pick(o));
    box.append(b);
  });
  return box;
}

function row(name, ...parts) {
  const r = el('div', 'pictures-row');
  r.style.cssText = 'display:flex;align-items:center;flex-wrap:wrap;gap:8px 18px;min-height:44px;';
  const label = el('div', null, name);
  label.style.cssText = 'width:72px;flex:none;font-size:13px;color:var(--text-muted);';
  r.append(label, ...parts);
  return r;
}

function numberField(name, value, most, commit) {
  const i = el('input');
  i.type = 'text';
  i.inputMode = 'numeric';
  i.value = value;
  i.setAttribute('aria-label', name);
  i.className = `pictures-${name.toLowerCase()}`;
  i.style.cssText = 'width:74px;height:36px;box-sizing:border-box;border:0;border-radius:10px;background:var(--w-field);color:var(--text);font:inherit;font-size:14px;text-align:center;';
  const done = () => {
    const n = Math.round(Number(i.value));
    if (!(n >= 1) || n === value) { i.value = value; return; }
    commit(Math.min(n, most));
  };
  i.addEventListener('change', done);
  i.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) i.blur(); });
  return i;
}

/** The picture, with the crop frame over it while cropping. */
function stage(desk, p, room) {
  const box = el('div', 'pictures-stage');
  const c = desk.cropping ? { x: 0, y: 0, w: turned(p)[0], h: turned(p)[1] } : cropOf(p);
  const scale = Math.min(room.w / c.w, room.h / c.h, 1);
  const w = Math.max(1, Math.round(c.w * scale));
  const h = Math.max(1, Math.round(c.h * scale));
  box.style.cssText = `position:relative;width:${w}px;height:${h}px;touch-action:none;user-select:none;`;
  const canvas = el('canvas', 'pictures-view');
  const sharp = window.devicePixelRatio || 1;
  draw(canvas, p, c, Math.max(1, Math.min(Math.round(w * sharp), LONGEST)), Math.max(1, Math.min(Math.round(h * sharp), LONGEST)));
  canvas.style.cssText = 'display:block;width:100%;height:100%;border-radius:4px;background:var(--w-field);';
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', p.name);
  box.append(canvas);
  if (!desk.cropping) return box;

  const [tw, th] = turned(p);
  const dark = el('div');
  dark.style.cssText = 'position:absolute;inset:0;overflow:hidden;pointer-events:none;';
  const hole = el('div');
  dark.append(hole);
  const frame = el('div', 'pictures-crop');
  frame.tabIndex = 0;
  frame.setAttribute('role', 'group');
  frame.setAttribute('aria-label', 'Crop frame. Arrow keys move it, with Shift they stretch it.');
  const grips = { nw: [0, 0], n: [50, 0], ne: [100, 0], e: [100, 50], se: [100, 100], s: [50, 100], sw: [0, 100], w: [0, 50] };
  for (const [g, [x, y]] of Object.entries(grips)) {
    const dot = el('div');
    dot.dataset.grip = g;
    dot.style.cssText = `position:absolute;left:${x}%;top:${y}%;width:22px;height:22px;margin:-11px 0 0 -11px;cursor:${g}-resize;display:grid;place-items:center;`;
    const seen = el('div');
    seen.style.cssText = 'width:9px;height:9px;border-radius:50%;background:var(--accent);pointer-events:none;';
    dot.append(seen);
    frame.append(dot);
  }
  const place = () => {
    const f = desk.frame;
    const at = `left:${(f.x / tw) * 100}%;top:${(f.y / th) * 100}%;width:${(f.w / tw) * 100}%;height:${(f.h / th) * 100}%;`;
    hole.style.cssText = `position:absolute;${at}box-shadow:0 0 0 9999px var(--page-dim);`;
    frame.style.cssText = `position:absolute;${at}box-sizing:border-box;border:1px solid var(--accent);cursor:move;outline:none;`;
    if (desk.sizeLine) desk.sizeLine.textContent = `${Math.round(f.w)} × ${Math.round(f.h)}`;
  };
  place();
  frame.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    frame.focus({ preventScroll: true });
    frame.setPointerCapture(e.pointerId);
    const grip = e.target.dataset.grip || 'move';
    const start = desk.frame;
    const px = tw / box.clientWidth;
    const move = (m) => { desk.frame = stretch(start, grip, (m.clientX - e.clientX) * px, (m.clientY - e.clientY) * px, tw, th, SHAPES[desk.shape]); place(); };
    const up = () => { frame.removeEventListener('pointermove', move); frame.removeEventListener('pointerup', up); frame.removeEventListener('pointercancel', up); };
    frame.addEventListener('pointermove', move);
    frame.addEventListener('pointerup', up);
    frame.addEventListener('pointercancel', up);
  });
  frame.addEventListener('keydown', (e) => {
    const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!way) return;
    e.preventDefault();
    const by = Math.max(1, Math.round(tw / 200));
    const grip = !e.shiftKey ? 'move' : way[0] ? 'e' : 's';
    desk.frame = stretch(desk.frame, grip, way[0] * by, way[1] * by, tw, th, SHAPES[desk.shape]);
    place();
  });
  box.append(dark, frame);
  return box;
}

function hiddenLine(p) {
  const h = p.hidden;
  const what = [h.place && 'where it was taken', h.camera && `the camera (${h.camera})`, h.time && 'when'].filter(Boolean);
  if (!what.length) return '';
  const list = what.length > 1 ? `${what.slice(0, -1).join(', ')} and ${what.at(-1)}` : what[0];
  return `Hidden in this file: ${list}. That stays out of what you save.`;
}

const stem = (name) => name.replace(/\.[a-z0-9]{1,5}$/i, '') || 'Picture';

/** Works out the file as it would be saved, a moment after the last change, to show its size. */
function measure(desk, line) {
  const p = desk.items[desk.at];
  desk.run += 1;
  const run = desk.run;
  desk.result = null;
  if (desk.cropping) return;
  setTimeout(async () => {
    if (run !== desk.run || !p.img) return;
    try {
      const made = await encode(p, desk.format, desk.quality, LIMITS[desk.limit]);
      if (run !== desk.run) return;
      desk.result = { p, ...made };
      const [w] = outSize(p);
      line.textContent = `Will be ${size(made.blob.size)}, was ${size(p.file.size)}${made.w !== w ? ` · made smaller: ${made.w} × ${made.h}` : ''}${made.same ? ' · the picture itself is not touched' : ''}`;
    } catch (e) { if (run === desk.run) line.textContent = e.message; }
  }, 250);
}

async function save(desk, all) {
  if (desk.busy) return;
  desk.busy = 'Saving…';
  desk.saved = null;
  desk.notes = [];
  desk.redraw();
  const which = all ? desk.items.map((_, i) => i) : [desk.at];
  const back = desk.at;
  const saved = [];
  for (const i of which) {
    const p = desk.items[i];
    try {
      const ready = desk.result && desk.result.p === p ? desk.result : null;
      if (!p.img) await bring(desk, i);
      const made = ready || await encode(p, desk.format, desk.quality, LIMITS[desk.limit]);
      saved.push(await saveFile(made.blob, `${stem(p.name)}.${FORMATS[desk.format][1]}`));
    } catch (e) { desk.notes.push(which.length > 1 ? `${p.name}: ${e.message}` : e.message); }
    if (all) { desk.busy = `Saving ${saved.length} of ${which.length}…`; if (desk.busyLine) desk.busyLine.textContent = desk.busy; }
  }
  await bring(desk, back).catch(() => {});
  desk.busy = '';
  if (saved.length) desk.saved = { path: saved[0].path, text: saved.length === 1 ? `Saved ${saved[0].name}, ${size(saved[0].size)}.` : `Saved ${saved.length} pictures.` };
  desk.redraw();
}

function noteLines(desk, callbacks) {
  const box = el('div', 'pictures-notes');
  box.setAttribute('role', 'status');
  box.style.cssText = 'font-size:13.5px;color:var(--text-soft);line-height:1.6;';
  if (desk.busy || desk.saved || desk.notes.length) box.style.marginBottom = '12px';
  if (desk.busy) box.append(desk.busyLine = el('div', null, desk.busy));
  if (desk.saved) {
    const line = el('div', 'pictures-saved');
    line.style.cssText = 'display:flex;gap:14px;align-items:baseline;';
    line.append(el('span', null, desk.saved.text), action('Show in folder', () => callbacks.onShow(desk.saved.path)));
    box.append(line);
  }
  desk.notes.slice(0, 6).forEach((n) => box.append(el('div', 'pictures-problem', n)));
  return box;
}

/** `given`: a picture the shell hands over ({ url, name }), from "Edit" on the Downloads page. */
export function renderPicturesPage(container, { tab, tabs, given }, callbacks) {
  for (const [id, d] of desks) if (!tabs.includes(id)) { d.items.forEach((p) => p.img?.close()); desks.delete(id); }
  if (!desks.has(tab)) desks.set(tab, newDesk());
  const desk = desks.get(tab);

  const page = el('div', 'pictures-page');
  page.style.cssText = 'position:absolute;left:120px;top:56px;width:min(820px, calc(100% - 200px));padding-bottom:140px;';
  container.replaceChildren(page);

  const picker = el('input', 'pictures-file');
  picker.type = 'file';
  picker.multiple = true;
  picker.accept = 'image/*';
  picker.style.display = 'none';
  const take = (list) => {
    const files = [...list].filter(Boolean).map((file) => ({ file, name: file.name || 'Pasted.png' }));
    if (files.length && !desk.busy) addFiles(desk, files);
  };
  picker.addEventListener('change', () => { take(picker.files); picker.value = ''; });
  container.addEventListener('dragover', (e) => { if (e.dataTransfer?.types?.includes('Files')) e.preventDefault(); });
  container.addEventListener('drop', (e) => { e.preventDefault(); take(e.dataTransfer?.files || []); });
  const paste = (e) => {
    if (!container.isConnected) { document.removeEventListener('paste', paste); return; }
    const files = [...(e.clipboardData?.files || [])].filter((f) => f.type.startsWith('image/'));
    if (files.length) { e.preventDefault(); take(files); }
  };
  document.addEventListener('paste', paste);

  desk.redraw = () => {
    const p = desk.items[desk.at];
    const head = el('div');
    head.style.cssText = 'display:flex;align-items:baseline;gap:20px;margin-bottom:20px;';
    const title = el('div', 'pictures-title', 'Pictures');
    title.style.cssText = 'flex:1;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    head.append(title);
    const foot = el('div', 'pictures-foot', 'Your pictures stay on this computer. Saving makes a new file in your downloads folder; the old one is not changed.');
    foot.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:22px;';

    if (!p || !p.img) {
      const drop = el('button', 'pictures-drop');
      drop.style.cssText = 'display:block;width:100%;height:240px;border:1px dashed var(--w-trail);border-radius:14px;background:none;color:var(--text-muted);font:inherit;font-size:15px;cursor:pointer;';
      drop.append(el('span', null, desk.busy || 'Drop pictures here, paste one, or '));
      if (!desk.busy) { const s = el('span', null, 'choose them'); s.style.color = 'var(--accent)'; drop.append(s); }
      drop.addEventListener('click', () => picker.click());
      const notes = noteLines({ ...desk, busy: '' }, callbacks);
      notes.style.marginTop = '14px';
      page.replaceChildren(head, drop, notes, foot, picker);
      return;
    }

    const over = () => { desk.items.forEach((x) => x.img?.close()); Object.assign(desk, newDesk(), { redraw: desk.redraw, run: desk.run + 1 }); desk.redraw(); };
    if (!desk.cropping) {
      head.append(action('Save', () => save(desk, false), true, desk.busy));
      if (desk.items.length > 1) head.append(action(`Save all ${desk.items.length}`, () => save(desk, true), true, desk.busy));
    }
    head.append(action('Add pictures', () => picker.click(), false, desk.busy), action('Close', over, false, desk.busy));

    const parts = [head];
    if (desk.items.length > 1) {
      const strip = el('div', 'pictures-strip');
      strip.style.cssText = 'display:flex;gap:8px;overflow-x:auto;padding:4px 4px 14px;scrollbar-width:thin;scrollbar-color:var(--w-trail) transparent;';
      desk.items.forEach((x, i) => {
        const b = el('button');
        b.setAttribute('aria-label', x.name);
        b.setAttribute('aria-pressed', i === desk.at);
        b.style.cssText = `border:0;padding:0;background:none;flex:none;width:56px;height:56px;border-radius:8px;cursor:pointer;${i === desk.at ? 'box-shadow:0 0 0 2px var(--accent);' : ''}`;
        x.thumb.style.cssText = 'width:56px;height:56px;object-fit:cover;border-radius:8px;display:block;background:var(--w-segment-selected);';
        b.append(x.thumb);
        b.addEventListener('click', async () => {
          if (desk.busy || i === desk.at) return;
          desk.cropping = false;
          try { await bring(desk, i); } catch (e) { desk.notes = [e.message]; }
          desk.redraw();
        });
        strip.append(b);
      });
      parts.push(strip);
    }

    const about = el('div', 'pictures-about');
    about.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin:10px 0 12px;line-height:1.6;';
    const [tw, th] = turned(p);
    about.append(el('div', null, `${p.name} · ${tw} × ${th} · ${size(p.file.size)}`));
    if (hiddenLine(p)) about.append(el('div', 'pictures-hidden', hiddenLine(p)));
    if (p.moving) about.append(el('div', null, 'This one moves. Only its first picture is kept.'));
    parts.push(stage(desk, p, { w: Math.max(200, page.clientWidth || 640), h: Math.max(220, Math.min(560, window.innerHeight - 470)) }), about);

    if (desk.cropping) {
      const line = el('div', 'pictures-cropsize', `${Math.round(desk.frame.w)} × ${Math.round(desk.frame.h)}`);
      line.style.cssText = 'font-size:13px;color:var(--text-soft);min-width:96px;';
      desk.sizeLine = line;
      parts.push(
        row('Shape', segments('Shape', Object.keys(SHAPES), desk.shape, (s) => { desk.shape = s; desk.frame = shaped(p, desk.frame, SHAPES[s]); desk.redraw(); }), line),
        row('', action('Crop', () => {
          const f = desk.frame;
          const crop = { x: Math.round(f.x), y: Math.round(f.y), w: Math.max(1, Math.round(f.w)), h: Math.max(1, Math.round(f.h)) };
          crop.w = Math.min(crop.w, tw - crop.x);
          crop.h = Math.min(crop.h, th - crop.y);
          desk.cropping = false;
          change(desk, { crop: crop.w === tw && crop.h === th ? null : crop, width: null });
        }, true), action('Cancel', () => { desk.cropping = false; desk.redraw(); })));
    } else {
      const c = cropOf(p);
      const [w, h] = outSize(p);
      const most = (side, other) => Math.floor(Math.min(LONGEST, (LONGEST * side) / other, Math.sqrt((LARGEST * side) / other)));
      const width = (n) => change(desk, { width: n === Math.round(c.w) ? null : Math.max(1, n) });
      const share = (n) => action(`${n} %`, () => width(Math.round((c.w * n) / 100)));
      const line = el('div', 'pictures-result', 'Working out the size…');
      line.style.color = 'var(--text-soft)';
      about.append(line);
      parts.push(
        row('Picture',
          action('Crop', () => { desk.cropping = true; desk.shape = 'Free'; desk.frame = { ...c }; desk.redraw(); }),
          action('Turn left', () => turn(desk, false)), action('Turn right', () => turn(desk, true)),
          action('Mirror', () => mirror(desk, false)), action('Flip', () => mirror(desk, true)),
          action('Undo', () => { p.edit = p.past.pop(); desk.redraw(); }, false, !p.past.length)),
        row('Size', numberField('Width', w, most(c.w, c.h), width), el('span', null, '×'),
          numberField('Height', h, most(c.h, c.w), (n) => width(Math.round((n * c.w) / c.h))), share(100), share(50), share(25)),
        row('Save as', segments('Save as', Object.keys(FORMATS), desk.format, (f) => { desk.format = f; desk.redraw(); })));
      if (desk.format !== 'PNG') {
        const q = el('input', 'pictures-quality');
        q.type = 'range';
        q.min = 30;
        q.max = 100;
        q.value = Math.round((desk.quality ?? 0.9) * 100);
        q.setAttribute('aria-label', 'Quality');
        q.style.cssText = 'width:220px;accent-color:var(--accent);';
        const shown = el('span', null, `${q.value} %`);
        shown.style.cssText = 'font-size:13px;color:var(--text-soft);width:44px;';
        q.addEventListener('input', () => { shown.textContent = `${q.value} %`; desk.quality = q.value / 100; measure(desk, line); });
        parts.push(row('Quality', q, shown));
      }
      parts.push(
        row('At most', segments('At most', Object.keys(LIMITS), desk.limit, (l) => { desk.limit = l; desk.redraw(); })));
      if (!desk.busy) measure(desk, line);
    }
    // What was saved stands at the top, by the button.
    parts.splice(1, 0, noteLines(desk, callbacks));
    page.replaceChildren(...parts, foot, picker);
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
