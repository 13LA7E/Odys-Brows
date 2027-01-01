// Trail rail (collapsed and expanded, DESIGN.md §6).
// Handles the tab tree, active state, pinned apps, new-tab ring, spaces and settings.
import { NAME } from './brand.js';
import { interfaceScale } from './interface.js';
import { freeStars, layOut, lineMotion, linkPath, linksOf, movable, moveTo, settleIn } from './freestars.js';

const SVG = 'http://www.w3.org/2000/svg';

/** The icons of the shortcuts (N-04). `star` draws Odysseus's star instead of a path. */
const PIN_ICONS = {
  Mail: { d: 'M4 7l8 6 8-6', rect: { x: 3, y: 5, width: 18, height: 14, rx: 3 } },
  Calendar: { d: 'M4 10h16M8 3v4M16 3v4', rect: { x: 4, y: 5, width: 16, height: 15, rx: 3 } },
  Notes: { d: 'M6 4h9l3 3v13H6zM9 11h6M9 15h6' },
  Files: { d: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z' },
  Maps: { d: 'M9 4l-5 2v14l5-2 6 2 5-2V4l-5 2zM9 4v14M15 6v14' },
  AI: { d: 'M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8l-5 4v-4H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM12 8l1 2 2 1-2 1-1 2-1-2-2-1 2-1z' },
  Odysseus: { star: true },
};

/** The shortcuts to show, from the settings. Without settings (the design boards) it is the
 *  design's own set. `expanded` has room for Files and Maps too. */
export function railPins(settings, expanded, tabs = []) {
  if (!settings) {
    return (expanded ? ['Mail', 'Calendar', 'Notes', 'Files', 'Maps', 'Odysseus'] : ['Mail', 'Calendar', 'Notes'])
      .map((name) => ({ name, title: name }));
  }
  // The narrow trail shows these two only while they are open.
  const room = (name) => expanded || tabs.some((t) => t.app === name);
  const slot = (name, key, first) => {
    const service = settings[key] || first;
    return service === 'Off' ? null : { name, title: `${name} (${service})` };
  };
  return [
    slot('Mail', 'railMail', 'Gmail'),
    slot('Calendar', 'railCalendar', 'Google'),
    slot('Notes', 'railNotes', 'Built-in'),
    room('Files') ? { name: 'Files', title: 'Files' } : null,
    room('Maps') ? slot('Maps', 'railMaps', 'Google') : null,
    slot('AI', 'railAi', 'Claude'),
    settings.railOdysseus === false ? null : { name: 'Odysseus', title: 'Odysseus' },
  ].filter(Boolean);
}

/** A tab's site icon (N-05); `size` in pixels. The picture is a data URL from the engine. */
function siteIcon(tab, size) {
  const img = el('img', 'rail-site-icon');
  img.src = tab.icon;
  img.alt = '';
  img.style.cssText = `width:${size}px;height:${size}px;border-radius:4px;display:block;${tab.sleeping ? 'opacity:.4;' : ''}`;
  return img;
}

/** Right-click (or the menu key) on a tab: pin or close. */
function tabMenuOn(button, tab, onTabMenu) {
  button.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const r = button.getBoundingClientRect();
    if (typeof onTabMenu === 'function' && tab.id != null) onTabMenu(tab.id, r.right / interfaceScale(), r.top / interfaceScale());
  });
}

/** The small mark of a pinned tab. */
function pinnedDot(css) {
  const dot = el('span', 'rail-pinned-mark');
  dot.style.cssText = `position:absolute;width:5px;height:5px;border-radius:3px;background:var(--accent);${css}`;
  return dot;
}

/** The sign that a page gets your location: a map pin. */
export function placeSign(size, css) {
  const s = ico('M12 21c-4-4.5-6-8-6-11a6 6 0 0 1 12 0c0 3-2 6.5-6 11z', size, [svg('circle', { cx: 12, cy: 10, r: 2 })]);
  s.setAttribute('class', 'place-sign');
  s.style.cssText = `flex:none;color:var(--accent);${css}`;
  return s;
}

function pinButton(pin, css, onOpen) {
  const icon = PIN_ICONS[pin.name];
  const b = el('button', 'rail-pin');
  b.setAttribute('aria-label', pin.name);
  b.title = pin.title;
  b.style.cssText = `position:absolute;${css}width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--pin);background:transparent;cursor:pointer;`;
  if (icon.star) b.append(star(16, 'var(--accent)'));
  else b.append(ico(icon.d, 18, icon.rect ? [svg('rect', icon.rect)] : null));
  b.addEventListener('click', () => {
    if (typeof onOpen === 'function') onOpen(pin.name);
  });
  return b;
}

/** A pinned tab's own icon; a site without one gets its first letter. */
function appIcon(tab) {
  if (tab.icon) return siteIcon({ icon: tab.icon }, 18);
  const host = /^[a-z]+:\/\/(?:www\.)?([^/:]+)/.exec(tab.url || '')?.[1] || tab.title || '?';
  const letter = el('span', null, host[0].toUpperCase());
  letter.style.cssText = 'width:20px;height:20px;border-radius:10px;box-shadow:inset 0 0 0 1px var(--w-trail);font-size:11.5px;font-weight:600;line-height:20px;text-align:center;';
  return letter;
}

/** A free star: its icon, and whether it is open, asleep, playing or has news (G6). */
function freeStar(star, at, o) {
  const { tab, pin } = star;
  let b;
  if (pin) b = pinButton(pin, '', o.onOpenPinnedSite);
  else {
    b = el('button', o.wide ? 'rail-tab-row' : 'rail-tab-btn'); // found like every other tab
    b.append(appIcon(tab));
    b.addEventListener('click', () => o.onSelectTab?.(tab.id));
  }
  b.classList.add('free-star');
  const asleep = !!tab?.sleeping;
  const active = tab?.id != null && tab.id === o.activeTab;
  b.style.cssText = `left:${at.x}px;top:${at.y}px;width:${at.w}px;height:${at.h}px;`;
  const says = [pin ? pin.name : tab.title || 'Pinned tab'];
  if (!pin) says.push('pinned');
  if (active) says.push('open now');
  else if (asleep) says.push('asleep');
  else if (tab) says.push('open');
  if (tab?.playing && !tab.muted) says.push('playing');
  if (tab?.news) says.push('something new');
  if (o.places.includes(tab?.id)) says.push('gets your location');
  if (tab && tab.id === o.beside) says.push('beside this page');
  b.setAttribute('aria-label', says.join(', '));
  b.title = pin ? [pin.title, ...says.slice(1)].join(', ') : b.getAttribute('aria-label');
  if (active) b.dataset.now = '1';
  if (asleep) b.dataset.asleep = '1';
  if (tab && tab.id === o.beside) b.dataset.beside = '1';
  if (tab?.playing && !tab.muted) {
    const bars = svg('svg', { class: 'free-sound', width: 9, height: 7, viewBox: '0 0 9 7', 'aria-hidden': 'true' });
    bars.append(svg('path', { d: 'M1.2 6V3.5M4.5 6V1M7.8 6V2.5' }));
    b.append(bars);
  } else if (tab && !asleep) b.append(el('span', 'free-open'));
  if (tab?.news) b.append(el('span', 'free-news'));
  if (o.places.includes(tab?.id)) b.append(placeSign(12, 'position:absolute;right:-3px;bottom:-1px;background:var(--bg);border-radius:6px;'));
  if (tab) tabMenuOn(b, tab, o.onTabMenu);
  return b;
}

/**
 * The sky beside the trail with the free stars in it. Gives the tabs that stay in the trail, where the
 * sky ends, and `join`, which draws the lines once the trail knows where its tabs are.
 */
function starField(railEl, o, top, most) {
  const stars = freeStars(o.pins, o.tabs, o.pinPlaces);
  const trail = o.tabs.filter((t) => !stars.some((a) => a.tab === t));
  const field = layOut(stars, o.wide, most);
  const shown = Math.min(field.height, most);
  const scene = `${o.wide} ${o.activeSpace} ${o.isPrivate}`;
  const layer = svg('svg', { class: 'free-lines', width: '100%', height: '100%', 'aria-hidden': 'true' });
  const box = el('div', 'rail-stars');
  box.style.cssText = `top:${top}px;height:${shown}px;`;
  const inner = el('div');
  inner.style.cssText = `position:relative;height:${field.height}px;`;
  box.append(inner);
  const buttons = new Map();
  for (const a of field.stars) {
    const b = freeStar(a, field.at.get(a.key), o);
    movable(b, a, field, (key, place) => {
      const moved = moveTo(field, key, place);
      if (o.onPlaceStars) o.onPlaceStars(moved);
    });
    buttons.set(a.key, b);
  }
  // In the order of the tabs for the pinned ones, as everywhere; the shortcuts come first.
  for (const a of stars) inner.append(buttons.get(a.key));
  const more = () => { box.dataset.more = box.scrollTop + shown < field.height - 4 ? '1' : '0'; };
  if (field.height > shown) {
    box.dataset.scrolls = '1';
    queueMicrotask(() => {
      box.scrollTop = skyScroll;
      const front = field.at.get(field.stars.find((a) => a.tab && a.tab.id === o.activeTab)?.key);
      if (front && skyScrolledTo !== o.activeTab) {
        if (front.y < box.scrollTop) box.scrollTop = front.y - 4;
        else if (front.y + front.h > box.scrollTop + shown - 16) box.scrollTop = front.y + front.h - shown + 20;
      }
      skyScrolledTo = o.activeTab;
      more();
    });
  }

  let draw = () => {};
  box.addEventListener('scroll', () => { skyScroll = box.scrollTop; more(); draw(true); }, { passive: true });
  /** `nodeAt(id)`: the left edge of a tab's node, kept within what is seen of the trail. */
  const join = (nodeAt) => {
    const links = linksOf(field.stars, trail);
    const ms = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--dur-slow')) || 320;
    draw = (still) => {
      const middle = (key) => {
        const p = field.at.get(key);
        return { x: p.x + p.w / 2, y: top + Math.max(0, Math.min(shown, p.y + p.h / 2 - (field.height > shown ? box.scrollTop : 0))) };
      };
      const now = new Map();
      const names = [...new Set(links.map((l) => l.star))];
      names.forEach((key, i) => {
        const ends = links.filter((l) => l.star === key).map((l) => nodeAt(l.tab));
        now.set(key, linkPath(middle(key), (o.wide ? 13 : 8) - 3 * (i % 3), ends));
      });
      layer.replaceChildren();
      const drawn = lineMotion(now, scene, still ? 0 : ms);
      if (!drawn.length) return;
      // A line passes behind the other stars, and starts at the edge of its own.
      const mask = svg('mask', { id: 'free-gaps', maskUnits: 'userSpaceOnUse', x: 0, y: 0, width: 264, height: o.height });
      mask.append(svg('rect', { width: 264, height: o.height, fill: 'white' }));
      for (const a of field.stars) { const m = middle(a.key); mask.append(svg('circle', { cx: m.x, cy: m.y, r: 15, fill: 'black' })); }
      const g = svg('g', { mask: 'url(#free-gaps)' });
      for (const l of drawn) {
        g.append(svg('path', {
          d: l.d, fill: 'none', pathLength: l.state ? 1 : undefined,
          stroke: o.isPrivate ? 'var(--private-ink)' : 'var(--white)', 'stroke-opacity': o.isPrivate ? '.25' : '.16',
          class: l.state === 'came' ? 'branch-enter' : l.state === 'gone' ? 'line-gone' : '',
          style: l.state ? `animation-delay:-${l.since}ms` : '',
          ...(o.isPrivate && !l.state ? { 'stroke-dasharray': '3 4' } : {}),
        }));
      }
      layer.append(mask, g);
    };
    draw();
    return () => draw(true);
  };
  const place = () => { railEl.append(box); settleIn(buttons, field, scene); };
  return { trail, bottom: top + shown, layer, join, place };
}
let skyScroll = 0;
let skyScrolledTo = null;

// Which tabs are new since the last render and whether the active one changed, so only those
// animate (nothing animates at start-up while the saved tabs are being replayed).
// A node rebuilt while its enter animation is still running continues from where it was
// (negative animation-delay) instead of restarting, so a render mid-animation can't flicker it.
const seenTabs = new Map(); // id -> time the star first appeared (ms)
let lastActiveTab = null;
function railMotion(tabs, activeTab) {
  const now = performance.now();
  const booted = now > 2500;
  const window = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--dur-slow')) || 320;
  const fresh = new Map(); // id -> ms already elapsed
  for (const t of tabs) {
    if (t.id == null) continue;
    if (!seenTabs.has(t.id)) seenTabs.set(t.id, booted ? now : -1e9);
    const elapsed = now - seenTabs.get(t.id);
    if (elapsed < window + 40) fresh.set(t.id, Math.max(0, Math.round(elapsed)));
  }
  const activeChanged = booted && lastActiveTab !== null && lastActiveTab !== activeTab;
  lastActiveTab = activeTab;
  return { fresh, activeChanged };
}

export const STAR_PATH = 'M12 2C12.8 8.5 15.5 11.2 22 12C15.5 12.8 12.8 15.5 12 22C11.2 15.5 8.5 12.8 2 12C8.5 11.2 11.2 8.5 12 2Z';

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

function star(size = 20, fill = 'var(--text-strong)', isPrivate = false) {
  const s = svg('svg', {
    width: size, height: size, viewBox: '0 0 24 24', 'aria-hidden': 'true',
  });
  if (isPrivate) {
    s.append(svg('path', {
      d: STAR_PATH, fill: 'none', stroke: fill, 'stroke-width': '1.8', 'stroke-linejoin': 'round',
    }));
  } else {
    s.append(svg('path', { d: STAR_PATH, fill }));
  }
  return s;
}

/**
 * Fits `count` tabs plus the New tab ring between `y0` and `limit` (the lowest place for the ring).
 * As designed when there is room, then closer together, and at `tightest` the tabs scroll.
 */
function fitTrail(count, y0, limit, tightest) {
  const room = Math.max(tightest * 2, limit - y0);
  const step = Math.min(44, room / count);
  if (step >= tightest) return { step, scrolls: false, ring: y0 + count * step };
  return { step: tightest, scrolls: true, ring: y0 + room };
}

let trailScroll = 0; // where the scrolled trail stands, kept when it is drawn again
let trailScrolledTo = null; // the tab it was last moved to

/** The part of the trail that scrolls: from `top` to `bottom`, showing the active tab. */
function trailScroller(top, bottom, activeY, activeTab) {
  const box = el('div', 'rail-scroll');
  box.style.cssText = `position:absolute;left:0;top:${top}px;width:100%;height:${bottom - top}px;`;
  box.addEventListener('scroll', () => { trailScroll = box.scrollTop; }, { passive: true });
  // Once it is in the page (the same turn, so nothing is seen moving).
  const place = trailScroll;
  queueMicrotask(() => {
    box.scrollTop = place;
    if (activeY == null || trailScrolledTo === activeTab) return;
    trailScrolledTo = activeTab;
    const y = activeY - top;
    const h = bottom - top;
    if (y - 24 < box.scrollTop) box.scrollTop = y - 24;
    else if (y + 24 > box.scrollTop + h) box.scrollTop = y + 24 - h;
  });
  return box;
}

/** What a closed tab opened goes on from the tab before it in the trail (P2-04). A free star is joined
 *  only to what was really opened from it, or what it was opened from (G5); as `close_tab` in lib.rs. */
export function reattachChildrenOnClose(tabs, closingTabId) {
  const free = (t) => !!(t?.pinned || t?.app);
  const closing = tabs.find((t) => t.id === closingTabId);
  const before = tabs.find((t) => t.id === closing?.parent);
  const heir = free(closing) || free(before) ? null : before?.id ?? null;
  return tabs
    .filter((t) => t.id !== closingTabId)
    .map((t) => (t.parent === closingTabId ? { ...t, parent: free(t) ? null : heir } : t));
}

// Three spaces, each as tall as SPACE_STEP, ending 8 above Settings.
const SPACE_STEP = 30;
const SPACES_TOP = 60 + 3 * SPACE_STEP;

/** A space to switch to (Home, Work, Personal): a star for the one you are in, a dot for another. The
    whole box is the button (Q-55, owner request); the design has bare 5 px dots. */
function spaceButton(i, active, names, onSwitch, css) {
  const b = el('button', i === active ? 'space-btn space-star' : 'space-btn');
  b.setAttribute('aria-label', i === active ? `Space ${i + 1} (active)` : `Space ${i + 1}`);
  b.title = names[i];
  b.style.cssText = `display:flex;align-items:center;justify-content:center;border-radius:var(--r-row);cursor:pointer;${css}`;
  if (i === active) {
    const s = star(13, 'var(--text-strong)', false);
    s.style.flex = 'none';
    b.append(s);
  } else {
    const dot = el('span');
    dot.style.cssText = 'width:5px;height:5px;border-radius:3px;background:var(--space-dot);display:block;transition:transform var(--dur-fast) var(--ease-out),background var(--dur-fast) var(--ease-out);';
    b.append(dot);
  }
  b.addEventListener('click', () => { if (typeof onSwitch === 'function') onSwitch(i); });
  return b;
}

let lastSpace = null;
let spaceSwitch = { at: -1e9, steps: 0 };
/** For a moment after switching: how many places the new space is from the old one, and for how long. */
export function spaceSwitched(active) {
  if (lastSpace != null && lastSpace !== active) spaceSwitch = { at: performance.now(), steps: active - lastSpace };
  lastSpace = active;
  const since = performance.now() - spaceSwitch.at;
  return since < 400 ? { steps: spaceSwitch.steps, since: Math.round(since) } : null;
}
/** Marks something drawn just after a switch, so that it comes in from the new space's side. */
export function spaceMotion(node, active, starFrom = null) {
  const now = spaceSwitched(active);
  if (!now) return;
  node.classList.add('space-in');
  node.style.setProperty('--from', `${Math.sign(now.steps) * 18}px`);
  node.style.setProperty('--since', `-${now.since}ms`);
  if (starFrom) node.style.setProperty('--star-from', starFrom(-now.steps));
}

/** Draws the lines from the free stars to the trail, and again when it scrolls. */
function joinSky(sky, tabs, cys, list, [from, to], left) {
  if (!sky) return;
  const redraw = sky.join((id) => {
    const i = tabs.findIndex((t) => t.id === id);
    const y = cys[i] - (list ? list.scrollTop : 0);
    return { x: left(tabs[i]), y: list ? Math.max(from + 8, Math.min(to - 4, y)) : y };
  });
  if (!list) return;
  list.addEventListener('scroll', redraw, { passive: true });
  queueMicrotask(redraw); // it was just scrolled to where it stood
}

/** Render collapsed rail (56px wide). */
export function renderCollapsedRail(railEl, options = {}) {
  const {
    activeTab = 1,
    activeSpace = 0,
    spaceNames = ['Home', 'Work', 'Personal'],
    isPrivate = false,
    onSelectTab,
    onNewTab,
    onOpenSettings,
    onSwitchSpace,
    onOpenPinnedSite,
    onExpand,
    pins = railPins(null, false),
    siteIcons = false,
    beside = null, // the tab side by side with the active one
    places = [], // tabs that get your location now
    onTabMenu,
    height = 800,
    free = false, // in the real program the shortcuts and pinned tabs are free stars
  } = options;
  let { tabs = [] } = options;

  railEl.replaceChildren();
  const mo = railMotion(tabs, activeTab);
  const all = tabs; // a tab's number is its place among all tabs of the space

  // The trail starts below the shortcuts (the design has three: 214).
  let y0 = 214 + Math.max(0, pins.length - 3) * 36;
  let sky = null;
  if (free) {
    // A private window has the moon at the top of its sky.
    const top = isPrivate ? 104 : 66;
    sky = starField(railEl, { ...options, pins: isPrivate ? [] : pins, wide: false, isPrivate, places, beside, activeTab }, top, Math.max(108, (height - 300) * .5));
    tabs = sky.trail;
    y0 = Math.max(isPrivate ? 140 : 214, sky.bottom + 38);
  }
  const n = free ? tabs.length : tabs.length || 1;
  // Above the space dots (or, in a private window, above Settings).
  const { step, scrolls, ring: plusCy } = fitTrail(n, y0, height - (isPrivate ? 78 : SPACES_TOP + 24), 28);
  const cys = [];
  for (let i = 0; i < n; i++) cys.push(y0 + i * step);
  const isActiveTab = (tab, i) => (tab.id != null ? tab.id === activeTab : i + 1 === activeTab);
  // The tabs go in a scrolling part when even the tightest trail is too long; `off` is its top.
  const off = scrolls ? y0 - 18 : 0;
  const activeAt = tabs.findIndex(isActiveTab);
  const list = scrolls ? trailScroller(off, plusCy - 13, cys[activeAt], activeTab) : railEl;

  // Background SVG with trunk, new-tab ring and plus
  const bgSvg = svg('svg', {
    width: 56, height, viewBox: `0 0 56 ${height}`,
    class: 'rail-bg-svg', 'aria-hidden': 'true',
  });
  const end = (cys[cys.length - 1] ?? y0) + 18;
  const listSvg = scrolls ? svg('svg', {
    width: 56, height: end - off, viewBox: `0 ${off} 56 ${end - off}`, 'aria-hidden': 'true',
    style: 'position:absolute;left:0;top:0;pointer-events:none;',
  }) : bgSvg;

  // Trunk
  if (isPrivate) {
    if (cys.length > 0) listSvg.append(svg('line', {
      x1: 28, y1: cys[0], x2: 28, y2: scrolls ? end : plusCy,
      stroke: 'var(--private-ink)', 'stroke-opacity': '.25', 'stroke-dasharray': '3 4',
    }));
    // New tab ring (dashed)
    bgSvg.append(svg('circle', {
      cx: 28, cy: plusCy, r: 10, fill: 'var(--bg)',
      stroke: 'var(--private-ink)', 'stroke-opacity': '.3', 'stroke-dasharray': '2.5 3',
    }));
    // Centered plus (DESIGN.md §6)
    bgSvg.append(svg('path', {
      d: `M24.5 ${plusCy} h7 M28 ${plusCy - 3.5} v7`,
      stroke: 'var(--text-soft)', 'stroke-width': '1.4', 'stroke-linecap': 'round',
    }));

    // Private tab nodes in SVG
    tabs.forEach((tab, i) => {
      const cy = cys[i];
      if (isActiveTab(tab, i)) {
        listSvg.append(svg('circle', {
          cx: 28, cy, r: 13, fill: 'var(--bg)', stroke: 'var(--accent)', 'stroke-opacity': '.45',
        }));
        const innerStar = svg('svg', { x: 19, y: cy - 9, width: 18, height: 18, viewBox: '0 0 24 24' });
        innerStar.append(svg('path', {
          d: STAR_PATH, fill: 'none', stroke: 'var(--accent)', 'stroke-width': '1.8', 'stroke-linejoin': 'round',
        }));
        listSvg.append(innerStar);
      } else {
        listSvg.append(svg('circle', {
          cx: 28, cy, r: 4, fill: 'none', stroke: 'var(--private-node)', 'stroke-width': '1.4',
        }));
      }
    });
  } else {
    if (cys.length > 0) {
      listSvg.append(svg('line', {
        x1: 28, y1: cys[0], x2: 28, y2: scrolls ? end : plusCy,
        stroke: 'var(--w-trail)', 'stroke-width': 1,
      }));
    }
    bgSvg.append(svg('circle', {
      cx: 28, cy: plusCy, r: 10, fill: 'var(--bg)',
      stroke: 'var(--w-newtab-ring)', 'stroke-dasharray': '2.5 3',
    }));
    bgSvg.append(svg('path', {
      d: `M24.5 ${plusCy} h7 M28 ${plusCy - 3.5} v7`,
      stroke: 'var(--text-soft)', 'stroke-width': '1.4', 'stroke-linecap': 'round',
    }));
  }

  if (sky) railEl.append(sky.layer); // behind everything
  railEl.append(bgSvg);
  if (scrolls) {
    list.append(listSvg);
    railEl.append(list);
  }
  joinSky(sky, tabs, cys, scrolls ? list : null, [off, plusCy - 13], (t) => 28 - (t.id === activeTab ? 13 : 4));

  // Logo button at (12, 14)
  const logo = el('button', 'rail-logo');
  logo.setAttribute('aria-label', NAME);
  logo.style.cssText = 'position:absolute;left:12px;top:14px;width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
  if (isPrivate) {
    const logoSvg = svg('svg', { width: 20, height: 20, viewBox: '0 0 24 24', 'aria-hidden': 'true' });
    logoSvg.append(svg('path', {
      d: STAR_PATH, fill: 'none', stroke: 'var(--private-ink)', 'stroke-width': '1.6', 'stroke-linejoin': 'round',
    }));
    logo.append(logoSvg);
  } else {
    logo.append(star(20, 'var(--text-strong)', false));
  }
  logo.addEventListener('click', () => {
    if (onExpand) onExpand();
  });
  railEl.append(logo);

  if (isPrivate) {
    // Moon icon at left 18, top 70 replaces pinned apps
    const moon = svg('svg', {
      width: 20, height: 20, viewBox: '0 0 24 24',
      style: 'position:absolute;left:18px;top:70px;',
      fill: 'none', stroke: 'var(--accent)', 'stroke-width': '1.7',
      'stroke-linejoin': 'round', 'aria-hidden': 'true',
    });
    moon.append(svg('path', { d: 'M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z' }));
    railEl.append(moon);
  }
  if (sky) sky.place();
  else if (!isPrivate) {
    // Shortcuts from top 68, 36 apart (the design's Mail, Calendar, Notes)
    pins.forEach((pin, i) => railEl.append(pinButton(pin, `left:12px;top:${68 + 36 * i}px;`, onOpenPinnedSite)));
  }

  // Tab buttons
  const tall = Math.min(32, step);
  tabs.forEach((tab, i) => {
    const cy = cys[i];
    const b = el('button', 'rail-tab-btn');
    if (mo.fresh.has(tab.id)) {
      b.classList.add('star-enter');
      b.style.animationDelay = `-${mo.fresh.get(tab.id)}ms`;
    }
    const tabNum = all.indexOf(tab) + 1;
    b.setAttribute('aria-label', `Tab ${tabNum}`);
    b.style.cssText = `position:absolute;left:12px;top:${cy - tall / 2 - off}px;width:32px;height:${tall}px;border-radius:16px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;`;

    if (!isPrivate) {
      const isActive = isActiveTab(tab, i);
      if (siteIcons && tab.icon) {
        if (isActive) b.style.boxShadow = 'inset 0 0 0 1px var(--accent-ring)';
        b.append(siteIcon(tab, 16));
      } else if (isActive) {
        const activeSvg = svg('svg', { width: 32, height: 32, viewBox: '0 0 32 32', style: 'flex:none', 'aria-hidden': 'true' });
        if (mo.activeChanged) activeSvg.setAttribute('class', 'ring-in');
        activeSvg.append(svg('circle', {
          cx: 16, cy: 16, r: 13, fill: 'var(--bg)', stroke: 'var(--accent)', 'stroke-opacity': '.4',
        }));
        const innerStar = svg('svg', { x: 7, y: 7, width: 18, height: 18, viewBox: '0 0 24 24' });
        innerStar.append(svg('path', { d: STAR_PATH, fill: 'var(--accent)' }));
        activeSvg.append(innerStar);
        b.append(activeSvg);
      } else {
        const dot = el('span');
        if (tab.sleeping) {
          dot.style.cssText = 'width:7px;height:7px;border-radius:4px;border:1px solid var(--node);background:transparent;opacity:0.4;display:block;';
          b.setAttribute('title', 'Sleeping tab (click to wake)');
        } else {
          dot.style.cssText = 'width:7px;height:7px;border-radius:4px;background:var(--node);display:block;';
        }
        b.append(dot);
      }
    }

    if (tab.pinned) b.append(pinnedDot('right:3px;top:3px;'));
    if (places.includes(tab.id)) {
      b.append(placeSign(12, 'position:absolute;right:-4px;bottom:0;background:var(--bg);border-radius:6px;'));
      b.title = `${tab.title || `Tab ${tabNum}`} (gets your location)`;
    }
    if (tab.id === beside) {
      b.style.boxShadow = 'inset 0 0 0 1px var(--w-trail)';
      b.setAttribute('aria-label', `Tab ${tabNum}, beside this page`);
    }
    if (tab.title && !b.title) b.title = tab.title;
    b.addEventListener('click', () => {
      if (onSelectTab) onSelectTab(tab.id ?? tabNum);
    });
    tabMenuOn(b, tab, onTabMenu);

    list.append(b);
  });

  // New tab ring button
  const newTabBtn = el('button', 'rail-newtab-btn');
  newTabBtn.setAttribute('aria-label', 'New tab');
  newTabBtn.style.cssText = `position:absolute;left:12px;top:${plusCy - 16}px;width:32px;height:32px;border-radius:16px;display:flex;align-items:center;justify-content:center;background:transparent;`;
  newTabBtn.addEventListener('click', () => {
    if (onNewTab) onNewTab();
  });
  railEl.append(newTabBtn);

  // Spaces column above Settings (not shown in private mode)
  if (!isPrivate) {
    const spaces = el('div', 'rail-spaces');
    spaces.style.cssText = `position:absolute;left:8px;top:calc(100% - ${SPACES_TOP}px);display:flex;flex-direction:column;`;
    for (let i = 0; i < 3; i++) spaces.append(spaceButton(i, activeSpace, spaceNames, onSwitchSpace, `width:40px;height:${SPACE_STEP}px;`));
    railEl.append(spaces);
    spaceMotion(railEl, activeSpace, (steps) => `translateY(${steps * SPACE_STEP}px)`);
  }

  // Settings button at left 12, top height - 52
  const settingsBtn = el('button', 'rail-settings-btn');
  settingsBtn.setAttribute('aria-label', 'Settings');
  settingsBtn.style.cssText = 'position:absolute;left:12px;top:calc(100% - 52px);width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
  const settingsIcon = ico('M4 7h9M17 7h3M4 17h3M11 17h9', 18, [
    svg('circle', { cx: 15, cy: 7, r: 2 }),
    svg('circle', { cx: 9, cy: 17, r: 2 }),
  ]);
  settingsBtn.append(settingsIcon);
  settingsBtn.addEventListener('click', () => {
    if (onOpenSettings) onOpenSettings();
  });
  railEl.append(settingsBtn);
}

/** Render expanded rail (264px wide) with branches, wordmark, collapse button and pinned apps. */
export function renderExpandedRail(railEl, options = {}) {
  const {
    activeTab = 1,
    activeSpace = 0,
    spaceNames = ['Home', 'Work', 'Personal'],
    closed: allClosed = [],
    isPrivate = false,
    onSelectTab,
    onNewTab,
    onCollapse,
    onOpenSettings,
    onRelightClosedTab,
    onForgetClosedTab,
    height = 800,
    onSwitchSpace,
    onOpenPinnedSite,
    pins = railPins(null, true),
    siteIcons = false,
    beside = null, // the tab side by side with the active one
    places = [], // tabs that get your location now
    onTabMenu,
    free = false,
  } = options;
  let { tabs = [] } = options;

  railEl.replaceChildren();

  const mo = railMotion(tabs, activeTab);
  const W = 264;
  let y0 = 150;
  let sky = null;
  if (free) {
    sky = starField(railEl, { ...options, pins: isPrivate ? [] : pins, wide: true, isPrivate, places, beside, activeTab }, 62, Math.max(84, (height - 300) * .5));
    tabs = sky.trail;
    y0 = Math.max(150, sky.bottom + 42);
  }
  const lowest = height - 76; // above the spaces and Settings
  const { step, scrolls, ring: pcy } = fitTrail(tabs.length, y0, lowest, 36);
  // Tabs closed earlier only get the room that is left.
  const closed = (allClosed || []).slice(0, Math.max(0, Math.floor((lowest - pcy) / 44)));
  const cys = tabs.map((_, i) => y0 + i * step);

  // Determine tree levels and parent indices
  const rows = tabs.map((t) => ({
    tab: t,
    lvl: (sky ? tabs.some((p) => p.id === t.parent) : t.parent) ? 1 : 0,
    active: t.id === activeTab,
  }));

  const roots = [];
  rows.forEach((r, i) => {
    if (r.lvl === 0) roots.push(i);
  });
  const lastRootIdx = roots.length > 0 ? roots[roots.length - 1] : 0;
  const lastRootCy = cys[lastRootIdx] ?? cys[0];

  const off = scrolls ? y0 - 18 : 0;
  const list = scrolls ? trailScroller(off, pcy - 19, cys[rows.findIndex((x) => x.active)], activeTab) : railEl;

  // Background SVG with trunk, branches, new-tab ring and nodes
  const bgSvg = svg('svg', {
    width: W, height, viewBox: `0 0 ${W} ${height}`, class: 'rail-bg-svg',
    style: 'position:absolute;left:0;top:0;pointer-events:none;',
    'aria-hidden': 'true',
  });
  const end = (cys[cys.length - 1] ?? y0) + 18;
  const listSvg = scrolls ? svg('svg', {
    width: W, height: end - off, viewBox: `0 ${off} ${W} ${end - off}`,
    style: 'position:absolute;left:0;top:0;pointer-events:none;',
    'aria-hidden': 'true',
  }) : bgSvg;

  // Main trunk line from first row to last top-level row
  if (closed && closed.length > 0) {
    // When closed tabs follow (ClosedTabs board), trunk continues to new tab row
    bgSvg.append(svg('line', {
      x1: 28, y1: cys[0] ?? y0, x2: 28, y2: pcy,
      stroke: 'var(--white)', 'stroke-opacity': '.16',
    }));
  } else if (cys.length > 0) {
    listSvg.append(svg('line', {
      x1: 28, y1: cys[0] ?? y0, x2: 28, y2: lastRootCy ?? y0,
      stroke: 'var(--white)', 'stroke-opacity': '.16',
    }));
  }

  // Branch lines: for each child, branch down from parent's y to child's y
  let currentParentIdx = null;
  rows.forEach((r, i) => {
    if (r.lvl === 0) {
      currentParentIdx = i;
    } else {
      const parentIdx = r.tab.parent ? rows.findIndex((row) => row.tab.id === r.tab.parent) : currentParentIdx;
      const pIdx = parentIdx >= 0 ? parentIdx : currentParentIdx;
      const py = cys[pIdx] ?? cys[0];
      const cy = cys[i];
      listSvg.append(svg('path', {
        d: `M28 ${py} V${cy - 8} Q28 ${cy} 36 ${cy} H46`,
        fill: 'none', stroke: 'var(--white)', 'stroke-opacity': '.16',
        ...(mo.fresh.has(r.tab.id)
          ? { class: 'branch-enter', pathLength: 1, style: `animation-delay:-${mo.fresh.get(r.tab.id)}ms` }
          : {}),
      }));
    }
  });

  // New tab ring (dashed)
  bgSvg.append(svg('circle', {
    cx: 28, cy: pcy, r: 10, fill: 'var(--bg)',
    stroke: 'var(--w-newtab-ring)', 'stroke-dasharray': '2.5 3',
  }));

  // Centered plus (DESIGN.md §6)
  bgSvg.append(svg('path', {
    d: `M24.5 ${pcy} h7 M28 ${pcy - 3.5} v7`,
    stroke: 'var(--text-soft)', 'stroke-width': '1.4', 'stroke-linecap': 'round',
  }));

  // Closed tabs trunk line (dotted) if closed tabs exist
  let fcys = [];
  if (closed && closed.length > 0) {
    fcys = closed.map((_, j) => pcy + 44 * (j + 1));
    bgSvg.append(svg('line', {
      x1: 28, y1: fcys[0], x2: 28, y2: fcys[fcys.length - 1],
      stroke: 'var(--white)', 'stroke-opacity': '.12', 'stroke-dasharray': '2 5',
    }));
  }

  // Nodes for open tabs
  rows.forEach((r, i) => {
    const cx = r.lvl === 0 ? 28 : 46;
    const cy = cys[i];
    if (r.active) {
      listSvg.append(svg('circle', {
        cx, cy, r: 12, fill: 'var(--bg)', stroke: 'var(--accent)', 'stroke-opacity': '.4',
        ...(mo.fresh.has(r.tab.id)
          ? { class: 'star-enter', style: `animation-delay:-${mo.fresh.get(r.tab.id)}ms` }
          : mo.activeChanged ? { class: 'ring-in' } : {}),
      }));
      const innerStar = svg('svg', {
        x: cx - 8, y: cy - 8, width: 16, height: 16, viewBox: '0 0 24 24',
      });
      innerStar.append(svg('path', { d: STAR_PATH, fill: 'var(--accent)' }));
      listSvg.append(innerStar);
    } else {
      if (r.tab.id === beside) listSvg.append(svg('circle', { cx, cy, r: 12, fill: 'var(--bg)', stroke: 'var(--w-trail)' }));
      listSvg.append(svg('circle', {
        cx, cy, r: 3.5, fill: 'var(--node)',
        ...(mo.fresh.has(r.tab.id)
          ? { class: 'star-enter', style: `animation-delay:-${mo.fresh.get(r.tab.id)}ms` }
          : {}),
      }));
    }
  });

  // Nodes for closed tabs
  if (closed && closed.length > 0) {
    const ops = [0.4, 0.27, 0.16];
    closed.forEach((c, j) => {
      const cy = fcys[j];
      if (c.hovered) {
        bgSvg.append(svg('circle', {
          cx: 28, cy, r: 11, fill: 'var(--bg)', stroke: 'var(--accent)', 'stroke-opacity': '.5',
        }));
        bgSvg.append(svg('circle', {
          cx: 28, cy, r: 4, fill: 'var(--accent)',
        }));
      } else {
        bgSvg.append(svg('circle', {
          cx: 28, cy, r: 3.5, fill: 'var(--white)', opacity: String(ops[j] ?? 0.2),
        }));
      }
    });
  }

  if (sky) railEl.append(sky.layer); // behind everything
  railEl.append(bgSvg);
  if (scrolls) {
    list.append(listSvg);
    railEl.append(list);
  }
  joinSky(sky, tabs, cys, scrolls ? list : null, [off, pcy - 19], (t) => {
    const r = rows.find((x) => x.tab === t);
    return (r.lvl === 0 ? 28 : 46) - (r.active ? 12 : 4);
  });

  // Header: Star logo at (12, 18), wordmark at (44, 17), collapse button at (220, 12)
  const logoStar = star(20, 'var(--text-strong)', isPrivate);
  logoStar.style.cssText = 'position:absolute;left:12.0px;top:18.0px;';
  railEl.append(logoStar);

  const wordmark = el('span', null, NAME);
  wordmark.style.cssText = 'position:absolute;left:44px;top:17px;font-size:17px;font-weight:600;letter-spacing:-.2px;color:var(--text-strong);';
  railEl.append(wordmark);

  const collapseBtn = el('button', 'rail-collapse-btn');
  collapseBtn.setAttribute('aria-label', 'Collapse trail');
  collapseBtn.style.cssText = 'position:absolute;left:220px;top:12px;width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);background:transparent;';
  collapseBtn.append(ico('M9 4v16', 18, [svg('rect', { x: 3, y: 4, width: 18, height: 16, rx: 3.5 })]));
  collapseBtn.addEventListener('click', () => {
    if (onCollapse) onCollapse();
  });
  railEl.append(collapseBtn);

  // Shortcuts in one row at top 68px: 38 apart as designed, closer when there are seven
  const gap = pins.length > 6 ? 34 : 38;
  if (sky) sky.place();
  else pins.forEach((pin, i) => railEl.append(pinButton(pin, `left:${12 + gap * i}px;top:68px;`, onOpenPinnedSite)));

  // Tab rows
  rows.forEach((r, i) => {
    const cx = r.lvl === 0 ? 28 : 46;
    const cy = cys[i];
    const b = el('button', 'rail-tab-row');
    const isSleeping = Boolean(r.tab.sleeping && !r.active);
    const bg = r.active
      ? 'background:var(--w-active-row);color:var(--text);'
      : isSleeping
        ? 'color:var(--text-muted);opacity:0.6;'
        : 'color:var(--text-soft);';
    b.style.cssText = `position:absolute;left:8px;top:${cy - 18 - off}px;width:248px;height:36px;border-radius:8px;text-align:left;padding-left:${cx + 10}px;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;box-sizing:border-box;${bg}`;
    b.textContent = r.tab.title || `Tab ${r.tab.id}`;
    if (isSleeping) {
      b.setAttribute('title', 'Sleeping tab (click to wake)');
    }
    b.addEventListener('click', () => {
      if (onSelectTab) onSelectTab(r.tab.id);
    });
    tabMenuOn(b, r.tab, onTabMenu);
    if (siteIcons && r.tab.icon) {
      // Over the node the background draws.
      const icon = siteIcon(r.tab, 16);
      icon.style.cssText += `position:absolute;left:${cx - 16}px;top:10px;background:var(--bg);`;
      b.append(icon);
    }
    if (r.tab.pinned) b.append(pinnedDot('right:10px;top:16px;'));
    if (places.includes(r.tab.id)) {
      b.title = `${b.textContent} (gets your location)`;
      b.style.paddingRight = '40px';
      b.append(placeSign(14, 'position:absolute;right:20px;top:11px;'));
    }
    if (!b.title) b.title = b.textContent; // long names are cut off
    list.append(b);
  });

  // New tab row
  const newTabRow = el('button', 'rail-newtab-row');
  newTabRow.style.cssText = `position:absolute;left:8px;top:${pcy - 18}px;width:248px;height:36px;border-radius:8px;text-align:left;padding-left:40px;font-size:14px;color:var(--text-muted);box-sizing:border-box;`;
  newTabRow.textContent = 'New tab';
  newTabRow.addEventListener('click', () => {
    if (onNewTab) onNewTab();
  });
  railEl.append(newTabRow);

  // Closed tabs if present
  if (closed && closed.length > 0) {
    const closedLabel = el('span', 'rail-closed-label', 'Closed earlier');
    closedLabel.style.cssText = `position:absolute;left:48px;top:${pcy + 6}px;font-size:12.5px;color:var(--text-muted);`;
    railEl.append(closedLabel);

    closed.forEach((c, j) => {
      const cy = fcys[j];
      const b = el('button', 'rail-closed-row');
      const bg = c.hovered ? 'background:var(--w-hover-row);color:var(--text);' : 'color:var(--node-faded-text);';
      b.style.cssText = `position:absolute;left:8px;top:${cy - 18}px;width:248px;height:36px;border-radius:8px;text-align:left;padding-left:38px;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;box-sizing:border-box;${bg}`;
      b.textContent = c.title;
      railEl.append(b);

      // Hovered preview card beside rail
      if (c.hovered) {
        const card = el('div', 'closed-preview-card');
        card.style.cssText = `position:absolute;left:276px;top:${cy - 76}px;width:296px;border-radius:var(--r-popover);background:var(--surface);box-shadow:var(--shadow-popover);overflow:hidden;z-index:10;`;

        // Thumbnail
        const thumb = el('div', 'closed-thumb');
        thumb.style.cssText = 'height:112px;border-radius:14px 14px 0 0;background:#dfe3e6;position:relative;overflow:hidden;';
        const b1 = el('div');
        b1.style.cssText = 'position:absolute;left:18px;top:18px;width:96px;height:10px;border-radius:5px;background:#b9c0c6;';
        const b2 = el('div');
        b2.style.cssText = 'position:absolute;left:18px;top:42px;width:240px;height:8px;border-radius:4px;background:#cbd1d6;';
        const b3 = el('div');
        b3.style.cssText = 'position:absolute;left:18px;top:58px;width:210px;height:8px;border-radius:4px;background:#cbd1d6;';
        const b4 = el('div');
        b4.style.cssText = 'position:absolute;left:18px;top:74px;width:150px;height:8px;border-radius:4px;background:#cbd1d6;';
        thumb.append(b1, b2, b3, b4);
        card.append(thumb);

        // Body
        const body = el('div', 'closed-body');
        body.style.cssText = 'padding:14px 16px 12px;';
        const titleEl = el('div', null, c.title);
        titleEl.style.cssText = 'font-size:15px;font-weight:500;color:var(--text);';
        const hostEl = el('div', null, c.host || 'tides.example');
        hostEl.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:3px;';
        const timeEl = el('div', null, c.closed || 'Closed 12 minutes ago');
        timeEl.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:10px;';

        const btns = el('div');
        btns.style.cssText = 'display:flex;gap:18px;margin-top:12px;';
        const relightBtn = el('button', null, 'Relight');
        relightBtn.style.cssText = 'color:var(--accent);font-size:13.5px;font-weight:500;cursor:pointer;';
        relightBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          if (typeof onRelightClosedTab === 'function') {
            onRelightClosedTab(c.id);
          } else if (typeof window.odysseyBridge === 'function') {
            window.odysseyBridge(JSON.stringify({ type: 'relight-closed-tab', id: c.id }));
          }
        });

        const forgetBtn = el('button', null, 'Forget');
        forgetBtn.style.cssText = 'color:var(--text-soft);font-size:13.5px;cursor:pointer;';
        forgetBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          if (typeof onForgetClosedTab === 'function') {
            onForgetClosedTab(c.id);
          } else if (typeof window.odysseyBridge === 'function') {
            window.odysseyBridge(JSON.stringify({ type: 'forget-closed-tab', id: c.id }));
          }
        });
        btns.append(relightBtn, forgetBtn);

        body.append(titleEl, hostEl, timeEl, btns);
        card.append(body);
        railEl.append(card);
      }
    });
  }

  // Bottom: the space you are in with its name, and the others
  const bottom = el('div', 'rail-bottom');
  bottom.style.cssText = 'position:absolute;left:8px;top:calc(100% - 52px);height:32px;max-width:208px;display:flex;align-items:center;font-size:14px;color:var(--text-soft);';
  for (let i = 0; i < 3; i++) {
    const b = spaceButton(i, activeSpace, spaceNames, onSwitchSpace, i === activeSpace ? 'height:32px;padding:0 10px 0 12px;gap:10px;min-width:0;' : 'width:32px;height:32px;flex:none;');
    if (i === activeSpace) {
      const name = el('span', 'space-name', spaceNames[i]);
      name.style.cssText = 'overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
      b.append(name);
    }
    bottom.append(b);
  }
  railEl.append(bottom);
  spaceMotion(railEl, activeSpace, (steps) => `translateX(${steps * 32}px)`);

  // Settings button at left 220, top calc(100% - 52px)
  const settingsBtn = el('button', 'rail-settings-btn');
  settingsBtn.setAttribute('aria-label', 'Settings');
  settingsBtn.style.cssText = 'position:absolute;left:220px;top:calc(100% - 52px);width:32px;height:32px;border-radius:8px;display:flex;align-items:center;justify-content:center;color:var(--text-soft);';
  const settingsIcon = ico('M4 7h9M17 7h3M4 17h3M11 17h9', 18, [
    svg('circle', { cx: 15, cy: 7, r: 2 }),
    svg('circle', { cx: 9, cy: 17, r: 2 }),
  ]);
  settingsBtn.append(settingsIcon);
  settingsBtn.addEventListener('click', () => {
    if (onOpenSettings) onOpenSettings();
  });
  railEl.append(settingsBtn);
}
