// The small live window beside the settings that change how things look (H7). It wears the real colours,
// roundness and glass, and its parts go to their new places when a setting changes them. It is kept
// between drawings of the page; nothing in it moves by itself.
import { WINDOW_BUTTON_LOOKS } from './interface.js';

const SVG = 'http://www.w3.org/2000/svg';
const STAR = 'M12 2C12.8 8.5 15.5 11.2 22 12C15.5 12.8 12.8 15.5 12 22C11.2 15.5 8.5 12.8 2 12C8.5 11.2 11.2 8.5 12 2Z';
function el(cls, ...children) {
  const e = document.createElement('div');
  e.className = cls;
  e.append(...children);
  return e;
}
function svg(tag, attrs, ...children) {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...children);
  return e;
}
const star = (size) => svg('svg', { width: size, height: size, viewBox: '0 0 24 24' }, svg('path', { d: STAR, fill: 'currentColor' }));

/** Always the same sky: 48 stars, of which the first share is shown. */
const STARS = Array.from({ length: 48 }, (_, i) => {
  const r = (n) => { const x = Math.sin((i + 1) * n) * 43758.5453; return x - Math.floor(x); };
  return { x: r(12.9) * 320, y: r(78.2) * 200, s: 0.5 + r(37.7) * 0.7, o: 0.3 + r(93.9) * 0.5 };
});

let parts = null;
function build() {
  const sky = svg('svg', { class: 'look-sky', viewBox: '0 0 320 200', preserveAspectRatio: 'xMidYMid slice' });
  const wallpaper = el('look-wallpaper');
  const rail = el('look-rail');
  const page = el('look-page', el('look-line'), el('look-line'), el('look-line'), el('look-line'), el('look-picture'));
  const answer = el('look-answer');
  const notch = el('look-notch');
  const helm = el('look-helm');
  const guide = el('look-guide');
  const time = el('look-time');
  const window = el('look', sky, wallpaper, page, time, rail, notch, answer, guide, helm);
  window.setAttribute('role', 'img');
  return { window, sky, wallpaper, rail, page, answer, notch, helm, guide, time };
}

function paint(s, kind, wallpaper) {
  const p = parts;
  const data = p.window.dataset;
  data.kind = kind;
  data.trail = s.trail === 'Wide' ? 'wide' : 'narrow';
  data.float = s.floatingRail && kind === 'page' ? '1' : '0';
  data.helm = String(s.helmPosition || 'Bottom').toLowerCase().replace(' ', '-');
  data.glass = document.documentElement.dataset.glass || 'off';
  p.window.style.setProperty('--look-size', String((parseInt(s.uiScale, 10) || 100) / 100));

  const share = (s.stars || 'Still') === 'Off' ? 0 : (parseInt(s.skyDensity, 10) || 100) / 100;
  p.sky.replaceChildren(...STARS.slice(0, Math.round(STARS.length * share)).map((t) => svg('circle', { cx: t.x, cy: t.y, r: t.s, opacity: t.o })));
  if (share && s.shootingStars) p.sky.append(svg('path', { class: 'look-comet', d: 'M214 46l34-17' }));

  // The trail: a few tabs, the third in front; its shortcuts above it.
  const icons = s.tabIcons === 'Site icons';
  const shortcuts = ['railMail', 'railCalendar', 'railNotes', 'railMaps', 'railAi'].filter((k) => s[k] !== 'Off').length;
  const sky = el('look-shortcuts', ...Array.from({ length: shortcuts }, () => el('')));
  const tabs = el('look-tabs', ...[0, 1, 2, 3].map((i) => {
    const node = el(i === 2 ? 'look-now' : icons ? 'look-icon' : 'look-dot');
    if (i === 2) node.append(star(9));
    return el('look-tab', node, el('look-name'));
  }));
  p.rail.replaceChildren(sky, tabs);

  const look = WINDOW_BUTTON_LOOKS[s.windowButtons] || WINDOW_BUTTON_LOOKS.Default;
  p.notch.dataset.winButtons = s.windowButtons || 'Default';
  p.notch.replaceChildren(...['Minimize', 'Maximize', 'Close'].map((name) => {
    const g = look[name];
    const round = s.windowButtons === 'Circles';
    const icon = svg('svg', { width: round ? 6 : 8, height: round ? 6 : 8, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': round ? 0 : Number(look.stroke) * 1.5, 'stroke-linecap': 'round' },
      g.d ? svg('path', { d: g.d }) : svg('rect', { x: 6, y: 6, width: 12, height: 12, rx: g.rect }));
    const b = el(`win-${name.toLowerCase()}`);
    b.append(icon);
    return b;
  }));

  const nav = s.showNavButtons === false ? [] : [svg('svg', { width: 7, height: 7, viewBox: '0 0 24 24' }, svg('path', { d: 'M15 5l-7 7 7 7' })), svg('svg', { width: 7, height: 7, viewBox: '0 0 24 24' }, svg('path', { d: 'M9 5l7 7-7 7' }))];
  const reload = s.showReload === false ? [] : [svg('svg', { width: 7, height: 7, viewBox: '0 0 24 24' }, svg('path', { d: 'M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5' }))];
  p.helm.replaceChildren(...nav, el('look-address'), ...reload, (() => { const a = el('look-star'); a.append(star(8)); return a; })());
  p.guide.hidden = s.showGuideBar === false;
  p.answer.textContent = 'An answer from the Helm is set like this.';

  if (kind === 'newtab') {
    const now = new Date();
    const clock = now.toLocaleTimeString('en-GB', { hour: 'numeric', minute: '2-digit', hour12: s.clockFormat === '12-hour' });
    const hello = now.getHours() < 5 || now.getHours() > 17 ? 'Good evening' : now.getHours() < 12 ? 'Good morning' : 'Good afternoon';
    const line = (cls, text, on) => { const e = el(cls); e.textContent = text; e.hidden = !on; return e; };
    p.time.replaceChildren(
      line('look-hello', hello + (s.greetingName ? `, ${s.greetingName}` : ''), s.showGreeting !== false),
      line('look-clock', clock, s.showClock !== false),
      line('look-day', now.toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' }), s.showClock !== false),
    );
    p.wallpaper.style.backgroundImage = wallpaper ? `url("${wallpaper}")` : '';
    p.wallpaper.style.filter = wallpaper ? `blur(${({ Light: 1, Medium: 2, Strong: 4 })[s.wallpaperBlur] || 0}px) brightness(${1 - (parseInt(s.wallpaperDim, 10) || 0) / 100})` : '';
  }
  p.window.setAttribute('aria-label', kind === 'newtab' ? 'How a new tab looks with these settings' : 'How the browser looks with these settings');
}

/** The window, showing `kind`: 'page' or 'newtab'. It changes to the new settings once it is on the page. */
export function lookPreview(settings, kind, wallpaper = '') {
  const first = !parts;
  if (first) parts = build();
  if (first || parts.window.dataset.kind !== kind) paint(settings, kind, wallpaper);
  else {
    requestAnimationFrame(() => {
      parts.window.getBoundingClientRect(); // where everything stood, so that it goes from there
      paint(settings, kind, wallpaper);
    });
  }
  return parts.window;
}
