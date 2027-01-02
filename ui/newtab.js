// New tab: clock, date, greeting, and constellation (DESIGN.md §9, PHASES.md P3-01).

import { interfaceScale } from './interface.js';
import { STAR_PATH } from './rail.js';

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

/** Deterministic hash for layout consistency (never jumps between visits). */
export function hash(val) {
  const s = String(val);
  let h = 0;
  for (let i = 0; i < s.length; i++) {
    h = (Math.imul(31, h) + s.charCodeAt(i)) | 0;
  }
  return Math.abs(h);
}

/** Get time-of-day greeting. */
export function getGreeting(date = new Date()) {
  const h = date.getHours();
  if (h < 12) return 'Good morning';
  if (h < 18) return 'Good afternoon';
  if (h < 22) return 'Good evening';
  return 'Good night';
}

/** Format clock time: "15:30", or "3:30 PM" with the 12-hour option. */
export function formatClock(date = new Date(), twelveHour = false) {
  if (twelveHour) {
    const h = date.getHours() % 12 || 12;
    return `${h}:${String(date.getMinutes()).padStart(2, '0')} ${date.getHours() < 12 ? 'AM' : 'PM'}`;
  }
  const h = String(date.getHours()).padStart(2, '0');
  const m = String(date.getMinutes()).padStart(2, '0');
  return `${h}:${m}`;
}

/** Format date ("Wednesday, 18 November"). */
export function formatDate(date = new Date()) {
  const weekday = date.toLocaleDateString('en-US', { weekday: 'long' });
  const day = date.getDate();
  const month = date.toLocaleDateString('en-US', { month: 'long' });
  return `${weekday}, ${day} ${month}`;
}

/** The same numbers every time for the same seed. */
function numbers(seed) {
  let a = (seed * 0x9E3779B1) >>> 0;
  return () => {
    a = (a + 0x6D2B79F5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const side = (a, b, p) => Math.sign((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x));
const crosses = (a, b, c, d) => side(a, b, c) !== side(a, b, d) && side(c, d, a) !== side(c, d, b);

/** How far `p` is from the line between `a` and `b`. */
function gap(p, a, b) {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}

// Room is planned for this many stars, so opening one more tab moves the others only now and then.
const PLANS = [6, 10, 16, 26, 40, 64, 100, 160, 260, 420];

/**
 * The open tabs as a constellation. Every star is joined to the tab it was opened from, or else to
 * the one before it. No line crosses another, no name covers a star or another name. The same tabs
 * always give the same picture. Clear of the clock (top left) and the address bar (bottom).
 */
export function layoutConstellation(tabs = [], activeTabId = null, bounds = {}) {
  if (!tabs || tabs.length === 0) return { points: [], edges: [] };
  const total = tabs.length;
  const isFixture = document.body.classList.contains('fixture');
  const winW = bounds.width || (isFixture ? 1280 : (window.innerWidth / interfaceScale() || 1280));
  const winH = bounds.height || (isFixture ? 800 : (window.innerHeight / interfaceScale() || 800));

  const area = { left: Math.min(500, winW * 0.45), right: winW - 150, top: 110, bottom: Math.max(260, winH - 170) };
  // With many tabs also under the clock and the hint.
  const under = total > 10 && area.bottom > 460 ? { left: 130, top: 380 } : null;
  const inside = (p) => p.x <= area.right && p.y <= area.bottom
    && ((p.x >= area.left && p.y >= area.top) || (under && p.x >= under.left && p.y >= under.top));
  const room = (area.right - area.left) * (area.bottom - area.top)
    + (under ? (area.left - under.left) * (area.bottom - under.top) : 0);
  const plan = PLANS.find((n) => n >= total) || total;
  const step = Math.max(24, Math.min(170, Math.sqrt(room / plan) * 0.92));

  const points = [];
  const edges = [];
  const at = new Map(); // tab id -> index
  const heading = []; // the way the line came in, per star

  // The best free place for a star joined to star `from`, or null.
  const near = (from, random, reach) => {
    const a = points[from];
    let best = null;
    for (let k = 0; k < 56; k++) {
      const angle = random() * Math.PI * 2;
      const far = step * (0.72 + random() * reach);
      const p = { x: a.x + Math.cos(angle) * far, y: a.y + Math.sin(angle) * far * 0.85 };
      if (!inside(p)) continue;
      let clear = Infinity;
      for (const q of points) clear = Math.min(clear, Math.hypot(p.x - q.x, p.y - q.y));
      if (clear < step * 0.62) continue;
      if (points.some((q, i) => i !== from && gap(q, a, p) < step * 0.22)) continue;
      if (edges.some(([m, n]) => gap(p, points[m], points[n]) < step * 0.25
        || (m !== from && n !== from && crosses(a, p, points[m], points[n])))) continue;
      const turn = Math.abs(Math.atan2(Math.sin(angle - heading[from]), Math.cos(angle - heading[from])));
      // A bend like in a real constellation: neither straight on nor sharply back.
      const score = Math.min(clear / step, 1.3) - Math.abs(turn - 0.7) * 0.55;
      if (!best || score > best.score) best = { ...p, angle, score };
    }
    return best;
  };

  // Pinned tabs and those of the shortcuts are free stars, as in the rail: no line but to a tab they opened or came from.
  const free = (t) => !!(t.pinned || t.app);
  let last = null; // the star the next one follows
  tabs.forEach((tab, i) => {
    const random = numbers(i + 11);
    let parent = tab.parent != null && tab.parent !== tab.id ? at.get(tab.parent) : undefined;
    if (parent !== undefined && free(tab) && free(tabs[parent])) parent = undefined;
    const alone = parent === undefined && (free(tab) || last == null);
    let from = parent ?? last ?? (i ? i - 1 : null);
    let p = null;
    if (from == null) {
      p = total === 1
        ? { x: winW * (720 / 1280), y: winH * (350 / 800), angle: 0 }
        : { x: area.left + (area.right - area.left) * 0.08, y: area.top + (area.bottom - area.top) * 0.42, angle: -0.5 };
    } else {
      p = near(from, random, 0.6) || near(from, random, 1.5);
      if (!p) {
        // No room there: go on from the closest star that has some.
        const others = points.map((q, k) => [Math.hypot(q.x - points[from].x, q.y - points[from].y), k])
          .sort((a, b) => a[0] - b[0]).slice(1).filter(([, k]) => alone || !free(tabs[k])).slice(0, 13);
        for (const [, k] of others) {
          p = near(k, random, 0.8);
          if (p) { from = k; break; }
        }
      }
      if (!p) {
        // Nor anywhere near: a star on its own, where it is emptiest.
        from = null;
        let most = -1;
        for (let k = 0; k < 160; k++) {
          const q = { x: 130 + random() * (area.right - 130), y: area.top + random() * (area.bottom - area.top), angle: random() * 6 };
          if (!inside(q)) continue;
          let clear = Infinity;
          for (const o of points) clear = Math.min(clear, Math.hypot(q.x - o.x, q.y - o.y));
          for (const [m, n] of edges) clear = Math.min(clear, gap(q, points[m], points[n]) * 1.5);
          if (clear > most) { most = clear; p = q; }
        }
        p = p || { x: area.left, y: area.top, angle: 0 };
      }
    }
    at.set(tab.id, i);
    heading.push(p.angle);
    points.push({
      id: tab.id,
      title: tab.title || `Tab ${tab.id}`,
      x: Math.round(p.x),
      y: Math.round(p.y),
      radius: 2.8 + (hash(tab.id) % 9) * 0.1,
      isCurrent: tab.id === activeTabId || total === 1,
      showLabel: false,
      opacity: total > 24 ? Math.max(0.4, 0.92 - (total - 1 - i) * 0.01) : 0.92,
    });
    if (from != null && !alone) edges.push([from, i]);
    if (free(tab)) return;
    for (let k = 0; k < i; k++) if (free(tabs[k]) && tabs[k].parent === tab.id) edges.push([k, i]);
    if (parent === undefined || last == null) last = i;
  });

  // Names: the current tab first, then the newest. Each on the side where it is in nobody's way.
  const taken = points.map((q) => ({ l: q.x - 10, r: q.x + 10, t: q.y - 10, b: q.y + 10 }));
  const hit = (a, b) => a.l < b.r && a.r > b.l && a.t < b.b && a.b > b.t;
  const order = points.map((_, i) => i).sort((a, b) => (points[b].isCurrent - points[a].isCurrent) || b - a);
  for (const i of order) {
    const q = points[i];
    const w = Math.min(150, 8 + q.title.length * 7);
    const d = q.isCurrent ? 18 : 10;
    const spots = [
      { l: q.x + d, t: q.y - 9, how: 'left' }, { l: q.x - d - w, t: q.y - 9, how: 'right' },
      { l: q.x - w / 2, t: q.y + d + 1, how: 'center' }, { l: q.x - w / 2, t: q.y - d - 19, how: 'center' },
    ].map((r) => ({ ...r, r: r.l + w, b: r.t + 18 }));
    let best = null;
    for (const r of spots) {
      if (r.l < 70 || r.r > winW - 12 || r.t < 40 || (r.l < 440 && r.t < 330)) continue;
      // The current tab is always named, over other stars if it must be.
      const over = taken.filter((o, k) => k !== i && hit(r, o)).length;
      if (over && !q.isCurrent) continue;
      const c = [{ x: r.l, y: r.t }, { x: r.r, y: r.t }, { x: r.r, y: r.b }, { x: r.l, y: r.b }];
      const lines = edges.filter(([m, n]) => c.some((k, z) => crosses(k, c[(z + 1) % 4], points[m], points[n]))).length + over * 20;
      if (!best || lines < best.lines) best = { ...r, lines };
    }
    if (!best || (best.lines > 0 && !q.isCurrent && total > 6)) continue;
    taken.push(best);
    q.showLabel = true;
    q.label = { x: Math.round(best.l), y: Math.round(best.t), width: w, align: best.how };
  }
  return { points, edges };
}

// The wallpaper is big, so it lives here and not in the UI state that gets compared on every render.
let wallpaperUrl = '';
let wallpaperRev = 0;
export function setWallpaper(url) {
  const next = typeof url === 'string' && url.startsWith('data:image/') ? url : '';
  if (next !== wallpaperUrl) { wallpaperUrl = next; wallpaperRev += 1; }
  return wallpaperRev;
}
export function wallpaperPicture() { return wallpaperUrl; }
export function hasWallpaper() { return !!wallpaperUrl; }
export function wallpaperVersion() { return wallpaperRev; }

/** Render New Tab greeting, clock, date, hint, and constellation. */
export function renderNewTab(container, state, onSelectTab) {
  const data = state.newTab || {};
  // The trail of the space you are in, as in the rail.
  const tabs = (state.tabs || []).filter((t) => (t.space ?? 0) === (state.activeSpace ?? 0));
  const activeTabId = state.activeTab ?? (tabs[0]?.id || 1);

  // 1. Clock, greeting, date block (left 120, top 92)
  const header = el('div', 'newtab-header');
  header.style.cssText = 'position:absolute;left:calc(var(--rail) + 64px);top:92px;pointer-events:none;transition:left var(--dur-slow) var(--ease-in-out);';

  const set = state.settings || {};
  const name = typeof set.greetingName === 'string' ? set.greetingName.trim() : '';
  const greetingEl = el('div', null, data.greeting || (name ? `${getGreeting()}, ${name}` : getGreeting()));
  greetingEl.style.cssText = 'font-size:15px;color:var(--text-muted);';

  const clockEl = el('div', null, data.clock || formatClock(new Date(), set.clockFormat === '12-hour'));
  clockEl.style.cssText = 'font-size:84px;font-weight:400;letter-spacing:-3px;line-height:1.05;color:var(--text-strong);margin-top:4px;';

  const dateEl = el('div', null, data.date || formatDate());
  dateEl.style.cssText = 'font-size:15px;color:var(--text-muted);margin-top:2px;';

  // Options (AUDIT-37): each one off removes its line; everything on is the approved design.
  if (set.showGreeting !== false) header.append(greetingEl);
  if (set.showClock !== false) header.append(clockEl, dateEl);
  if (header.children.length) container.append(header);

  // Wallpaper (new tab only): a picked image under a flat dim, optionally blurred. None = nothing drawn.
  if (wallpaperUrl) {
    const blurPx = { Light: 4, Medium: 8, Strong: 16 }[set.wallpaperBlur] || 0;
    const dim = (parseInt(set.wallpaperDim, 10) || 0) / 100;
    const wp = el('div', 'newtab-wallpaper');
    wp.style.cssText = `position:absolute;inset:${blurPx ? -blurPx * 2 : 0}px;background-image:url("${wallpaperUrl}");background-size:cover;background-position:center;${blurPx ? `filter:blur(${blurPx}px);` : ''}pointer-events:none;`;
    const shade = el('div', 'newtab-wallpaper-dim');
    shade.style.cssText = `position:absolute;inset:0;background:rgba(0,0,0,${dim});pointer-events:none;`;
    const holder = el('div');
    // Right of the rail, so the rail and its stars stay on the sky.
    holder.style.cssText = 'position:absolute;top:0;right:0;bottom:0;left:var(--rail, 56px);overflow:hidden;pointer-events:none;';
    holder.append(wp, shade);
    container.insertBefore(holder, container.firstChild);
  }

  // 2. Hint text (left 120, top 262, width 260)
  const hintEl = el('div', 'newtab-hint', data.hint || 'Your open tabs, drawn as a trail. Select a star to jump back to it.');
  hintEl.style.cssText = 'position:absolute;left:calc(var(--rail) + 64px);top:262px;transition:left var(--dur-slow) var(--ease-in-out);font-size:13px;color:var(--text-muted);width:260px;line-height:1.5;pointer-events:none;';
  if (set.showTrailHint !== false) container.append(hintEl);

  // 3. Constellation points and edges
  let points = [];
  let edges = [];

  if (data.points && data.labels) {
    // Exact fixture data (Main board)
    points = data.points.map((pt, i) => {
      const isCurrent = i === (data.current ?? 0);
      const fixtureRadii = [14, 3, 3.6, 3, 3.3, 2.8];
      return {
        id: tabs[i]?.id ?? (i + 1),
        title: data.labels[i] || `Tab ${i + 1}`,
        x: pt[0],
        y: pt[1],
        radius: fixtureRadii[i] || 3.0,
        isCurrent,
        showLabel: true,
        opacity: 0.92,
      };
    });
    edges = data.edges || [];
  } else {
    // Deterministic generated layout from tab tree
    const generated = layoutConstellation(tabs, activeTabId);
    points = generated.points;
    edges = generated.edges;
  }

  // Constellation SVG overlay
  const isFixture = document.body.classList.contains('fixture');
  const winW = isFixture ? 1280 : (window.innerWidth / interfaceScale() || 1280);
  const winH = isFixture ? 800 : (window.innerHeight / interfaceScale() || 800);

  const constelSvg = svg('svg', {
    width: winW,
    height: winH,
    viewBox: `0 0 ${winW} ${winH}`,
    style: 'position:absolute;left:0;top:0;pointer-events:none;',
    'aria-hidden': 'true',
  });

  // Edges
  edges.forEach(([fromIdx, toIdx]) => {
    const p1 = points[fromIdx];
    const p2 = points[toIdx];
    if (p1 && p2) {
      const line = svg('line', {
        x1: p1.x,
        y1: p1.y,
        x2: p2.x,
        y2: p2.y,
        stroke: 'var(--white)',
        'stroke-opacity': '.18',
        'stroke-width': 1,
      });
      constelSvg.append(line);
    }
  });

  // Stars in SVG, or the sites' own icons (N-05)
  const siteIcons = state.settings?.tabIcons === 'Site icons';
  points.forEach((pt) => {
    const icon = siteIcons ? tabs.find((t) => t.id === pt.id)?.icon : '';
    if (icon) {
      if (pt.isCurrent) {
        constelSvg.append(svg('circle', { cx: pt.x, cy: pt.y, r: 14, fill: 'none', stroke: 'var(--accent)', 'stroke-opacity': '.4' }));
      }
      constelSvg.append(svg('image', { href: icon, x: pt.x - 8, y: pt.y - 8, width: 16, height: 16, opacity: String(pt.opacity ?? 1) }));
    } else if (pt.isCurrent) {
      // Active tab: ring r 14, stroke-opacity .4, accent star 20 at center
      const ring = svg('circle', {
        cx: pt.x,
        cy: pt.y,
        r: 14,
        fill: 'none',
        stroke: 'var(--accent)',
        'stroke-opacity': '.4',
      });
      constelSvg.append(ring);

      const starSvg = svg('svg', {
        x: pt.x - 10,
        y: pt.y - 10,
        width: 20,
        height: 20,
        viewBox: '0 0 24 24',
      });
      starSvg.append(svg('path', { d: STAR_PATH, fill: 'var(--accent)' }));
      constelSvg.append(starSvg);
    } else {
      // Other tabs: white dot at .92 opacity (faded for older tabs in 100+ mode)
      const dot = svg('circle', {
        cx: pt.x,
        cy: pt.y,
        r: pt.radius,
        fill: 'var(--white)',
        opacity: String(pt.opacity ?? 0.92),
      });
      constelSvg.append(dot);
    }
  });

  container.append(constelSvg);

  // 4. Interactive labels and click targets
  // Label at x + 16, y - 9 (DESIGN.md §9)
  points.forEach((pt) => {
    const isCurrent = pt.isCurrent;

    // Interactive clickable star button
    const hitBtn = el('button', 'constellation-star');
    hitBtn.setAttribute('aria-label', pt.title);
    if (pt.label || !pt.showLabel) hitBtn.title = pt.title; // the name may be shortened or left out
    hitBtn.style.cssText = `position:absolute;left:${pt.x - 16}px;top:${pt.y - 16}px;width:32px;height:32px;border-radius:16px;background:transparent;cursor:pointer;`;
    hitBtn.addEventListener('click', () => {
      if (onSelectTab) onSelectTab(pt.id);
    });
    container.append(hitBtn);

    // Label (if showLabel is true)
    if (pt.showLabel !== false) {
      const labelSpan = el('span', 'constellation-label', pt.title);
      labelSpan.style.cssText = `position:absolute;left:${pt.x + 16}px;top:${pt.y - 9}px;font-size:13px;color:${isCurrent ? 'var(--text)' : 'var(--text-muted)'};white-space:nowrap;cursor:pointer;opacity:${pt.opacity ?? 1};`;
      if (pt.label) labelSpan.style.cssText += `left:${pt.label.x}px;top:${pt.label.y}px;width:${pt.label.width}px;text-align:${pt.label.align};overflow:hidden;text-overflow:ellipsis;`;
      labelSpan.addEventListener('click', () => {
        if (onSelectTab) onSelectTab(pt.id);
      });
      container.append(labelSpan);
    }
  });
}
