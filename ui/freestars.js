// The free stars (G5, G6): the shortcuts and the pinned tabs, each at its own place in the sky beside
// the trail. They are joined to it only by what was really opened from them, or they from it.
import { interfaceScale } from './interface.js';
import { springy } from './spring.js';

/** The shortcuts, each at its first place. Pinned tabs get the places after them (`SHORTCUTS` in lib.rs). */
const FIRST = ['Mail', 'Calendar', 'Notes', 'Files', 'Maps', 'AI', 'Odysseus'];
const ROW = 42;
export const SIZE = 32;

/** A number from 0 to 1 that is always the same for the same place. */
const chance = (n) => { const x = Math.sin(n * 127.1 + 11.7) * 43758.5453; return x - Math.floor(x); };
const swing = (n, by) => Math.round((chance(n) * 2 - 1) * by);

/** How many news a title speaks of: "Inbox (3)" says three. */
export const newsIn = (title) => Number(/\((\d{1,5})\+?\)/.exec(title || '')?.[1] || 0);

/** What stands in the sky: the shortcuts with their open tab, if there is one, and the pinned tabs. */
export function freeStars(pins, tabs, places = {}) {
  const apps = pins.map((pin) => ({
    key: pin.name, pin, tab: tabs.find((t) => !t.pinned && t.app === pin.name),
    place: places[pin.name] ?? FIRST.indexOf(pin.name),
  }));
  for (const tab of tabs) if (tab.pinned) apps.push({ key: `tab ${tab.id}`, tab, place: tab.place ?? null });
  return apps;
}

/** Gives every star a place of its own: where two want the same one, the later takes the next free one. */
export function settle(apps) {
  const taken = new Set();
  const later = [];
  for (const a of apps) {
    if (a.place == null || taken.has(a.place)) later.push(a);
    else taken.add(a.place);
  }
  for (const a of later) {
    let p = a.place ?? FIRST.length;
    while (taken.has(p)) p += 1;
    a.place = p;
    taken.add(p);
  }
  return [...apps].sort((a, b) => a.place - b.place);
}

/**
 * Where the stars stand, in units from the top left of their part of the sky. Wide: six in a row, each
 * a little off its place; rows nobody stands in are left out. Narrow: one below the other, or two
 * beside each other when one column would take more than `room`.
 */
export function layOut(apps, wide, room) {
  const stars = settle(apps);
  const at = new Map();
  if (wide) {
    const rows = [...new Set(stars.map((a) => Math.floor(a.place / 6)))];
    for (const a of stars) {
      at.set(a.key, {
        x: 13 + 41 * (a.place % 6) + swing(a.place + 1, 4),
        y: 5 + ROW * rows.indexOf(Math.floor(a.place / 6)) + swing(a.place + 77, 5),
        w: SIZE, h: SIZE,
      });
    }
    return { stars, at, rows, height: Math.max(1, rows.length) * ROW };
  }
  const two = stars.length * 36 > room;
  const w = two ? 26 : SIZE;
  stars.forEach((a, i) => at.set(a.key, {
    x: two ? 2 + 26 * (i % 2) : 12 + swing(a.place + 1, 5),
    y: two ? 3 + 33 * Math.floor(i / 2) + swing(a.place + 77, 2) : 2 + 36 * i + swing(a.place + 77, 2),
    w, h: w,
  }));
  return { stars, at, rows: null, height: two ? Math.ceil(stars.length / 2) * 33 : stars.length * 36 };
}

/** The place under a point of that part of the sky; where a star stands, the two change places. */
export function placeAt(field, x, y) {
  if (field.rows) {
    const col = Math.max(0, Math.min(5, Math.round((x - 13) / 41)));
    const row = Math.max(0, Math.round((y - 5) / ROW));
    const last = field.rows[field.rows.length - 1] ?? -1;
    return (field.rows[row] ?? last + 1) * 6 + col;
  }
  let best = null;
  for (const a of field.stars) {
    const p = field.at.get(a.key);
    const far = Math.hypot(p.x - x, p.y - y);
    if (!best || far < best.far) best = { far, place: a.place };
  }
  return best?.place ?? 0;
}

/** Puts a star at a place. Returns the stars that moved, with their new places. */
export function moveTo(field, key, place) {
  const star = field.stars.find((a) => a.key === key);
  if (!star || star.place === place || place < 0 || place >= 600) return [];
  const there = field.stars.find((a) => a.place === place);
  if (there) there.place = star.place;
  star.place = place;
  return there ? [star, there] : [star];
}

/** Which stars are joined to which tabs of the trail. */
export function linksOf(stars, trail) {
  const out = [];
  for (const a of stars) {
    if (!a.tab) continue;
    for (const t of trail) if (t.parent === a.tab.id || a.tab.parent === t.id) out.push({ star: a.key, tab: t.id });
  }
  return out;
}

/** One line for a star and all its tabs: out of the star, down a lane at the edge, to each tab. */
export function linkPath(from, lane, ends) {
  const last = Math.max(...ends.map((e) => e.y));
  const turn = Math.min(from.y + 26, last - 10);
  let d = `M${from.x} ${from.y}C${from.x} ${from.y + 20} ${lane} ${turn - 14} ${lane} ${turn}V${last - 8}`;
  for (const e of ends) d += `M${lane} ${e.y - 8}Q${lane} ${e.y} ${Math.min(lane + 8, e.x)} ${e.y}H${e.x}`;
  return d;
}

/** Moving a star: with the pointer, or with Shift and an arrow key. `moved(key, place)` is told once. */
export function movable(button, star, field, moved) {
  button.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    const scale = interfaceScale();
    const from = field.at.get(star.key);
    const start = { x: e.clientX, y: e.clientY };
    let off = null;
    const move = (ev) => {
      const x = (ev.clientX - start.x) / scale;
      const y = (ev.clientY - start.y) / scale;
      if (!off && Math.hypot(x, y) < 5) return;
      off = { x, y };
      button.classList.add('star-held');
      button.style.transform = `translate(${x}px, ${y}px)`;
    };
    const end = (ev) => {
      for (const [name, f] of [['pointermove', move], ['pointerup', end], ['pointercancel', end]]) window.removeEventListener(name, f, true);
      button.classList.remove('star-held');
      button.style.transform = '';
      if (!off) return;
      // The click that follows letting go is not meant as one.
      const stop = (c) => { c.stopPropagation(); c.preventDefault(); };
      window.addEventListener('click', stop, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', stop, true), 0);
      if (ev.type === 'pointerup') {
        stood.set(star.key, { x: from.x + off.x, y: from.y + off.y });
        moved(star.key, placeAt(field, from.x + off.x, from.y + off.y));
      }
    };
    for (const [name, f] of [['pointermove', move], ['pointerup', end], ['pointercancel', end]]) window.addEventListener(name, f, true);
  });
  button.setAttribute('aria-keyshortcuts', 'Shift+ArrowLeft Shift+ArrowRight Shift+ArrowUp Shift+ArrowDown');
  button.addEventListener('keydown', (e) => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!step || !e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    e.stopPropagation();
    const i = field.stars.indexOf(star);
    const place = field.rows
      ? placeAt(field, 13 + 41 * ((star.place % 6) + step[0]), 5 + ROW * (field.rows.indexOf(Math.floor(star.place / 6)) + step[1]))
      : field.stars[i + step[0] + step[1]]?.place ?? star.place;
    refocus = star.key;
    moved(star.key, place);
  });
}

// Where each star stood when it was last drawn, so that it goes to a new place instead of jumping.
const stood = new Map();
let refocus = null;
let drawnIn = '';
/** After drawing: stars that stand elsewhere than before go there, and the moved one keeps the focus. */
export function settleIn(buttons, field, scene) {
  const moving = drawnIn === scene && springy();
  drawnIn = scene;
  const css = getComputedStyle(document.documentElement);
  for (const [key, b] of buttons) {
    const now = field.at.get(key);
    const was = stood.get(key);
    stood.set(key, now);
    if (moving && was && (was.x !== now.x || was.y !== now.y)) {
      b.animate([{ transform: `translate(${was.x - now.x}px, ${was.y - now.y}px)` }, { transform: 'none' }], {
        duration: parseFloat(css.getPropertyValue('--dur-spring')) || 420, easing: css.getPropertyValue('--ease-spring').trim() || 'ease-out',
      });
    }
  }
  for (const key of stood.keys()) if (!buttons.has(key)) stood.delete(key);
  if (refocus && buttons.has(refocus)) { const b = buttons.get(refocus); queueMicrotask(() => b.focus()); }
  refocus = null;
}
// The lines drawn last, and when one came or went, so that only those move.
const lines = new Map(); // key -> { d, came, gone }
let linesIn = '';
/** Takes the lines to show now; returns those to draw, the ones just gone among them. */
export function lineMotion(now, scene, ms) {
  const t = performance.now();
  if (linesIn !== scene) lines.clear();
  const quiet = linesIn !== scene;
  linesIn = scene;
  for (const [key, d] of now) {
    const l = lines.get(key);
    if (l && !l.gone) l.d = d;
    else lines.set(key, { d, came: quiet ? -1e9 : t, gone: 0 });
  }
  const out = [];
  for (const [key, l] of lines) {
    if (!now.has(key) && !l.gone) l.gone = t;
    if (l.gone && t - l.gone > ms) { lines.delete(key); continue; }
    out.push({ key, d: l.d, state: l.gone ? 'gone' : t - l.came < ms ? 'came' : '', since: Math.round(t - (l.gone || l.came)) });
  }
  return out;
}
