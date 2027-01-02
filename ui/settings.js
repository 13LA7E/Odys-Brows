// Settings page shell (DESIGN.md §9, PHASES.md P2-07, P7-02, P8-01, P8-02).
// Manages settings state, navigation, appearance, AI, passwords, privacy, shortcuts, and about.

import { renderDevices } from './devices.js';
import { lookPreview } from './lookpreview.js';
import { wallpaperPicture } from './newtab.js';
import { captureShortcut, cancelCapture } from './shortcuts.js';
import { sharedLook, shownSettings } from './systemlook.js';
import { buildThemeRows, spaceName, DEFAULT_THEME_NAME, SPACE_NAMES, THEME_PRESETS } from './themes.js';

const SVG = 'http://www.w3.org/2000/svg';

export const DEFAULT_SETTINGS = {
  windowStart: 'Maximised',
  matchSystem: false,
  locationSource: 'Off',
  locationPlace: {},
  stars: 'Still',
  shootingStars: false,
  starsFollowCursor: true,
  accent: 'Sea',
  trail: 'Narrow',
  searchEngine: 'DuckDuckGo',
  customEngine: { name: '', url: '' },
  startup: 'Restore tabs',
  windowButtons: 'Default',
  helmPosition: 'Bottom',
  translateTo: 'English',
  translateWith: 'Built-in',
  readingSize: 1,
  readingLight: false,
  tabIcons: 'Stars',
  railMail: 'Gmail',
  railCalendar: 'Google',
  railNotes: 'Built-in',
  railMaps: 'Google',
  railAi: 'Claude',
  railOdysseus: true,
  railCustom: {},
  railPlaces: {},
  linkTarget: 'New tab',
  connections: 0,
  webpToJpg: true,
  downloadFolder: '',
  askWhereToSave: false,
  sortDownloads: false,
  downloadLimit: 0,
  downloadsAtOnce: 0,
  sleepMinutes: 10,
  globalPrivacyControl: true,
  httpsOnly: false,
  blockThirdPartyCookies: false,
  cleanLinks: true,
  hideLocalAddress: false,
  fingerprintProtection: false,
  secureDns: 'Automatic',
  clearHistoryOnExit: false,
  clearSiteDataOnExit: false,
  offerSavePasswords: true,
  autofillPasswords: true,
  shortcuts: {},
  skyDensity: '100%',
  skySpeed: 'Normal',
  cometRate: 'Normal',
  lowPower: false,
  updateExtensions: true,
  programsSeeTabs: false,
  programsSeeHistory: false,
  programsSeeDownloads: false,
  syncTabs: true,
  syncBookmarks: true,
  syncHistory: true,
  batterySaver: 'On battery',
  memoryLimit: 0,
  cpuCores: 0,
  showClock: true,
  clockFormat: '24-hour',
  showGreeting: true,
  greetingName: '',
  showTrailHint: true,
  wallpaperDim: '40%',
  wallpaperBlur: 'Off',
  reduceMotion: 'Auto',
  glass: 'Light',
  pinnedExtensions: [],
  aiTools: true,
  autoUpdateCheck: true,
  updateUrl: '',
  aiControl: true,
  radius: 'Default',
  uiScale: '100%',
  showNavButtons: true,
  showReload: true,
  showGuideBar: true,
  shieldsEnabled: true,
  warnDangerousSites: true,
  hideCookieNotices: true,
  floatingRail: false,
  answerFont: 'Sans',
  answerSize: 'Default',
  answerWidth: 'Default',
  theme: 'Default',
  customThemes: {},
  spaces: [{ name: 'Home', accent: '', theme: '' }, { name: 'Work', accent: '', theme: '' }, { name: 'Personal', accent: '', theme: '' }],
};
// The schema (allowed values and defaults) lives in app/shell/src/settings.rs; a test checks that
// this list matches it. Values here are only used before the shell has sent the real settings.

export const ACCENTS = {
  Sea: { varName: '--accent-sea' },
  Mint: { varName: '--accent-mint' },
  Lilac: { varName: '--accent-lilac' },
  Amber: { varName: '--accent-amber' },
  Rose: { varName: '--accent-rose' },
};

const SECTIONS = [
  'General',
  'Appearance',
  'New tab',
  'Shields',
  'Odysseus',
  'Passwords',
  'Privacy',
  'Shortcuts',
  'About',
];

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

/** Load settings from localStorage or fallback to defaults. */
export function loadSettings() {
  try {
    const raw = localStorage.getItem('odyssey_settings');
    if (raw) {
      const parsed = JSON.parse(raw);
      return { ...DEFAULT_SETTINGS, ...parsed };
    }
  } catch (_e) {
    // Ignore storage parse errors
  }
  return { ...DEFAULT_SETTINGS };
}

/** Save settings to localStorage and send IPC message to Rust. */
export function saveSettings(settings) {
  try {
    localStorage.setItem('odyssey_settings', JSON.stringify(settings));
  } catch (_e) {
    // Ignore quota errors
  }
  if (typeof window.odysseyBridge === 'function') {
    window.odysseyBridge(JSON.stringify({ type: 'save-settings', settings }));
  }
}

/** Apply accent color to document root. */
export function applyAccent(accentName) {
  const found = ACCENTS[accentName] || ACCENTS.Sea;
  document.documentElement.style.setProperty('--accent', `var(${found.varName})`);
}

let lastSection = null;
let editedSpace = null; // the space whose look Settings shows; null: the one you are in
let pwAddOpen = false;
let pwCheckConfirm = false;
let pwExportConfirm = false;

const fixture = () => document.documentElement.classList.contains('fixture');

/** The heading of a group of rows. Not in the approved design, so fixture mode has none of them. */
function groupHead(text) {
  return fixture() ? '' : el('div', 'settings-group', text);
}

/** A soft sign for each section, 24 by 24. */
const SECTION_ICONS = {
  General: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 9a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM9 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
  Appearance: 'M12 3c.7 5 3 7.300 9 9-6 1.700-8.300 4-9 9-.7-5-3-7.300-9-9 6-1.700 8.300-4 9-9z',
  'New tab': 'M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM12 9v6M9 12h6',
  Shields: 'M12 3l7 3v5c0 4.500-3 8-7 10-4-2-7-5.500-7-10V6z',
  Downloads: 'M12 4v11M7.500 11l4.500 4.500 4.500-4.500M5 20h14',
  Performance: 'M4.500 18a9 9 0 1 1 15 0M12 13l4-4.500',
  Odysseus: 'M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8l-5 4v-4H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z',
  Passwords: 'M14.500 14a4.500 4.500 0 1 0-4.300-3.200L4 17v3h3l1.500-1.500V17H10l2.500-2.500M15.500 8.500h.01',
  Devices: 'M4 5h12v9H4zM2.500 18H12M15.500 10H21v9h-5.500z',
  Privacy: 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3',
  Shortcuts: 'M4 7h16v10H4zM7.500 10.500h.01M11 10.500h.01M14.500 10.500h.01M8.500 14h7',
  About: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01',
};
function icon(d, size = 18) {
  const s = svg('svg', { width: size, height: size, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' });
  s.append(svg('path', { d }));
  return s;
}

// What people call a thing that has another name here.
const ALSO = {
  'Interface size': 'zoom bigger text font scale', Glass: 'blur transparency frosted transparent', 'Corner roundness': 'radius rounded square',
  'Reduce motion': 'animation animations springs', 'Address bar position': 'helm url bar', 'Floating trail': 'sidebar side bar hide tabs', 'Tabs in the trail': 'favicon icons',
  'Put background tabs to sleep': 'memory ram suspend', 'On startup': 'restore session open', 'Clock and date': 'time', Wallpaper: 'background picture image',
  'Cookies and site data': 'cookie delete', 'Browsing history': 'delete clear', 'Window buttons': 'close minimise maximise', Theme: 'dark light colour color black',
  'Default search engine': 'google duckduckgo bing', 'Low power': 'battery', 'Backup file': 'export import restore move computer',
};

function makeRow(label, desc, controlEl) {
  const r = el('div', 'settings-row');
  r.style.cssText = 'display:flex;align-items:center;gap:32px;padding:18px 0;';
  const info = el('div');
  info.style.cssText = 'flex:1;';
  const lbl = el('div', null, label);
  lbl.style.cssText = 'font-size:15px;font-weight:500;color:var(--text);';
  info.append(lbl);
  if (desc) {
    const d = el('div', null, desc);
    d.style.cssText = 'font-size:13px;color:var(--text-muted);margin-top:4px;line-height:1.45;';
    info.append(d);
  }
  // A switch has no text of its own: the row names it, for screen readers.
  if (controlEl.getAttribute?.('role') === 'switch') controlEl.setAttribute('aria-label', label);
  r.append(info, controlEl);
  return r;
}

const RAIL_CHOICES = [
  ['mail', 'railMail', 'Mail', ['Gmail', 'Outlook', 'Yahoo', 'Proton', 'iCloud', 'Custom', 'Off']],
  ['calendar', 'railCalendar', 'Calendar', ['Google', 'Outlook', 'Proton', 'iCloud', 'Custom', 'Off']],
  ['notes', 'railNotes', 'Notes', ['Built-in', 'Keep', 'Notion', 'OneNote', 'Custom', 'Off']],
  ['maps', 'railMaps', 'Maps', ['Google', 'OpenStreetMap', 'Bing', 'Custom', 'Off']],
  ['ai', 'railAi', 'AI assistant', ['Claude', 'ChatGPT', 'Gemini', 'Copilot', 'Perplexity', 'Mistral', 'Custom', 'Off']],
];

function makeSwitch(checked, onChange) {
  const switchBtn = el('button');
  switchBtn.setAttribute('role', 'switch');
  switchBtn.setAttribute('aria-checked', checked ? 'true' : 'false');
  switchBtn.style.cssText = checked
    ? 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:42px;height:24px;border-radius:12px;position:relative;background:var(--accent);'
    : 'border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:42px;height:24px;border-radius:12px;position:relative;background:var(--w-toggle-off);';
  const knob = el('span');
  knob.style.cssText = checked
    ? 'position:absolute;top:3px;width:18px;height:18px;border-radius:9px;background:var(--toggle-knob, var(--white));left:21px;transition:left .15s ease;'
    : 'position:absolute;top:3px;width:18px;height:18px;border-radius:9px;background:var(--white);left:3px;transition:left .15s ease;';
  switchBtn.append(knob);
  switchBtn.addEventListener('click', () => onChange(!checked));
  return switchBtn;
}

export const TRANSLATE_TO = ['Arabic', 'Bengali', 'Bulgarian', 'Chinese (Simplified)', 'Chinese (Traditional)', 'Croatian', 'Czech', 'Danish', 'Dutch', 'English', 'Estonian', 'Finnish', 'French', 'German', 'Greek', 'Hebrew', 'Hindi', 'Hungarian', 'Indonesian', 'Italian', 'Japanese', 'Korean', 'Latvian', 'Lithuanian', 'Norwegian', 'Persian', 'Polish', 'Portuguese', 'Romanian', 'Russian', 'Serbian', 'Slovak', 'Slovenian', 'Spanish', 'Swedish', 'Thai', 'Turkish', 'Ukrainian', 'Urdu', 'Vietnamese'];
const SEARCH_ENGINES = ['DuckDuckGo', 'Google', 'Brave', 'Bing', 'Startpage', 'Ecosia', 'Custom'];

/** A custom search URL: http(s) with %s or {query} where the search words go. */
export function validCustomEngineUrl(url) {
  return /^https?:\/\//i.test(url) && (url.includes('%s') || url.includes('{query}')) && url.length <= 400 && !/[\u0000-\u001f]/.test(url);
}

/** A drop-down in the Settings row style. options: [[value, label], ...]. */
function makeSelect(options, selected, ariaLabel, onPick) {
  const wrap = el('div');
  wrap.style.cssText = 'position:relative;display:inline-block;';
  const btn = el('button');
  btn.setAttribute('aria-label', ariaLabel);
  btn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;margin:0;cursor:pointer;height:34px;min-width:160px;padding:0 12px;border-radius:10px;background:var(--w-field);display:flex;align-items:center;justify-content:space-between;gap:12px;font-size:13.5px;color:var(--text);';
  const current = options.find(([v]) => v === selected) || options[0];
  const valSpan = el('span', null, current[1]);
  const chev = el('span');
  chev.style.cssText = 'color:var(--text-muted);display:flex;';
  const ico = svg('svg', { width: 16, height: 16, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' });
  ico.append(svg('path', { d: 'M7 10l5 5 5-5' }));
  chev.append(ico);
  btn.append(valSpan, chev);
  const dropdown = el('div');
  dropdown.style.cssText = 'display:none;position:absolute;right:0;top:38px;min-width:160px;border-radius:10px;background:var(--surface);box-shadow:var(--shadow-popover);padding:4px 0;z-index:20;';
  options.forEach(([value, label]) => {
    const o = el('button', null, label);
    o.style.cssText = 'border:0;background:none;color:inherit;font:inherit;margin:0;cursor:pointer;width:100%;height:32px;padding:0 12px;display:flex;align-items:center;font-size:13px;color:var(--text);';
    o.addEventListener('click', (e) => {
      e.stopPropagation();
      dropdown.style.display = 'none';
      onPick(value);
    });
    dropdown.append(o);
  });
  btn.addEventListener('click', () => {
    dropdown.style.display = dropdown.style.display === 'none' ? 'block' : 'none';
  });
  wrap.append(btn, dropdown);
  return wrap;
}

function makeSegmented(options, selected, onChange) {
  const box = el('div');
  box.style.cssText = 'display:flex;padding:3px;border-radius:10px;background:var(--w-field);';
  options.forEach((opt) => {
    const isSel = opt === selected;
    const btn = el('button', null, opt);
    btn.style.cssText = isSel
      ? 'border:0;background:none;color:inherit;font:inherit;padding:0 14px;margin:0;cursor:pointer;height:30px;border-radius:7px;font-size:13px;background:var(--w-segment-selected);color:var(--text-strong);'
      : 'border:0;background:none;color:inherit;font:inherit;padding:0 14px;margin:0;cursor:pointer;height:30px;border-radius:7px;font-size:13px;background:transparent;color:var(--text-muted);';
    btn.addEventListener('click', () => onChange(opt));
    box.append(btn);
  });
  return box;
}

function makeTextInput(value, placeholder, isPassword, onInput) {
  const input = el('input');
  input.type = isPassword ? 'password' : 'text';
  input.value = value || '';
  input.placeholder = placeholder || '';
  input.style.cssText = 'height:34px;border-radius:8px;border:1px solid var(--w-field);background:var(--w-field);color:var(--text);font:inherit;font-size:13.5px;padding:0 12px;outline:none;min-width:240px;';
  input.addEventListener('input', () => onInput(input.value));
  return input;
}

// What is being typed for a backup. Here and not in the state, so a redraw does not lose it.
let backupBox = null; // null, {mode: 'save' | 'restore', a: '', b: '', passwords: true, name: ''}

/** Save a backup file, or restore one (Q-11). */
function backupRows(rows, state, rerender) {
  // Done: the password is no longer needed.
  if (state.backup?.ok && /^(Saved|Restored)/.test(state.backup.text)) backupBox = null;
  const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
  const open = (mode, more = {}) => { backupBox = { mode, a: '', b: '', passwords: true, ...more }; state.backup = null; rerender(); };
  const file = el('input', 'backup-file');
  file.type = 'file';
  file.accept = '.backup';
  file.style.display = 'none';
  file.addEventListener('change', async () => {
    const f = file.files && file.files[0];
    if (!f) return;
    if (f.size > 32 * 1024 * 1024) { state.backup = { ok: false, text: 'This is not a Constellations backup.' }; rerender(); return; }
    const bytes = new Uint8Array(await f.arrayBuffer());
    for (let i = 0; i < bytes.length || i === 0; i += 150000) {
      send({ type: 'backup-part', first: i === 0, data: btoa(Array.from(bytes.subarray(i, i + 150000), (c) => String.fromCharCode(c)).join('')) });
    }
    open('restore', { name: f.name });
  });
  const buttons = el('div');
  buttons.style.cssText = 'display:flex;gap:10px;';
  buttons.append(makeButton('Save', false, () => open('save')), makeButton('Restore', false, () => file.click()), file);
  rows.append(makeRow('Backup file', 'Settings, bookmarks, notes and passwords in one locked file, for another computer or phone.', buttons));

  const line = (text) => {
    const d = el('div', 'backup-status', text);
    d.setAttribute('role', 'status');
    d.style.cssText = 'font-size:13.5px;line-height:1.5;color:var(--text-soft);';
    return d;
  };
  if (backupBox) {
    const saving = backupBox.mode === 'save';
    const box = el('div', 'backup-box');
    box.style.cssText = 'display:flex;flex-direction:column;gap:12px;padding:16px;border-radius:12px;background:var(--w-field);margin:4px 0 16px;';
    box.append(line(saving ? 'Choose a password for the file. If you forget it, nobody can open the file.' : `The password of ${backupBox.name}. Its settings replace yours; bookmarks, notes and passwords are added.`));
    const inputs = el('div');
    inputs.style.cssText = 'display:flex;gap:10px;flex-wrap:wrap;';
    const field = (key, hint) => {
      const i = makeTextInput(backupBox[key], hint, true, () => {});
      i.setAttribute('aria-label', hint);
      i.autocomplete = 'new-password';
      i.addEventListener('input', () => { backupBox[key] = i.value; });
      i.addEventListener('keydown', (e) => { if (e.key === 'Enter') go(); });
      return i;
    };
    inputs.append(field('a', 'Password'));
    if (saving) inputs.append(field('b', 'Password again'));
    box.append(inputs);
    if (saving) box.append(makeRow('Saved passwords', 'Your system asks who you are first.', makeSwitch(backupBox.passwords, (on) => { backupBox.passwords = on; rerender(); })));
    const go = () => {
      const { a, b, passwords } = backupBox;
      if (saving && a !== b) { state.backup = { ok: false, text: 'The two passwords are not the same.' }; rerender(); return; }
      if (saving && [...a].length < 10) { state.backup = { ok: false, text: 'Choose a password of at least 10 characters.' }; rerender(); return; }
      state.backup = { ok: true, text: saving ? 'Saving' : 'Opening' };
      send(saving ? { type: 'backup-save', password: a, passwords } : { type: 'backup-restore', password: a });
      rerender();
    };
    const foot = el('div');
    foot.style.cssText = 'display:flex;gap:10px;';
    foot.append(makeButton('Cancel', false, () => { backupBox = null; state.backup = null; rerender(); }), makeButton(saving ? 'Save backup' : 'Restore', true, go));
    box.append(foot);
    rows.append(box);
  }
  if (state.backup) {
    const st = line(state.backup.text);
    st.style.cssText += 'display:flex;align-items:center;gap:12px;flex-wrap:wrap;margin-bottom:16px;';
    if (state.backup.path) st.append(makeButton('Show in folder', false, () => send({ type: 'show-in-folder', path: state.backup.path })));
    rows.append(st);
  }
}

const PERMISSION_NAMES = {
  close: 'Forget on close',
  camera: 'Camera', microphone: 'Microphone', location: 'Location', notifications: 'Notifications', clipboard: 'Clipboard',
  network: 'Devices on your network', downloads: 'Several downloads', midi: 'Music devices', windows: 'Your screens', idle: 'Whether you are there',
};
let permissionsAsked = false;

// Location (G-03). Here and not in the state, so a redraw does not lose them.
let automaticAsked = false; // the explanation is open
let placeTyped = '';
let cities = null; // loaded the first time a place is typed

const plain = (s) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();
const inNumbers = (p) => `${p.latitude.toFixed(2)}, ${p.longitude.toFixed(2)}`;

/** Places for what was typed: two numbers, or cities whose name begins like it, the largest first. */
export async function findPlaces(typed) {
  const n = typed.trim().match(/^([-+]?\d+(?:\.\d+)?)\s*[,;\s]\s*([-+]?\d+(?:\.\d+)?)$/);
  if (n) {
    const [latitude, longitude] = [Number(n[1]), Number(n[2])];
    return Math.abs(latitude) <= 90 && Math.abs(longitude) <= 180
      ? [{ name: '', latitude, longitude, accuracy: 100 }] : [];
  }
  const want = plain(typed);
  if (want.length < 2) return [];
  cities ??= (await import('./cities.js')).default.split('\n').map((line) => {
    const [name, region, country, latitude, longitude, others] = line.split('\t');
    // "berlin, germany" and "berlin germany" find it too.
    const names = [name, ...(others ? others.split('|') : [])].map(plain);
    return { name, region, country, latitude, longitude, keys: names.flatMap((k) => [`${k}, ${plain(region)}, ${plain(country)}`, `${k}, ${plain(country)}`, `${k} ${plain(country)}`]) };
  });
  return cities.filter((c) => c.keys.some((k) => k.startsWith(want))).slice(0, 6).map((c) => ({
    name: [c.name, c.region !== c.name && c.region, c.country].filter(Boolean).join(', '),
    latitude: Number(c.latitude), longitude: Number(c.longitude), accuracy: 10000,
  }));
}

/** Where websites get your location from, and which may (Linux: Windows has its own service). */
function locationRows(rows, state, settings, save) {
  const group = el('div', 'location-settings', 'Location');
  group.classList.add('settings-group');
  rows.append(group);
  const source = settings.locationSource || 'Off';
  // {} until one was chosen.
  const place = typeof settings.locationPlace?.latitude === 'number' ? settings.locationPlace : null;
  const about = {
    Off: 'Websites that ask are told no, without a question.',
    Automatic: state.locationTrouble
      ? 'Your system had no location the last time a website asked. It needs GeoClue, and you to have logged in again since it was installed.'
      : 'Your system\'s location service, only while a website you allowed asks.',
    'Fixed place': place ? 'Websites you allow are always told the place below.' : 'Choose a place below. Until then websites are told no.',
  };
  const pick = (value) => {
    automaticAsked = value === 'Automatic' && source !== 'Automatic';
    if (!automaticAsked) settings.locationSource = value;
    save();
  };
  rows.append(makeRow('Where it comes from', about[source], makeSegmented(['Off', 'Automatic', 'Fixed place'], automaticAsked ? 'Automatic' : source, pick)));

  if (automaticAsked) {
    const box = el('div', 'location-explained');
    box.style.cssText = 'padding:16px 18px;border-radius:12px;background:var(--w-field);font-size:13.5px;line-height:1.55;color:var(--text-soft);';
    const head = el('div', null, 'Who gets what');
    head.style.cssText = 'font-size:14px;font-weight:600;color:var(--text-strong);margin-bottom:6px;';
    box.append(head);
    for (const text of [
      'When a website you allowed asks, the browser asks GeoClue, the location service of your system.',
      'To find you, GeoClue normally sends the hardware addresses and signal strengths of the Wi-Fi networks around you to BeaconDB, a public service on the internet, which also sees your internet address. It isn\'t told which website asked. Your system may be set to another service.',
      'The website gets the place that was found and how exact it is. While no website asks, nothing is sent.',
    ]) {
      const p = el('p', null, text);
      p.style.cssText = 'margin:0 0 8px;';
      box.append(p);
    }
    const buttons = el('div');
    buttons.style.cssText = 'display:flex;gap:10px;margin-top:14px;';
    buttons.append(
      makeButton('Turn on Automatic', true, () => { automaticAsked = false; settings.locationSource = 'Automatic'; save(); }),
      makeButton('Cancel', false, () => { automaticAsked = false; save(); }),
    );
    box.append(buttons);
    rows.append(box);
  } else if (source === 'Fixed place') {
    const found = el('div', 'location-found');
    found.style.cssText = 'display:flex;flex-direction:column;gap:2px;margin:-8px 0 10px;';
    let places = [];
    const choose = (p) => { placeTyped = ''; settings.locationPlace = p; save(); };
    const search = async (typed) => {
      placeTyped = typed;
      const now = await findPlaces(typed);
      if (placeTyped !== typed) return; // more was typed meanwhile
      places = now;
      found.replaceChildren(...places.map((p) => {
        const b = el('button', 'location-choice', p.name || `${p.latitude}, ${p.longitude}`);
        b.style.cssText = 'border:0;font:inherit;font-size:13.5px;color:var(--text);text-align:left;padding:9px 12px;border-radius:var(--r-row);cursor:pointer;';
        b.addEventListener('click', () => choose(p));
        return b;
      }));
      if (!places.length && typed.trim().length > 1) {
        const none = el('div', null, 'No city by that name in the list. Try a larger one nearby, or its latitude and longitude, like 48.21, 16.37.');
        none.style.cssText = 'font-size:13px;color:var(--text-muted);padding:6px 0;';
        found.append(none);
      }
    };
    const input = makeTextInput(placeTyped, 'City, or 48.21, 16.37', false, search);
    input.setAttribute('aria-label', 'City or coordinates');
    input.classList.add('location-place');
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && places[0]) choose(places[0]); });
    const exact = place && (place.accuracy >= 1000 ? `${Math.round(place.accuracy / 1000)} km` : `${Math.round(place.accuracy)} m`);
    rows.append(makeRow(
      place ? place.name || inNumbers(place) : 'No place chosen',
      place ? `${place.name ? `${inNumbers(place)}. ` : ''}Websites are told it's right to about ${exact}. The search stays on this computer.` : 'The search stays on this computer.',
      input,
    ), found);
    if (placeTyped) search(placeTyped);
  }

  const sites = (state.sitePermissions || []).filter((p) => p.kind === 'location');
  const label = el('div', null, 'Websites with an answer');
  label.style.cssText = 'font-size:15px;font-weight:500;color:var(--text);margin-top:14px;';
  const none = el('div', null, sites.length ? 'Private windows ask every time and keep nothing.' : 'None yet. When a website asks, your answer is kept here. Private windows ask every time and keep nothing.');
  none.style.cssText = 'font-size:13px;color:var(--text-muted);margin-top:4px;line-height:1.45;';
  rows.append(label, none);
  for (const item of sites) rows.append(permissionRow(item));
}

function permissionRow(item) {
  const site = item.site.replace(/^https:\/\//, '');
  const remove = makeButton('Remove', false, () => window.odysseyBridge?.(JSON.stringify({ type: 'forget-permission', site: item.site, kind: item.kind })));
  remove.setAttribute('aria-label', `Remove: ${PERMISSION_NAMES[item.kind] || item.kind}, ${site}`);
  const what = item.kind === 'close' ? 'Signed out and forgotten when its last tab closes; never in your history' : `${PERMISSION_NAMES[item.kind] || item.kind}: ${item.allowed ? 'allowed' : 'blocked'}`;
  const row = makeRow(site, what, remove);
  row.classList.add('site-permission');
  return row;
}

/** What sites were allowed or refused, with a button to take it back (Q-10). */
function sitePermissionRows(rows, state, withLocation) {
  // Asked for once each time the section is opened.
  if (!permissionsAsked && !looking) {
    permissionsAsked = true;
    window.odysseyBridge?.(JSON.stringify({ type: 'list-permissions' }));
  }
  const group = el('div', 'site-permissions', 'Site permissions');
  group.classList.add('settings-group');
  rows.append(group);
  const items = (state.sitePermissions || []).filter((p) => withLocation || p.kind !== 'location');
  if (!items.length) {
    const none = el('p', null, `No site may use your camera, microphone${withLocation ? ', location' : ''} or notifications. When one asks, your answer is kept here.`);
    none.style.cssText = 'margin:8px 0 0;max-width:560px;font-size:13.5px;line-height:1.5;color:var(--text-muted);';
    rows.append(none);
    return;
  }
  for (const item of items) rows.append(permissionRow(item));
}

/** Settings > Odysseus: the MCP servers the assistant may use. Their keys never come here. */
function mcpRows(rows, state, settings, again) {
  const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
  if (!state.mcp && window.odysseyBridge) { state.mcp = { servers: [] }; send({ type: 'mcp-list' }); }
  const { servers = [], about = '', ok = true, message = '' } = state.mcp || {};
  const edit = state.mcpEdit;
  const words = (id) => {
    const w = el('div', 'mcp-word', about === id ? message : '');
    w.setAttribute('role', 'status');
    w.style.cssText = `margin-top:6px;font-size:13px;color:${ok ? 'var(--accent)' : 'var(--text-soft)'};`;
    return w;
  };
  const form = () => {
    const box = el('div', 'mcp-form');
    box.style.cssText = 'display:flex;flex-direction:column;gap:10px;padding:14px 0 20px;max-width:460px;';
    const field = (label, key, hint, secret) => {
      const input = makeTextInput(edit[key], hint, secret, (v) => { edit[key] = v; });
      input.setAttribute('aria-label', label);
      input.style.width = '100%';
      const l = el('label', null, label);
      l.style.cssText = 'display:flex;flex-direction:column;gap:5px;font-size:13px;color:var(--text-muted);';
      l.append(input);
      box.append(l);
    };
    field('Name', 'name', 'Notes');
    field('Address', 'url', 'https://example.com/mcp');
    field('Key (optional)', 'key', edit.has_key ? '••••••••  (saved)' : 'If the server wants one', true);
    const row = el('div');
    row.style.cssText = 'display:flex;gap:10px;';
    row.append(
      makeButton(edit.id ? 'Save and test' : 'Add and test', true, () => send({ type: 'mcp-save', id: edit.id || null, name: edit.name, url: edit.url, key: edit.key || null })),
      makeButton('Cancel', false, () => { state.mcpEdit = null; again(); }),
    );
    if (edit.has_key) row.append(makeButton('Forget the key', false, () => send({ type: 'mcp-save', id: edit.id, name: edit.name, url: edit.url, key: '' })));
    box.append(row, words(edit.id || 'new'));
    return box;
  };
  rows.append(groupHead('Tools of other programs'));
  const intro = el('div', null, 'Servers that speak the Model Context Protocol (MCP), by their web address. The assistant can then use their tools. You are asked before each use and see what is sent. Only add servers you trust: they get what the assistant sends them.');
  intro.style.cssText = 'font-size:13.5px;line-height:1.5;color:var(--text-muted);padding:4px 0 8px;max-width:620px;';
  rows.append(intro);
  if (settings.aiTools === false && servers.length) {
    const off = el('div', null, 'They rest while “Search and open pages” is off.');
    off.style.cssText = 'font-size:13px;color:var(--text-soft);padding-bottom:8px;';
    rows.append(off);
  }
  for (const s of servers) {
    if (edit?.id === s.id) { rows.append(form()); continue; }
    const sw = makeSwitch(s.on, (v) => send({ type: 'mcp-switch', id: s.id, on: v }));
    sw.setAttribute('aria-label', `Use ${s.name}`);
    const row = makeRow(s.name, s.url, sw);
    row.classList.add('mcp-server');
    const info = row.firstChild;
    const acts = el('div');
    acts.style.cssText = 'display:flex;gap:8px;margin-top:10px;flex-wrap:wrap;';
    const open = state.mcpOpen === s.id;
    acts.append(
      makeButton('Test', false, () => { state.mcp = { ...state.mcp, about: s.id, ok: true, message: 'Asking for its tools…' }; again(); send({ type: 'mcp-test', id: s.id }); }),
      makeButton('Change', false, () => { state.mcpEdit = { id: s.id, name: s.name, url: s.url, key: '', has_key: s.has_key }; again(); }),
      makeButton('Remove', false, () => send({ type: 'mcp-remove', id: s.id })),
    );
    if (s.tools.length) {
      const b = makeButton(open ? 'Hide tools' : `${s.tools.length} ${s.tools.length === 1 ? 'tool' : 'tools'}`, false, () => { state.mcpOpen = open ? '' : s.id; again(); });
      b.setAttribute('aria-expanded', open ? 'true' : 'false');
      acts.append(b);
    }
    info.append(acts, words(s.id));
    rows.append(row);
    if (!open) continue;
    for (const t of s.tools) {
      const line = el('div', 'mcp-tool');
      const text = el('div', null, t.name);
      text.append(el('small', null, [t.about.replace(/([^.!?])$/, '$1.'), t.reads_only ? '' : 'May change something: always asks.'].filter(Boolean).join(' ')));
      line.append(text);
      if (t.reads_only) {
        const ask = makeSwitch(!s.free.includes(t.name), (v) => send({ type: 'mcp-free', id: s.id, tool: t.name, free: !v }));
        ask.setAttribute('aria-label', `Ask before ${t.name}`);
        const l = el('small', null, 'Ask each time');
        line.append(l, ask);
      }
      rows.append(line);
    }
  }
  if (edit && !edit.id) rows.append(form());
  else if (!edit) {
    const add = makeButton('Add a server', false, () => { state.mcpEdit = { id: '', name: '', url: '', key: '' }; state.mcp = { ...(state.mcp || { servers }), about: '', message: '' }; again(); });
    add.style.marginTop = '8px';
    rows.append(add, words('removed'));
  }
}

function makeButton(text, isAccent, onClick) {
  const btn = el('button', null, text);
  btn.style.cssText = isAccent
    ? 'border:0;background:var(--accent);color:var(--on-accent);font:inherit;font-size:13.5px;font-weight:500;padding:7px 16px;border-radius:var(--r-row);cursor:pointer;'
    : 'border:1px solid var(--w-field);background:var(--w-field);color:var(--text);font:inherit;font-size:13.5px;padding:7px 16px;border-radius:var(--r-row);cursor:pointer;';
  btn.addEventListener('click', onClick);
  return btn;
}

/** Render the settings page view inside the page panel. */
let savedScroll = 0; // where the page was scrolled (the page may be rebuilt from scratch)

let asked = ''; // what is typed in the search
let looking = false; // sections are drawn only to be searched

/** The rows of all sections that have every word of the search, those that are called so first. */
function searchSections(sections, fill) {
  const words = asked.toLowerCase().split(/\s+/).filter(Boolean);
  const found = [];
  looking = true;
  try {
    for (const sec of sections) {
      const all = el('div');
      fill(sec, all);
      let group = '';
      const rows = [];
      for (const node of all.querySelectorAll('.settings-group, .settings-row')) {
        if (node.classList.contains('settings-group')) { group = node.textContent; continue; }
        const label = node.querySelector(':scope > div > div')?.textContent || '';
        const name = `${label} ${ALSO[label] || ''}`.toLowerCase().split(/[^\p{L}\p{N}]+/u);
        const rest = `${name.join(' ')} ${sec} ${group} ${node.textContent}`.toLowerCase();
        // The word itself, its beginning, or somewhere in the text.
        const near = Math.min(...words.map((w) => (name.some((n) => n === w || n === `${w}s`) ? 2 : name.some((n) => n.startsWith(w)) ? 1 : 0)));
        if (words.every((w) => rest.includes(w))) rows.push({ node, near });
      }
      rows.sort((a, b) => b.near - a.near);
      if (rows.length) found.push({ sec, rows, near: rows[0].near });
    }
  } finally { looking = false; }
  return found.sort((a, b) => b.near - a.near);
}

/** The groups of the section as a small trail of stars: the one you are at is lit. */
function groupTrail(content, scroller) {
  const heads = [...content.querySelectorAll('.settings-group')];
  if (heads.length < 2) return null;
  const list = el('nav', 'settings-trail');
  list.setAttribute('aria-label', 'On this page');
  const items = heads.map((head) => {
    const b = el('button');
    b.append(el('i'), el('span', null, head.textContent));
    b.addEventListener('click', () => {
      const calm = document.documentElement.dataset.springs !== 'on' || document.documentElement.dataset.reduce === 'on';
      scroller.scrollTo({ top: head.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop - 64, behavior: calm || matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
    });
    return b;
  });
  list.append(...items);
  const light = () => {
    const top = scroller.getBoundingClientRect().top + 140;
    let now = 0;
    heads.forEach((h, i) => { if (h.getBoundingClientRect().top <= top) now = i; });
    if (scroller.scrollTop > 0 && scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 4) now = heads.length - 1;
    items.forEach((b, i) => { if (i === now) b.setAttribute('aria-current', 'true'); else b.removeAttribute('aria-current'); });
  };
  scroller.addEventListener('scroll', light, { passive: true });
  requestAnimationFrame(light);
  return list;
}

export function renderSettings(container, state, onUpdate) {
  // A change may have drawn the whole window anew already: this page is then no longer in it.
  if (container.childNodes.length && !container.isConnected) return;
  // Opened anew it starts without a search; drawn again it keeps the search and the place in it.
  const before = document.querySelector('.settings-find input');
  if (!before) asked = '';
  const typing = before && document.activeElement === before ? [before.selectionStart, before.selectionEnd] : null;
  // Turning a switch redraws the page: stay where you were (a new section starts at the top).
  const prevScroll = container.querySelector('.settings-content')?.scrollTop ?? savedScroll;
  container.replaceChildren();

  const settings = state.settings || DEFAULT_SETTINGS;
  const currentSection = state.settingsSection || 'Appearance';
  if (currentSection !== 'Privacy') { permissionsAsked = false; automaticAsked = false; placeTyped = ''; }

  // Left nav: left 44, top 64, width 200, gap 2
  const navBox = el('div', 'settings-nav');
  const nav = el('div');
  navBox.append(nav);

  const heading = el('div', null, 'Settings');
  heading.style.cssText = 'font-size:15px;font-weight:600;padding:0 12px 14px;color:var(--text-strong);';
  nav.append(heading);
  const plain = fixture();
  const find = el('label', 'settings-find');
  const query = el('input');
  query.type = 'search';
  query.placeholder = 'Search settings';
  query.setAttribute('aria-label', 'Search settings');
  query.value = asked;
  find.append(icon('M10.500 17a6.500 6.500 0 1 0 0-13 6.500 6.500 0 0 0 0 13zM15.500 15.500L20 20', 16), query);
  if (!plain) nav.append(find);

  // Downloads, Performance and Devices are not in the approved design, so fixture mode leaves them out.
  const sections = document.documentElement.classList.contains('fixture')
    ? SECTIONS
    : SECTIONS.flatMap((s) => (s === 'Shields' ? [s, 'Downloads', 'Performance'] : s === 'Passwords' ? [s, 'Devices'] : [s]));
  sections.forEach((sec) => {
    const item = el('button', null, plain ? sec : null);
    if (!plain) item.append(icon(SECTION_ICONS[sec]), el('span', null, sec));
    const isSelected = sec === currentSection && !asked.trim();
    if (sec === currentSection) item.setAttribute('aria-current', 'page');
    item.style.cssText = isSelected
      ? 'border:0;background:none;color:inherit;font:inherit;padding:0 12px;margin:0;cursor:pointer;height:36px;border-radius:8px;display:flex;align-items:center;font-size:14px;background:var(--w-nav-selected);color:var(--text);'
      : 'border:0;background:none;color:inherit;font:inherit;padding:0 12px;margin:0;cursor:pointer;height:36px;border-radius:8px;display:flex;align-items:center;font-size:14px;color:var(--text-muted);';

    item.addEventListener('click', () => {
      state.settingsSection = sec;
      savedScroll = 0;
      asked = '';
      query.blur();
      renderSettings(container, state, onUpdate);
    });
    nav.append(item);
  });

  // Content area: left 300, top 64, width 560 (app.css). The page scrolls as a whole, the menu stays put.
  const scroller = el('div', 'settings-content');
  const content = el('div', 'settings-column');
  scroller.append(navBox, content);
  const sameSection = lastSection === currentSection;
  if (lastSection !== null && lastSection !== currentSection) content.classList.add('section-in');
  lastSection = currentSection;

  const fill = (currentSection, content) => {
  if (currentSection === 'General') {
    const title = el('h1', null, 'General');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Search engine, startup behaviour, and downloads.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';

    // Search engine (AUDIT-38): the six Odyssey engines plus a custom one.
    rows.append(groupHead('Search'));
    rows.append(makeRow(
      'Default search engine',
      'Used when entering a search query in the Helm command bar.',
      makeSelect(SEARCH_ENGINES.map((n) => [n, n === 'Custom' ? 'Custom…' : n]), settings.searchEngine || 'DuckDuckGo', 'Default search engine', (val) => {
        settings.searchEngine = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));
    if (settings.searchEngine === 'Custom') {
      const box = el('div');
      box.style.cssText = 'display:flex;flex-direction:column;gap:8px;align-items:flex-end;';
      const ce = settings.customEngine || { name: '', url: '' };
      const nameInp = makeTextInput(ce.name || '', 'Name', false, () => {});
      const urlInp = makeTextInput(ce.url || '', 'https://example.com/search?q=%s', false, () => {});
      const note = el('div', null, '');
      note.style.cssText = 'font-size:12.5px;color:var(--text-muted);min-height:16px;';
      const commit = () => {
        const url = urlInp.value.trim();
        if (url && !validCustomEngineUrl(url)) {
          note.textContent = 'Use http or https, and put %s where the search words go.';
          return;
        }
        note.textContent = '';
        settings.customEngine = { name: nameInp.value.trim().slice(0, 40), url };
        saveSettings(settings);
      };
      nameInp.addEventListener('input', commit);
      urlInp.addEventListener('input', commit);
      box.append(nameInp, urlInp, note);
      rows.append(makeRow('Custom search', 'Put %s where the search words go.', box));
    }

    // The same list as LANGUAGES in app/shell/src/translate.rs.
    rows.append(groupHead('Translation'));
    rows.append(makeRow(
      'Translate pages to',
      'Right-click a tab and choose Translate. It happens on this computer; the page\'s text is not sent anywhere.',
      makeSelect(TRANSLATE_TO.map((n) => [n, n]), settings.translateTo || 'English', 'Translate pages to', (val) => {
        settings.translateTo = val;
        saveSettings(settings);
      })
    ));
    rows.append(makeRow(
      'Translate with',
      'Built-in is Mozilla\'s translator: fast, 57 languages. The first time, a language is downloaded from Mozilla (22 to 70 MB). Local AI is the model you chose under Odysseus.',
      makeSegmented(['Built-in', 'Local AI'], settings.translateWith || 'Built-in', (val) => {
        settings.translateWith = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));

    // Where links open (AUDIT-38)
    rows.append(groupHead('Tabs and links'));
    rows.append(makeRow(
      'Open links from History and answers',
      'Where a page or source opens when you click it.',
      makeSegmented(['New tab', 'Same tab'], settings.linkTarget || 'New tab', (val) => {
        settings.linkTarget = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));

    // Tab sleeping (AUDIT-15)
    const sleepLabel = { 5: '5 min', 10: '10 min', 30: '30 min', 0: 'Never' };
    const sleepValue = { '5 min': 5, '10 min': 10, '30 min': 30, Never: 0 };
    rows.append(makeRow(
      'Put background tabs to sleep',
      'Idle tabs free their memory. Tabs playing audio, with typed text or downloading stay awake.',
      makeSegmented(['5 min', '10 min', '30 min', 'Never'], sleepLabel[settings.sleepMinutes ?? 10] || '10 min', (val) => {
        settings.sleepMinutes = sleepValue[val];
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));

    if (!document.documentElement.classList.contains('fixture')) {
      rows.append(groupHead('Start and updates'));
      rows.append(makeRow(
        'Update extensions by themselves',
        'Asks the Chrome Web Store, with their ids. A new version starts the next time you open Constellations.',
        makeSwitch(settings.updateExtensions !== false, (val) => {
          settings.updateExtensions = val;
          saveSettings(settings);
          renderSettings(container, state, onUpdate);
        })
      ));
    }

    // On startup (now really used by the shell)
    rows.append(makeRow(
      'On startup',
      'Pick up where you left off, or start fresh.',
      makeSegmented(['Restore tabs', 'New tab'], settings.startup || 'Restore tabs', (val) => {
        settings.startup = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));
    // Not in the approved design, so fixture mode leaves it out.
    if (!document.documentElement.classList.contains('fixture')) {
      rows.append(makeRow('Window at start', 'How big Constellations opens. Normal size is as large, and where, you left it. It counts from the next start.', makeSegmented(['Maximised', 'Normal size'], settings.windowStart || 'Maximised', (val) => {
        settings.windowStart = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })));
    }

    // Downloads location
    const dlInfo = el('span', null, 'Default Downloads folder');
    dlInfo.style.cssText = 'font-size:13.5px;color:var(--text-soft);';
    rows.append(groupHead('Files'));
    rows.append(makeRow('Downloads location', 'Where files downloaded through the Helm are saved.', dlInfo));
    if (!document.documentElement.classList.contains('fixture')) backupRows(rows, state, () => renderSettings(container, state, onUpdate));

    content.append(rows);
  } else if (currentSection === 'Appearance') {
    const title = el('h1', null, 'Appearance');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Make the browser feel like yours.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';

    // "Match my system": only where the native side has offered it (Linux, not in private windows).
    // The rows that follow the system then show what is in use and can't be clicked; what you chose
    // yourself stays in `settings`.
    const shared = sharedLook(state) || {};
    const shown = shownSettings(state);
    const ownRow = (key, label, desc, control) => {
      if (!(key in shared)) return makeRow(label, desc, control);
      control.style.opacity = '.45';
      for (const b of [control, ...control.querySelectorAll('button')]) {
        if (b.tagName === 'BUTTON') { b.disabled = true; b.style.cursor = 'default'; }
      }
      return makeRow(label, 'Set by your system.', control);
    };
    if (state.systemLook && !state.private) {
      const lost = settings.matchSystem && state.systemLook.missing;
      rows.append(makeRow(
        'Match my system',
        lost
          ? 'Your system\'s shared look can\'t be reached right now, so your own choices below are used.'
          : 'Use the accent, stars, shooting stars and reduced motion you chose for all your apps. Your own choices are kept and come back when you turn this off.',
        makeSwitch(settings.matchSystem === true, (val) => {
          settings.matchSystem = val;
          saveSettings(settings);
          if (onUpdate) onUpdate('matchSystem', val);
          renderSettings(container, state, onUpdate);
        })
      ));
    }

    rows.append(groupHead('Sky'));
    // 1. Stars (Off / Still / Drifting)
    rows.append(ownRow(
      'stars',
      'Stars',
      'How the sky behaves behind the browser.',
      makeSegmented(['Off', 'Still', 'Drifting'], shown.stars || 'Still', (opt) => {
        settings.stars = opt;
        saveSettings(settings);
        if (onUpdate) onUpdate('stars', opt);
        renderSettings(container, state, onUpdate);
      })
    ));

    // 2. Shooting stars (Switch)
    rows.append(ownRow(
      'shootingStars',
      'Shooting stars',
      'An occasional comet across the new tab.',
      makeSwitch(shown.shootingStars, (val) => {
        settings.shootingStars = val;
        saveSettings(settings);
        if (onUpdate) onUpdate('shootingStars', val);
        renderSettings(container, state, onUpdate);
      })
    ));

    // Sky options (AUDIT-36). Not in the approved design, so fixture mode leaves them out. Each one
    // only shows when it can do something: no stars, nothing to tune; no drifting, no speed.
    if (!document.documentElement.classList.contains('fixture') && (shown.stars || 'Still') !== 'Off') {
      const pick = (key) => (v) => {
        settings[key] = v;
        saveSettings(settings);
        if (onUpdate) onUpdate(key, v);
        renderSettings(container, state, onUpdate);
      };
      rows.append(makeRow('Star density', 'How many stars are drawn.', makeSegmented(['25%', '50%', '75%', '100%'], settings.skyDensity || '100%', pick('skyDensity'))));
      if (shown.stars === 'Drifting') {
        rows.append(makeRow('Drift speed', 'How fast the stars move.', makeSegmented(['Slow', 'Normal', 'Fast'], settings.skySpeed || 'Normal', pick('skySpeed'))));
      }
      if (shown.shootingStars) {
        rows.append(makeRow('Shooting star rate', 'How often a comet crosses.', makeSegmented(['Rare', 'Normal', 'Often'], settings.cometRate || 'Normal', pick('cometRate'))));
      }
      rows.append(makeRow('Low power', 'A still sky: no drifting, comets or cursor lines. Saves battery.', makeSwitch(settings.lowPower === true, (val) => pick('lowPower')(val))));
    }

    // Interface options (AUDIT-39). Not in the approved design, so fixture mode leaves them out.
    if (!document.documentElement.classList.contains('fixture')) {
      const set = (key) => (v) => {
        settings[key] = v;
        saveSettings(settings);
        if (onUpdate) onUpdate(key, v);
        renderSettings(container, state, onUpdate);
      };
      const group = (text) => {
        const g = el('div', null, text);
        g.classList.add('settings-group');
        return g;
      };
      rows.append(group('Interface'));
      rows.append(makeRow('Window buttons', 'The look of minimise, maximise and close: ours, or as on Windows, KDE (Breeze) or coloured circles.', makeSegmented(['Default', 'Windows', 'Breeze', 'Circles'], settings.windowButtons || 'Default', set('windowButtons'))));
      rows.append(makeRow('Address bar position', 'Over a page, touch that edge to bring it back.', makeSegmented(['Bottom', 'Bottom left', 'Bottom right', 'Top', 'Top left'], settings.helmPosition || 'Bottom', set('helmPosition'))));
      rows.append(ownRow('reduceMotion', 'Reduce motion', 'Auto follows your system setting. On makes menus fade instead of slide and keeps the sky still.', makeSegmented(['Auto', 'On', 'Off'], shown.reduceMotion || 'Auto', set('reduceMotion'))));
      rows.append(makeRow('Glass', 'The Helm, cards and menus as frosted glass. Plain while the battery is saved, or if your system asks for less transparency.', makeSegmented(['Full', 'Light', 'Off'], settings.glass || 'Light', set('glass'))));
      rows.append(makeRow('Corner roundness', 'How round cards, menus and buttons are.', makeSegmented(['Sharp', 'Default', 'Round'], settings.radius || 'Default', set('radius'))));
      rows.append(makeRow('Interface size', 'Makes everything bigger or smaller.', makeSegmented(['90%', '100%', '110%', '125%'], settings.uiScale || '100%', set('uiScale'))));
      rows.append(makeRow('Back and forward buttons', 'Show them in the Helm.', makeSwitch(settings.showNavButtons !== false, set('showNavButtons'))));
      rows.append(makeRow('Reload button', 'Show it in the Helm.', makeSwitch(settings.showReload !== false, set('showReload'))));
      rows.append(makeRow('Floating trail', 'Over a page the trail floats above it and slides away after a few seconds, so the page gets the full width. Touch the left edge to bring it back.', makeSwitch(!!settings.floatingRail, set('floatingRail'))));
      rows.append(makeRow('Guide bar', 'A thin line at the edge while the address bar and shield pill are hidden. Off keeps them hiding; touch the bottom edge or the top-right corner to bring them back.', makeSwitch(settings.showGuideBar !== false, set('showGuideBar'))));
      rows.append(group('Spaces'));
      // Q-48: what each space is called and how it looks.
      const space = editedSpace ?? state.activeSpace ?? 0;
      const looks = [0, 1, 2].map((i) => ({ accent: '', theme: '', ...settings.spaces?.[i], name: spaceName(settings, i) }));
      const setLook = (key) => (v) => {
        looks[space][key] = v;
        set('spaces')(looks);
      };
      const pickSpace = el('div');
      pickSpace.append(makeSelect(looks.map((l, i) => [i, l.name]), space, 'Space', (i) => { editedSpace = i; renderSettings(container, state, onUpdate); }));
      rows.append(makeRow('Space', 'The three dots at the bottom of the trail. Each has its own tabs and can have its own look; sign-ins, history and bookmarks are shared.', pickSpace));
      const nameInput = makeTextInput(looks[space].name, SPACE_NAMES[space], false, () => {});
      nameInput.maxLength = 20;
      nameInput.setAttribute('aria-label', 'Name of the space');
      nameInput.addEventListener('change', () => setLook('name')(nameInput.value.trim() || SPACE_NAMES[space]));
      rows.append(makeRow('Name', '', nameInput));
      const themes = [['', 'Same as the browser'], ...[DEFAULT_THEME_NAME, ...Object.keys(THEME_PRESETS)].map((n) => [n, n]),
        ...Object.entries(settings.customThemes || {}).map(([id, t]) => [id, t.name])];
      rows.append(makeRow('Colour', 'Used for the active tab, progress and focus.', makeSelect([['', 'Same as the browser'], ...Object.keys(ACCENTS).map((n) => [n, n])], looks[space].accent, 'Colour of the space', setLook('accent'))));
      rows.append(makeRow('Theme', '', makeSelect(themes, looks[space].theme, 'Theme of the space', setLook('theme'))));
      rows.append(group('Trail'));
      rows.append(makeRow('Tabs in the trail', 'Stars, or each site\'s own icon. Right-click a tab to pin it.', makeSegmented(['Stars', 'Site icons'], settings.tabIcons || 'Stars', set('tabIcons'))));
      // The shortcuts at the top of the trail (N-04). The addresses live in app/shell/src/rail.rs.
      rows.append(group('Trail shortcuts'));
      const custom = settings.railCustom || {};
      const address = (slot, label) => {
        const box = el('div');
        box.style.cssText = 'display:flex;flex-direction:column;gap:6px;align-items:flex-end;';
        const note = el('div', null, '');
        note.style.cssText = 'font-size:12.5px;color:var(--text-muted);min-height:16px;';
        const inp = makeTextInput(custom[slot] || '', 'https://example.com/', false, () => {});
        inp.setAttribute('aria-label', `${label} address`);
        inp.addEventListener('input', () => {
          const url = inp.value.trim();
          const ok = !url || /^https?:\/\/[^\s/]+\S*$/.test(url);
          note.textContent = ok ? '' : 'Start with http:// or https://.';
          if (!ok) return;
          settings.railCustom = { ...(settings.railCustom || {}), [slot]: url };
          saveSettings(settings);
        });
        box.append(inp, note);
        return box;
      };
      for (const [slot, key, label, names] of RAIL_CHOICES) {
        const chosen = settings[key] || names[0];
        rows.append(makeRow(label, '', makeSelect(names.map((n) => [n, n === 'Custom' ? 'Custom…' : n]), chosen, label, set(key))));
        if (chosen === 'Custom') rows.append(makeRow(`${label} address`, '', address(slot, label)));
      }
      rows.append(makeRow('Odysseus', 'The star in the trail\'s shortcuts.', makeSwitch(settings.railOdysseus !== false, set('railOdysseus'))));
      if (settings.railOdysseus !== false) {
        rows.append(makeRow('Odysseus address', 'Your server\'s web page. Empty: it opens the chat page.', address('odysseus', 'Odysseus')));
      }
      rows.append(group('Answers'));
      rows.append(makeRow('Answer font', 'The typeface of answers from the Helm.', makeSegmented(['Sans', 'Serif', 'Mono'], settings.answerFont || 'Sans', set('answerFont'))));
      rows.append(makeRow('Answer text size', '', makeSegmented(['Small', 'Default', 'Large'], settings.answerSize || 'Default', set('answerSize'))));
      rows.append(makeRow('Answer width', '', makeSegmented(['Narrow', 'Default', 'Wide'], settings.answerWidth || 'Default', set('answerWidth'))));
    }

    // Themes (AUDIT-35)
    // Not in the approved design, so fixture mode leaves it out.
    if (!document.documentElement.classList.contains('fixture')) for (const node of buildThemeRows({
      el, makeRow, makeButton, settings,
      save: (st) => { saveSettings(st); if (onUpdate) onUpdate('theme', st.theme); },
      rerender: () => renderSettings(container, state, onUpdate),
      restore: () => { if (onUpdate) onUpdate('restoreLook'); },
    })) rows.append(node);

    // 3. Accent (Swatches)
    const swatchesBox = el('div');
    swatchesBox.style.cssText = 'display:flex;gap:12px;';
    Object.keys(ACCENTS).forEach((accName) => {
      const swBtn = el('button');
      swBtn.setAttribute('aria-label', accName);
      const isSel = (shown.accent || 'Sea') === accName;
      const varColor = `var(${ACCENTS[accName].varName})`;
      swBtn.style.cssText = isSel
        ? `border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:22px;height:22px;border-radius:11px;background:${varColor};box-shadow:0 0 0 2px var(--panel-internal),0 0 0 4px ${varColor};`
        : `border:0;background:none;color:inherit;font:inherit;padding:0;margin:0;cursor:pointer;width:22px;height:22px;border-radius:11px;background:${varColor};`;
      swBtn.addEventListener('click', () => {
        settings.accent = accName;
        applyAccent(accName);
        saveSettings(settings);
        if (onUpdate) onUpdate('accent', accName);
        renderSettings(container, state, onUpdate);
      });
      swatchesBox.append(swBtn);
    });
    rows.append(ownRow('accent', 'Accent', settings.theme && settings.theme !== 'Default' ? 'Used for the active tab, progress and focus. A theme sets its own accent; pick Default to use these.' : 'Used for the active tab, progress and focus.', swatchesBox));

    // 4. Trail (Narrow / Wide)
    rows.append(makeRow(
      'Trail',
      'Show the tab trail wide with titles, or narrow with stars only.',
      makeSegmented(['Narrow', 'Wide'], settings.trail || 'Narrow', (opt) => {
        settings.trail = opt;
        saveSettings(settings);
        if (onUpdate) onUpdate('trail', opt);
        renderSettings(container, state, onUpdate);
      })
    ));

    // 5. Faster downloads (Select: Automatic / 1 / 4 / 16 / 32 connections)
    const selectWrap = el('div');
    selectWrap.style.cssText = 'position:relative;display:inline-block;';

    const selectBtn = el('button');
    selectBtn.setAttribute('aria-label', 'Faster downloads');
    selectBtn.style.cssText = 'border:0;background:none;color:inherit;font:inherit;margin:0;cursor:pointer;height:34px;min-width:140px;padding:0 12px;border-radius:10px;background:var(--w-field);display:flex;align-items:center;justify-content:space-between;gap:12px;font-size:13.5px;color:var(--text);';

    const connectionsLabel = (n) => (!n ? 'Automatic' : (n === 1 ? '1 connection' : `${n} connections`));
    const valSpan = el('span', null, connectionsLabel(settings.connections));
    const chevSpan = el('span');
    chevSpan.style.cssText = 'color:var(--text-muted);display:flex;';
    const chevIco = svg('svg', {
      width: 16, height: 16, viewBox: '0 0 24 24', fill: 'none',
      stroke: 'currentColor', 'stroke-width': '1.6', 'stroke-linecap': 'round',
      'stroke-linejoin': 'round', 'aria-hidden': 'true',
    });
    chevIco.append(svg('path', { d: 'M7 10l5 5 5-5' }));
    chevSpan.append(chevIco);
    selectBtn.append(valSpan, chevSpan);

    const dropdown = el('div');
    dropdown.style.cssText = 'display:none;position:absolute;right:0;top:38px;min-width:140px;border-radius:10px;background:var(--surface);box-shadow:var(--shadow-popover);padding:4px 0;z-index:20;';

    [0, 1, 4, 16, 32].forEach((conn) => {
      const opt = el('button', null, connectionsLabel(conn));
      opt.style.cssText = 'border:0;background:none;color:inherit;font:inherit;margin:0;cursor:pointer;width:100%;height:32px;padding:0 12px;display:flex;align-items:center;font-size:13px;color:var(--text);';
      opt.addEventListener('click', (e) => {
        e.stopPropagation();
        settings.connections = conn;
        valSpan.textContent = connectionsLabel(conn);
        dropdown.style.display = 'none';
        saveSettings(settings);
        if (onUpdate) onUpdate('connections', conn);
      });
      dropdown.append(opt);
    });

    selectBtn.addEventListener('click', () => {
      dropdown.style.display = dropdown.style.display === 'none' ? 'block' : 'none';
    });

    selectWrap.append(selectBtn, dropdown);
    rows.append(makeRow('Faster downloads', 'Big files are fetched over several connections when the site allows it.', selectWrap));

    // Cursor-linked stars (AUDIT-32)
    // Not in the approved design (D-024), so fixture mode leaves it out.
    if (!document.documentElement.classList.contains('fixture')) rows.append(makeRow(
      'Stars follow the cursor',
      'Nearby stars light up and link to the cursor. Only while Stars is on Drifting.',
      makeSwitch(settings.starsFollowCursor !== false, (val) => {
        settings.starsFollowCursor = val;
        saveSettings(settings);
        if (onUpdate) onUpdate('starsFollowCursor', val);
        renderSettings(container, state, onUpdate);
      })
    ));

    content.append(rows);
  } else if (currentSection === 'New tab') {
    const title = el('h1', null, 'New tab');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Customize the Constellations new tab sky.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';

    const keep = (key) => (v) => {
      settings[key] = v;
      saveSettings(settings);
      if (onUpdate) onUpdate(key, v);
      renderSettings(container, state, onUpdate);
    };
    rows.append(groupHead('Clock and greeting'));
    rows.append(makeRow('Clock and date', 'Show the time and date on a new tab.', makeSwitch(settings.showClock !== false, keep('showClock'))));
    if (settings.showClock !== false) {
      rows.append(makeRow('Clock format', '24-hour (15:30) or 12-hour (3:30 PM).', makeSegmented(['24-hour', '12-hour'], settings.clockFormat || '24-hour', keep('clockFormat'))));
    }
    rows.append(makeRow('Greeting', 'A good morning or evening line above the clock.', makeSwitch(settings.showGreeting !== false, keep('showGreeting'))));
    if (settings.showGreeting !== false) {
      const nameBox = el('input');
      nameBox.type = 'text';
      nameBox.maxLength = 30;
      nameBox.value = settings.greetingName || '';
      nameBox.placeholder = 'Your name';
      nameBox.setAttribute('aria-label', 'Your name');
      nameBox.style.cssText = 'width:200px;height:34px;border-radius:10px;border:1px solid var(--w-field);background:var(--w-field);color:var(--text);font:inherit;font-size:13.5px;padding:0 12px;';
      nameBox.addEventListener('change', () => {
        settings.greetingName = nameBox.value.replace(/[\u0000-\u001f]/g, '').trim().slice(0, 30);
        saveSettings(settings);
        if (onUpdate) onUpdate('greetingName', settings.greetingName);
      });
      rows.append(makeRow('Your name', 'Added to the greeting. Stays on this computer.', nameBox));
    }
    rows.append(makeRow('Tab trail hint', 'The short note about open tabs drawn as stars.', makeSwitch(settings.showTrailHint !== false, keep('showTrailHint'))));

    // Wallpaper: one image of your own, on the new tab only.
    const wp = state.wallpaper || {};
    const file = el('input');
    file.type = 'file';
    file.accept = 'image/png,image/jpeg,image/webp';
    file.style.display = 'none';
    file.setAttribute('aria-label', 'Wallpaper file');
    file.addEventListener('change', () => {
      const f = file.files && file.files[0];
      if (!f) return;
      const bad = (m) => { state.wallpaper = { ...wp, error: m }; renderSettings(container, state, onUpdate); };
      if (!/^image\/(png|jpeg|webp)$/.test(f.type)) { bad('Use a PNG, JPEG or WebP image.'); return; }
      if (f.size > 4 * 1024 * 1024) { bad('That image is too big (4 MB at most).'); return; }
      const reader = new FileReader();
      reader.onload = () => window.odysseyBridge?.(JSON.stringify({ type: 'set-wallpaper', data: String(reader.result) }));
      reader.onerror = () => bad("Couldn't read that file.");
      reader.readAsDataURL(f);
    });
    const wpBox = el('div');
    wpBox.style.cssText = 'display:flex;gap:10px;align-items:center;';
    wpBox.append(file, makeButton(wp.has ? 'Change image' : 'Choose image', false, () => file.click()));
    if (wp.has) wpBox.append(makeButton('Remove', false, () => window.odysseyBridge?.(JSON.stringify({ type: 'clear-wallpaper' }))));
    const wpRow = makeRow('Wallpaper', 'Your own picture behind the new tab (PNG, JPEG or WebP, up to 4 MB). Only the new tab uses it.', wpBox);
    if (wp.error) {
      const e = el('div', 'wallpaper-error', wp.error);
      e.style.cssText = 'font-size:13px;margin-top:6px;color:var(--text-soft);';
      wpRow.firstChild.append(e);
    }
    rows.append(groupHead('Wallpaper'));
    rows.append(wpRow);
    if (wp.has) {
      rows.append(makeRow('Dim', 'Darkens the picture so text stays easy to read.', makeSegmented(['0%', '20%', '40%', '60%', '80%'], settings.wallpaperDim || '40%', keep('wallpaperDim'))));
      rows.append(makeRow('Blur', 'Softens the picture.', makeSegmented(['Off', 'Light', 'Medium', 'Strong'], settings.wallpaperBlur || 'Off', keep('wallpaperBlur'))));
    }

    content.append(rows);
  } else if (currentSection === 'Downloads') {
    const title = el('h1', null, 'Downloads');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'What happens to the files you download.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);
    const keep = (key) => (v) => {
      settings[key] = v;
      saveSettings(settings);
      if (onUpdate) onUpdate(key, v);
      renderSettings(container, state, onUpdate);
    };
    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';
    const send = (msg) => window.odysseyBridge?.(JSON.stringify(msg));
    const folderBox = el('div');
    folderBox.style.cssText = 'display:flex;gap:14px;flex:none;';
    const link = (label, run, strong) => {
      const b = el('button', null, label);
      b.style.cssText = `border:0;background:none;font:inherit;font-size:13.5px;padding:6px 2px;cursor:pointer;color:var(${strong ? '--accent' : '--text-soft'});`;
      b.addEventListener('click', run);
      return b;
    };
    if (settings.downloadFolder) folderBox.append(link('Use the usual one', () => send({ type: 'download-folder', usual: true })));
    folderBox.append(link('Change', () => send({ type: 'download-folder', usual: false }), true));
    rows.append(groupHead('Where files go'));
    rows.append(makeRow('Folder', state.downloadsFolder || 'The usual folder for downloads.', folderBox));
    rows.append(makeRow('Ask where to save each file', 'The system asks for the place and the name before every download.', makeSwitch(settings.askWhereToSave === true, keep('askWhereToSave'))));
    rows.append(makeRow('Sort into folders', 'Pictures, Videos, Music, Documents, Archives and Programs, each in a folder of its own.', makeSwitch(settings.sortDownloads === true, keep('sortDownloads'))));
    const speeds = [['0', 'No limit'], ['256', '256 KB/s'], ['512', '512 KB/s'], ['1024', '1 MB/s'], ['2048', '2 MB/s'], ['5120', '5 MB/s'], ['10240', '10 MB/s'], ['25600', '25 MB/s']];
    rows.append(groupHead('Speed'));
    rows.append(makeRow('Speed limit', 'For files over 8 MB, all of them together, so that the rest of your connection stays free.', makeSelect(speeds, String(settings.downloadLimit || 0), 'Speed limit', (v) => keep('downloadLimit')(Number(v)))));
    rows.append(makeRow('At the same time', 'More files over 8 MB than this wait for their turn.', makeSelect([['0', 'All'], ['1', '1 file'], ['2', '2 files'], ['3', '3 files'], ['5', '5 files']], String(settings.downloadsAtOnce || 0), 'At the same time', (v) => keep('downloadsAtOnce')(Number(v)))));
    rows.append(makeRow(
      'Save WebP pictures as JPG',
      'WebP and AVIF pictures become a JPG that opens everywhere, or a PNG when they are see-through. Moving ones stay as they are.',
      makeSwitch(settings.webpToJpg !== false, keep('webpToJpg'))
    ));
    content.append(rows);
  } else if (currentSection === 'Performance') {
    const title = el('h1', null, 'Performance');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Battery, memory and processor limits.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const now = state.performance;
    if (!now || now.memory_mb == null || Date.now() - now.at > 5000) {
      if (!looking) window.odysseyBridge?.(JSON.stringify({ type: 'query-performance' }));
    }
    const pick = (key) => (v) => {
      settings[key] = v;
      saveSettings(settings);
      renderSettings(container, state, onUpdate);
    };
    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';
    rows.append(groupHead('Power'));
    rows.append(makeRow(
      'Battery saver',
      'A still sky, and background tabs sleep after 5 minutes (unless they never sleep).',
      makeSegmented(['Off', 'On battery', 'Always'], settings.batterySaver || 'On battery', pick('batterySaver'))
    ));
    rows.append(groupHead('Limits'));
    rows.append(makeRow(
      'Memory limit',
      'Over this, the tabs you used longest ago go to sleep, one at a time. Pinned tabs, tabs with sound or typed text stay awake, so it can still go higher.',
      makeSelect([['0', 'No limit'], ['1024', '1 GB'], ['2048', '2 GB'], ['4096', '4 GB'], ['8192', '8 GB']], String(settings.memoryLimit || 0), 'Memory limit', (v) => pick('memoryLimit')(Number(v)))
    ));
    const total = now?.cores_total || navigator.hardwareConcurrency || 4;
    const counts = [...new Set([2, 4, 6, 8, 12, settings.cpuCores || 0])].filter((n) => n > 0 && n < total).sort((a, b) => a - b);
    rows.append(makeRow(
      'Processor cores',
      'The most cores Constellations may use. Takes effect the next time you start it.',
      makeSelect([['0', `All ${total}`], ...counts.map((n) => [String(n), `${n} cores`])], String(settings.cpuCores || 0), 'Processor cores', (v) => pick('cpuCores')(Number(v)))
    ));
    content.append(rows);

    if (now && now.memory_mb != null) {
      const used = now.memory_mb >= 1024 ? `${(now.memory_mb / 1024).toFixed(1)} GB` : `${now.memory_mb} MB`;
      const line = el('div', 'performance-now', `Right now: ${used} in ${now.processes} processes, on ${now.cores} of ${now.cores_total} cores, ${now.on_battery ? 'on battery' : 'on mains power'}${now.saving ? ', saving power' : ''}.`);
      line.style.cssText = 'margin-top:20px;font-size:13px;color:var(--text-muted);';
      content.append(line);
    }

  } else if (currentSection === 'Shields') {
    const title = el('h1', null, 'Shields');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Built-in ad and tracker protection with cosmetic filtering.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';

    rows.append(groupHead('Blocking'));
    rows.append(makeRow(
      'Ad and tracker blocking',
      'Block intrusive ads, trackers and known malicious domains.',
      makeSwitch(settings.shieldsEnabled !== false, (val) => {
        settings.shieldsEnabled = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));

    rows.append(makeRow(
      'Hide cookie notices',
      'Hides the banners that ask about cookies. It never agrees for you: where a site insists on an answer, its question stays.',
      makeSwitch(settings.hideCookieNotices !== false, (val) => {
        settings.hideCookieNotices = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));

    rows.append(groupHead('Dangerous sites and files'));
    rows.append(makeRow(
      'Warn about dangerous sites',
      'Shows a warning instead of sites reported for malware (URLhaus) or password theft (phishing-filter). Checked on this computer; no list knows every bad site.',
      makeSwitch(settings.warnDangerousSites !== false, (val) => {
        settings.warnDangerousSites = val;
        saveSettings(settings);
        renderSettings(container, state, onUpdate);
      })
    ));

    if (state.scanners) {
      const who = el('div', null, state.scanners.join(', ') || 'No scanner found');
      who.style.cssText = 'font-size:13px;color:var(--text-soft);';
      rows.append(makeRow('Virus scan of downloads', state.scanners.length
        ? 'Every finished download is scanned on this computer, and its address is checked against the list of harmful software.'
        : 'Addresses are checked against the list of harmful software. Install ClamAV to have the files themselves scanned too.', who));
    }

    const listsInfo = el('div');
    listsInfo.style.cssText = 'font-size:13px;color:var(--text-soft);';
    listsInfo.textContent = 'uBlock Origin, EasyList, EasyPrivacy, Brave, AdGuard, Peter Lowe, URLhaus, and one for your language';
    listsInfo.style.maxWidth = '240px';
    rows.append(makeRow('Filter lists', 'Downloaded to this computer and refreshed by themselves, with uBlock’s page scripts. No blocker catches everything.', listsInfo));

    content.append(rows);
  } else if (currentSection === 'Odysseus') {
    // P7-02 AI Settings
    const title = el('h1', null, 'AI & Odysseus');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Optional AI assistant: local model (Ollama), cloud API key, or Odysseus.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';

    if (!state.aiEditConfig) {
      state.aiEditConfig = {
        provider: state.aiConfig?.provider || 'none',
        endpoint: state.aiConfig?.endpoint || '',
        model: state.aiConfig?.model || '',
        vision_model: state.aiConfig?.vision_model || '',
        speech_endpoint: state.aiConfig?.speech_endpoint || '',
        speech_model: state.aiConfig?.speech_model || '',
        api_key: '',
      };
    }
    const edit = state.aiEditConfig;

    // Provider segmented
    rows.append(groupHead('The model'));
    rows.append(makeRow(
      'Provider',
      'Choose where questions are answered. None by default; browser works fully offline.',
      makeSegmented(['none', 'local', 'cloud', 'odysseus'], edit.provider, (p) => {
        edit.provider = p;
        if (p === 'local' && !edit.endpoint) edit.endpoint = 'http://127.0.0.1:11434';
        if (p === 'local' && !edit.model) edit.model = 'llama3';
        if (p === 'cloud' && !edit.endpoint) edit.endpoint = 'https://api.openai.com/v1';
        if (p === 'cloud' && !edit.model) edit.model = 'gpt-4o-mini';
        renderSettings(container, state, onUpdate);
      })
    ));

    if (edit.provider !== 'none') {
      // Endpoint
      rows.append(makeRow(
        'Endpoint address',
        edit.provider === 'local'
          ? 'Local Ollama/LM Studio base URL (e.g. http://127.0.0.1:11434)'
          : (edit.provider === 'odysseus' ? 'Odysseus server address' : 'API base URL'),
        makeTextInput(edit.endpoint, 'http://...', false, (v) => { edit.endpoint = v; })
      ));

      // Model
      rows.append(makeRow(
        'Model name',
        'The name the provider uses for it, such as gpt-4o-mini or llama3. Test connection suggests one when it doesn’t fit.',
        makeTextInput(edit.model, 'Model name', false, (v) => { edit.model = v; })
      ));

      // Voice input: a speech-to-text server (OpenAI-style) for the microphone button in the chat.
      rows.append(groupHead('Voice and pictures'));
      rows.append(makeRow(
        'Speech-to-text server (optional)',
        'For the microphone in the chat. The address of a server with an OpenAI-style /audio/transcriptions endpoint, for example a local Whisper server (http://127.0.0.1:8000/v1). Leave empty to use your OpenAI key.',
        makeTextInput(edit.speech_endpoint || '', 'http://127.0.0.1:8000/v1', false, (v) => { edit.speech_endpoint = v; })
      ));
      rows.append(makeRow(
        'Speech model',
        'The model name the speech server uses (default whisper-1).',
        makeTextInput(edit.speech_model || '', 'whisper-1', false, (v) => { edit.speech_model = v; })
      ));

      // Vision model: looks at screenshots of the page (the assistant's "screenshot" tool).
      rows.append(makeRow(
        'Vision model (optional)',
        'A model that can see pictures, such as qwen3-vl:4b with Ollama. When the assistant needs to look at the page it sends a screenshot to this model. Leave empty to use the model above.',
        makeTextInput(edit.vision_model || '', 'e.g. qwen3-vl:4b', false, (v) => { edit.vision_model = v; })
      ));

      // API Key / Token
      if (edit.provider === 'cloud' || edit.provider === 'odysseus') {
        const keyWrap = el('div');
        keyWrap.style.cssText = 'display:flex;flex-direction:column;gap:6px;';
        const keyInput = makeTextInput('', state.aiConfig?.has_key ? '••••••••  (Saved)' : 'Enter API key', true, (v) => {
          edit.api_key = v;
        });
        keyWrap.append(keyInput);
        if (state.aiConfig?.has_key) {
          const savedHint = el('span', null, '✓ Key saved securely in OS store');
          savedHint.style.cssText = 'font-size:12px;color:var(--accent);';
          keyWrap.append(savedHint);
        }
        rows.append(makeRow(
          edit.provider === 'odysseus' ? 'Odysseus token' : 'API Key',
          'Tied to this login. Keys never reach the UI.',
          keyWrap
        ));
      }

      // Actions row (Test connection & Save)
      const actionBox = el('div');
      actionBox.style.cssText = 'display:flex;gap:12px;align-items:center;';

      const test = () => {
        state.aiTestStatus = 'Testing connection...';
        state.aiTestResult = null;
        renderSettings(container, state, onUpdate);
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({
            type: 'ai-test-connection',
            config: {
              provider: edit.provider,
              endpoint: edit.endpoint,
              model: edit.model,
              vision_model: edit.vision_model || '',
              speech_endpoint: edit.speech_endpoint || '',
              speech_model: edit.speech_model || '',
              api_key: edit.api_key || undefined,
            },
          }));
        }
      };
      const testBtn = makeButton('Test connection', false, test);

      const saveBtn = makeButton('Save settings', true, () => {
        state.aiTestStatus = 'Saved.';
        state.aiTestResult = null;
        if (typeof window.odysseyBridge === 'function') {
          window.odysseyBridge(JSON.stringify({
            type: 'ai-save-config',
            config: {
              provider: edit.provider,
              endpoint: edit.endpoint,
              model: edit.model,
              vision_model: edit.vision_model || '',
              speech_endpoint: edit.speech_endpoint || '',
              speech_model: edit.speech_model || '',
              api_key: edit.api_key || undefined,
            },
          }));
        }
        renderSettings(container, state, onUpdate);
      });

      actionBox.append(testBtn, saveBtn);

      const statusDesc = el('div');
      statusDesc.style.cssText = 'margin-top:8px;font-size:13px;';
      if (state.aiTestResult) {
        statusDesc.textContent = state.aiTestResult.message;
        statusDesc.style.color = state.aiTestResult.ok ? 'var(--accent)' : 'var(--text-soft)';
        // The name on a provider's page is rarely the one it wants: offer those it has.
        if (state.aiTestResult.models?.length) statusDesc.append(el('div', null, 'Did you mean:'));
        (state.aiTestResult.models || []).forEach((name) => {
          const use = el('button', 'ai-model-pick', name);
          use.style.cssText = 'display:block;border:0;background:none;font:inherit;color:var(--accent);padding:4px 0;cursor:pointer;text-align:left;overflow-wrap:anywhere;';
          use.addEventListener('click', () => {
            if (edit.vision_model === edit.model) edit.vision_model = name;
            edit.model = name;
            test();
          });
          statusDesc.append(use);
        });
      } else if (state.aiTestStatus) {
        statusDesc.textContent = state.aiTestStatus;
        statusDesc.style.color = 'var(--text-muted)';
      }

      const actionsWrap = el('div');
      actionsWrap.append(actionBox, statusDesc);
      rows.append(makeRow('Verify & apply', 'Test the connection before saving.', actionsWrap));
    }

    // What the assistant may do for you (local and cloud models; Odysseus has its own tools).
    if (edit.provider === 'local' || edit.provider === 'cloud') {
      rows.append(groupHead('What it may do'));
      rows.append(makeRow(
        'Control the page',
        'Let the assistant read the tab you are on and click, type, scroll and switch tabs for you. It asks first before anything that buys, sends or deletes, and never fills in passwords or card numbers. Needs the switch above.',
        makeSwitch(settings.aiControl !== false && settings.aiTools !== false, (val) => {
          settings.aiControl = val;
          saveSettings(settings);
          if (onUpdate) onUpdate('aiControl', val);
          renderSettings(container, state, onUpdate);
        })
      ));
      rows.append(makeRow(
        'Search and open pages',
        'Let the assistant search the web, read pages and open tabs when you ask. Each step is shown in the answer. It never fills in forms or uses your passwords.',
        makeSwitch(settings.aiTools !== false, (val) => {
          settings.aiTools = val;
          saveSettings(settings);
          if (onUpdate) onUpdate('aiTools', val);
          renderSettings(container, state, onUpdate);
        })
      ));
      mcpRows(rows, state, settings, () => renderSettings(container, state, onUpdate));
    }

    content.append(rows);
  } else if (currentSection === 'Devices') {
    renderDevices(content, state, {
      el, makeRow, makeButton, makeSwitch,
      setSync: (key, on) => { settings[key] = on; saveSettings(settings); renderSettings(container, state, onUpdate); },
    }, () => renderSettings(container, state, onUpdate));
  } else if (currentSection === 'Passwords') {
    // Brave-style: switches, Add / Import / Export, the list, and the sites "Never" was chosen for.
    const title = el('h1', null, 'Passwords');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    content.append(title);

    const rows = el('div');
    rows.style.cssText = 'margin-top:20px;';
    const send = (m) => { if (typeof window.odysseyBridge === 'function') window.odysseyBridge(JSON.stringify(m)); };
    const rerender = () => renderSettings(container, state, onUpdate);

    rows.append(groupHead('Saving'));
    rows.append(makeRow('Offer to save passwords', '', makeSwitch(settings.offerSavePasswords !== false, (val) => {
      settings.offerSavePasswords = val;
      saveSettings(settings);
      rerender();
    })));
    rows.append(makeRow('Autofill passwords', '', makeSwitch(settings.autofillPasswords !== false, (val) => {
      settings.autofillPasswords = val;
      saveSettings(settings);
      rerender();
    })));

    // Add / Import / Export
    const bar = el('div');
    bar.style.cssText = 'display:flex;gap:10px;align-items:center;margin:12px 0 18px 0;flex-wrap:wrap;';
    bar.append(makeButton('Add', false, () => { pwAddOpen = !pwAddOpen; rerender(); }));

    const fileInput = el('input');
    fileInput.type = 'file';
    fileInput.accept = '.csv,text/csv';
    fileInput.style.display = 'none';
    fileInput.addEventListener('change', async () => {
      const f = fileInput.files && fileInput.files[0];
      if (!f) return;
      const text = await f.text();
      if (text.length > 240000) {
        state.vaultImport = { added: 0, skipped: 0, error: 'That file is too large to import.' };
        rerender();
        return;
      }
      send({ type: 'vault-import', csv: text });
    });
    bar.append(makeButton('Import', false, () => fileInput.click()), fileInput);
    bar.append(makeButton('Export', false, () => { pwExportConfirm = !pwExportConfirm; rerender(); }));
    if ((state.vaultEntries || []).length) {
      bar.append(makeButton('Check', false, () => { pwCheckConfirm = !pwCheckConfirm; rerender(); }));
    }
    rows.append(bar);

    if (pwCheckConfirm) {
      const box = el('div', 'password-check-ask');
      box.style.cssText = 'display:flex;align-items:center;gap:12px;flex-wrap:wrap;padding:14px 16px;border-radius:12px;background:var(--w-field);margin-bottom:16px;';
      const msg = el('div', null, 'Leaks are looked up at haveibeenpwned.com. It gets 5 characters of a scrambled copy of each password, never the password or the site.');
      msg.style.cssText = 'flex:1;min-width:220px;font-size:13.5px;line-height:1.5;color:var(--text-soft);';
      const run = (leaks) => { pwCheckConfirm = false; state.vaultCheck = { running: true }; send({ type: 'vault-check', leaks }); rerender(); };
      box.append(msg, makeButton('Without leaks', false, () => run(false)), makeButton('Check', true, () => run(true)));
      rows.append(box);
    }
    const findings = new Map();
    if (state.vaultCheck) {
      const c = state.vaultCheck;
      const now = new Map((state.vaultEntries || []).map((e) => [e.id, e.updated_at]));
      (c.findings || []).filter((f) => now.has(f.id) && now.get(f.id) === f.at).forEach((f) => findings.set(f.id, f));
      const n = findings.size;
      const line = c.running ? 'Checking' : [
        n ? `${n} of ${c.total} ${n === 1 ? 'needs' : 'need'} a new password.` : `Nothing found in ${c.total} ${c.total === 1 ? 'password' : 'passwords'}.`,
        c.problem ? `${c.problem} Leaks were not checked.` : (c.leaks ? '' : 'Leaks were not checked.'),
        c.unreadable ? `${c.unreadable} could not be read.` : '',
      ].filter(Boolean).join(' ');
      const st = el('div', 'password-check', line);
      st.setAttribute('role', 'status');
      st.style.cssText = 'font-size:13.5px;color:var(--text-soft);margin-bottom:16px;';
      rows.append(st);
    }

    if (pwExportConfirm) {
      const box = el('div');
      box.style.cssText = 'display:flex;align-items:center;gap:12px;flex-wrap:wrap;padding:14px 16px;border-radius:12px;background:var(--w-field);margin-bottom:16px;';
      const msg = el('div', null, 'The file will show every password as plain text.');
      msg.style.cssText = 'flex:1;min-width:220px;font-size:13.5px;color:var(--text-soft);';
      box.append(msg,
        makeButton('Cancel', false, () => { pwExportConfirm = false; rerender(); }),
        makeButton('Export', true, () => { pwExportConfirm = false; state.vaultExport = null; send({ type: 'vault-export' }); rerender(); }));
      rows.append(box);
    }
    if (state.vaultExport) {
      const st = el('div');
      st.style.cssText = 'display:flex;align-items:center;gap:12px;font-size:13.5px;color:var(--text-soft);margin-bottom:16px;flex-wrap:wrap;';
      st.append(el('span', null, state.vaultExport.ok ? `Saved ${state.vaultExport.path}` : state.vaultExport.message));
      if (state.vaultExport.ok) st.append(makeButton('Show in folder', false, () => send({ type: 'show-in-folder', path: state.vaultExport.path })));
      rows.append(st);
    }
    if (state.vaultAuth) {
      const st = el('div', null, state.vaultAuth.message);
      st.style.cssText = 'font-size:13.5px;color:var(--text-soft);margin-bottom:16px;';
      rows.append(st);
    }
    if (state.vaultImport) {
      const st = el('div', null, state.vaultImport.error
        ? state.vaultImport.error
        : `Imported ${state.vaultImport.added}${state.vaultImport.skipped ? `, skipped ${state.vaultImport.skipped}` : ''}`);
      st.style.cssText = 'font-size:13.5px;color:var(--text-soft);margin-bottom:16px;';
      rows.append(st);
    }

    if (pwAddOpen) {
      const addBox = el('div');
      addBox.style.cssText = 'display:flex;flex-direction:column;gap:12px;padding:16px;border-radius:12px;background:var(--w-field);margin-bottom:20px;';
      const inputsRow = el('div');
      inputsRow.style.cssText = 'display:flex;gap:10px;flex-wrap:wrap;';
      const originInp = makeTextInput('', 'Site (e.g. github.com)', false, () => {});
      const userInp = makeTextInput('', 'Username / Email', false, () => {});
      const passInp = makeTextInput('', 'Password', true, () => {});
      inputsRow.append(originInp, userInp, passInp);
      addBox.append(inputsRow, makeButton('Save', true, () => {
        const o = originInp.value.trim();
        const u = userInp.value.trim();
        const pw = passInp.value;
        if (!o || !pw) return;
        send({ type: 'vault-add', origin: o, username: u, password: pw });
        pwAddOpen = false;
      }));
      rows.append(addBox);
    }

    if (state.vaultNotice) {
      const warn = el('div', null, state.vaultNotice);
      warn.style.cssText = 'font-size:13.5px;color:var(--text-soft);background:var(--w-field);border-radius:10px;padding:12px 14px;margin-bottom:14px;line-height:1.5;';
      rows.append(warn);
    }

    (state.vaultEntries || []).forEach((e) => {
      const itemRow = el('div');
      itemRow.style.cssText = 'display:flex;align-items:center;justify-content:space-between;padding:14px 16px;border-radius:10px;background:var(--w-field);margin-bottom:8px;';
      const info = el('div');
      const orig = el('div', null, e.origin);
      orig.style.cssText = 'font-size:14.5px;font-weight:500;color:var(--text);';
      const user = el('div', null, e.username);
      user.style.cssText = 'font-size:13px;color:var(--text-muted);margin-top:2px;';
      info.append(orig, user);
      const f = findings.get(e.id);
      if (f) {
        const why = [f.leaked ? 'Known from a leak' : '', f.sites > 1 ? `Used on ${f.sites} sites` : '', f.weak ? 'Easy to guess' : ''].filter(Boolean).join('  ·  ');
        const note = el('div', 'password-finding', why);
        note.style.cssText = 'font-size:13px;color:var(--accent);margin-top:4px;';
        info.append(note);
      }
      const actions = el('div');
      actions.style.cssText = 'display:flex;gap:8px;align-items:center;';
      if (f) actions.append(makeButton('Open site', false, () => send({ type: 'open', url: /^https?:/.test(e.origin) ? e.origin : `https://${e.origin}` })));
      actions.append(
        makeButton(state.revealedPassword && state.revealedPassword.id === e.id ? 'Hide' : 'Reveal', false, () => {
          if (state.revealedPassword && state.revealedPassword.id === e.id) {
            state.revealedPassword = null;
            rerender();
          } else {
            state.vaultAuth = null;
            send({ type: 'vault-reveal', id: e.id }); // Rust checks it's you before decrypting anything
          }
        }),
        makeButton('Delete', false, () => send({ type: 'vault-delete', id: e.id })),
      );
      itemRow.append(info, actions);
      if (state.revealedPassword && state.revealedPassword.id === e.id) {
        const passRow = el('div', null, state.revealedPassword.password);
        passRow.style.cssText = 'font-size:13.5px;color:var(--accent);font-family:monospace;margin-top:8px;padding-top:8px;border-top:1px solid var(--w-field);';
        itemRow.style.flexDirection = 'column';
        itemRow.style.alignItems = 'stretch';
        itemRow.append(passRow);
      }
      rows.append(itemRow);
    });

    if ((state.vaultNever || []).length) {
      const h = el('div', null, 'Never saved');
      h.classList.add('settings-group');
      rows.append(h);
      state.vaultNever.forEach((host) => {
        const r = el('div');
        r.style.cssText = 'display:flex;align-items:center;justify-content:space-between;padding:10px 16px;border-radius:10px;background:var(--w-field);margin-bottom:8px;font-size:14px;color:var(--text);';
        r.append(el('span', null, host), makeButton('Remove', false, () => send({ type: 'vault-remove-never', host })));
        rows.append(r);
      });
    }

    content.append(rows);
  } else if (currentSection === 'Privacy') {
    const title = el('h1', null, 'Privacy');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    content.append(title);

    const rows = el('div');
    rows.style.cssText = 'margin-top:20px;';
    const rerender = () => renderSettings(container, state, onUpdate);
    const toggle = (key, on) => (val) => {
      settings[key] = val;
      saveSettings(settings);
      rerender();
    };

    rows.append(groupHead('What websites learn'));
    rows.append(makeRow(
      'Global Privacy Control',
      'Tell websites not to sell or share your data (sent with every web request).',
      makeSwitch(settings.globalPrivacyControl !== false, toggle('globalPrivacyControl'))
    ));

    // Added after the approved design (Q-01), so fixture mode leaves them out.
    if (!document.documentElement.classList.contains('fixture')) {
      rows.append(makeRow(
        'Clean links',
        'Remove the parts of an address that only follow you between websites.',
        makeSwitch(settings.cleanLinks !== false, toggle('cleanLinks'))
      ));
      rows.append(makeRow(
        'Secure connections only',
        'Use https everywhere and ask before opening a page without it.',
        makeSwitch(!!settings.httpsOnly, toggle('httpsOnly'))
      ));
      rows.append(makeRow(
        'Block third-party cookies',
        'Websites inside other websites can\'t recognise you. Some sign-ins may stop working.',
        makeSwitch(!!settings.blockThirdPartyCookies, toggle('blockThirdPartyCookies'))
      ));
      rows.append(makeRow(
        'Fingerprint protection',
        'Harder for websites to recognise this computer by how it draws and sounds. Some may ask more often whether you\'re human.',
        makeSwitch(!!settings.fingerprintProtection, toggle('fingerprintProtection'))
      ));
      rows.append(makeRow(
        'Hide local address in calls',
        'Video calls only use the address websites already see.',
        makeSwitch(!!settings.hideLocalAddress, toggle('hideLocalAddress'))
      ));
      const dns = {
        Automatic: 'Encrypted when your network\'s own service supports it.',
        Off: 'Not encrypted: your network can read the names of the websites you visit.',
      };
      rows.append(groupHead('Connections'));
      rows.append(makeRow(
        'Website look-ups',
        dns[settings.secureDns] || `Always encrypted, through ${settings.secureDns}. If it can't be reached, websites won't open.`,
        makeSelect(['Automatic', 'Cloudflare', 'Quad9', 'Mullvad', 'Off'].map((v) => [v, v]), settings.secureDns || 'Automatic', 'Website look-ups', toggle('secureDns'))
      ));
    }

    const group = el('div', null, 'Clear when Constellations closes');
    group.classList.add('settings-group');
    rows.append(group);
    rows.append(makeRow(
      'Browsing history',
      'History, closed tabs, favicons and suggestions. Open tabs stay.',
      makeSwitch(!!settings.clearHistoryOnExit, toggle('clearHistoryOnExit'))
    ));
    rows.append(makeRow(
      'Cookies and site data',
      'Signs you out of websites. Saved passwords stay.',
      makeSwitch(!!settings.clearSiteDataOnExit, toggle('clearSiteDataOnExit'))
    ));

    const clearBtn = makeButton('Clear history now', false, () => {
      if (typeof window.odysseyBridge === 'function') {
        window.odysseyBridge(JSON.stringify({ type: 'clear-all-history' }));
      }
      state.privacyStatus = 'History cleared';
      rerender();
    });
    const clearRow = el('div');
    clearRow.style.cssText = 'display:flex;align-items:center;gap:14px;margin-top:18px;';
    clearRow.append(clearBtn);
    // Forgetting travels to paired devices.
    const everywhere = state.devices?.items?.length && settings.syncHistory !== false && !settings.clearHistoryOnExit;
    if (state.privacyStatus || everywhere) {
      const st = el('span', null, state.privacyStatus || 'Also on your paired devices.');
      st.style.cssText = 'font-size:13.5px;color:var(--text-soft);';
      clearRow.append(st);
    }
    rows.append(clearRow);
    const ownLinux = state.live && !state.private && /Linux/.test(navigator.userAgent);
    if (ownLinux) locationRows(rows, state, settings, () => { saveSettings(settings); rerender(); });
    if (!document.documentElement.classList.contains('fixture')) sitePermissionRows(rows, state, !ownLinux);

    // S-04: the socket for other programs is on Linux only.
    if (ownLinux) {
      const others = el('div', 'other-programs', 'Other programs on this computer');
      others.classList.add('settings-group');
      const about = el('div', null, 'Any program you run can ask for what is switched on here. Private windows are never included. '
        + 'This doesn’t stop harmful programs: whatever runs under your name can already read this browser’s files.');
      about.style.cssText = 'font-size:13px;color:var(--text-muted);margin-top:4px;line-height:1.45;';
      rows.append(others, about);
      for (const [key, label, desc] of [
        ['programsSeeTabs', 'Search open tabs', 'By title or shortened address. They can also show a tab they found.'],
        ['programsSeeHistory', 'Search browsing history', 'By title or shortened address. They can also open a page they found.'],
        ['programsSeeDownloads', 'List downloads', 'The names, where the files are and which website they came from.'],
      ]) rows.append(makeRow(label, desc, makeSwitch(settings[key] === true, toggle(key))));
    }

    // Nothing to switch: this says what the engine already does. Not in the approved design, so
    // fixture mode leaves it out.
    if (!document.documentElement.classList.contains('fixture')) {
      const note = el('p', 'privacy-pq', 'Connections to sites that support it use post-quantum key exchange (X25519MLKEM768), built into the Chromium engine. Nothing to switch on. Sites that do not support it use ordinary encryption.');
      note.style.cssText = 'margin:22px 0 0;max-width:560px;font-size:13.5px;line-height:1.5;color:var(--text-muted);';
      rows.append(note);
    }

    content.append(rows);
  } else if (currentSection === 'Shortcuts') {
    const title = el('h1', null, 'Shortcuts');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'Click Change, then press the keys you want. Esc cancels.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';
    const rerender = () => renderSettings(container, state, onUpdate);
    const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
    const list = state.shortcutList || [];
    const note = (text, bad) => {
      const n = el('div', 'shortcut-note', text);
      n.style.cssText = 'font-size:13px;margin-top:6px;color:' + (bad ? 'var(--danger, #e08a8a)' : 'var(--text-soft)') + ';';
      return n;
    };

    list.forEach((cmd) => {
      const badges = el('span');
      badges.style.cssText = 'display:inline-flex;gap:6px;align-items:center;';
      const recording = state.shortcutCapture === cmd.id;
      if (recording) {
        const k = el('kbd', null, 'Press the new keys…');
        k.style.cssText = 'padding:4px 10px;border-radius:6px;background:var(--w-field);border:1px solid var(--accent);font-size:12.5px;font-family:inherit;color:var(--text-strong);';
        badges.append(k);
      } else {
        cmd.keys.forEach((key) => {
          const k = el('kbd', null, key.replace(/\+(?=.)/g, ' + '));
          k.style.cssText = 'padding:4px 10px;border-radius:6px;background:var(--w-field);border:1px solid var(--w-field);font-size:12.5px;font-family:inherit;color:var(--text-strong);';
          badges.append(k);
        });
      }
      const controls = el('div');
      controls.style.cssText = 'display:flex;align-items:center;gap:10px;';
      controls.append(badges);
      const change = makeButton(recording ? 'Cancel' : 'Change', false, () => {
        if (recording) { cancelCapture(); return; }
        state.shortcutResult = null;
        state.shortcutCapture = cmd.id;
        state.shortcutError = null;
        captureShortcut((combo) => {
          state.shortcutCapture = null;
          if (combo === null) { rerender(); return; }
          if (combo === '?') {
            state.shortcutError = { id: cmd.id, message: "That key can't be used. Try a letter, number or F-key with Ctrl or Alt." };
            rerender();
            return;
          }
          state.shortcutAsked = cmd.id;
          send({ type: 'set-shortcut', id: cmd.id, combo });
          rerender();
        });
        rerender();
      });
      controls.append(change);
      if (cmd.custom) {
        controls.append(makeButton('Reset', false, () => {
          state.shortcutError = null;
          send({ type: 'reset-shortcuts', id: cmd.id });
        }));
      }
      const row = makeRow(cmd.label, '', controls);
      rows.append(row);
      const err = state.shortcutError && state.shortcutError.id === cmd.id ? state.shortcutError.message : '';
      const res = state.shortcutResult && !state.shortcutResult.ok && state.shortcutAsked === cmd.id ? state.shortcutResult.message : '';
      if (err || res) {
        const info = row.firstChild;
        info.append(note(err || res, true));
      }
    });

    const anyCustom = list.some((c) => c.custom);
    if (anyCustom) {
      const resetAll = el('div');
      resetAll.style.cssText = 'margin-top:18px;';
      resetAll.append(makeButton('Reset all shortcuts', false, () => {
        state.shortcutError = null;
        state.shortcutResult = null;
        send({ type: 'reset-shortcuts' });
      }));
      rows.append(resetAll);
    }
    content.append(rows);
  } else if (currentSection === 'About') {
    const title = el('h1', null, 'About Constellations');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, 'A fresh, quiet browser with tabs drawn as stars.');
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    content.append(title, sub);

    const rows = el('div');
    rows.style.cssText = 'margin-top:28px;';

    // The program says which version it is; the number here is only for the fixture pages.
    const verBadge = el('span', null, state.programVersion ? `${state.programVersion} (Beta)` : '0.3.0 (Beta)');
    verBadge.style.cssText = 'font-size:13.5px;color:var(--accent);font-weight:500;';
    rows.append(groupHead('This program'));
    rows.append(makeRow('Version', 'Constellations desktop browser for Windows & Linux.', verBadge));

    const engineBadge = el('span', null, state.engineVersion || 'CEF');
    engineBadge.style.cssText = 'font-size:13.5px;color:var(--text-soft);';
    rows.append(makeRow('Engine', 'Chromium Embedded Framework with native Rust shell.', engineBadge));

    // Updates: look, download, check the signature, install.
    const up = state.update || {};
    const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
    const upBox = el('div');
    upBox.style.cssText = 'display:flex;gap:10px;align-items:center;flex-wrap:wrap;justify-content:flex-end;';
    const upText = el('span', 'update-status');
    upText.style.cssText = 'font-size:13px;color:var(--text-soft);';
    const label = {
      checking: 'Looking for updates…',
      uptodate: 'You have the latest version.',
      available: `Version ${up.version} is available.`,
      manual: `Version ${up.version} is available.`,
      downloading: `Downloading version ${up.version}… ${Math.round((up.progress || 0) * 100)}%`,
      ready: `Version ${up.version} is ready.`,
      error: up.message || 'Something went wrong.',
    };
    if (up.state) upText.textContent = label[up.state] || '';
    if (up.state) upBox.append(upText);
    if (up.state === 'available') upBox.append(makeButton('Download and check', true, () => send({ type: 'install-update' })));
    else if (up.state === 'ready') upBox.append(makeButton('Restart and install', true, () => send({ type: 'apply-update' })));
    else if (up.state !== 'checking' && up.state !== 'downloading') upBox.append(makeButton('Check for updates', false, () => send({ type: 'check-updates' })));
    const updRow = makeRow('Updates', 'Updates are signed by us and checked before they are installed.', upBox);
    // A copy that doesn't update itself says how to (under the description: it has no room beside the button).
    const more = up.state === 'manual' ? [up.notes, 'Update it the way you installed it.'].filter(Boolean)
      : up.state === 'available' && up.notes ? [up.notes] : [];
    for (const line of more) {
      const n = el('div', 'update-notes', line);
      n.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:6px;line-height:1.45;';
      updRow.firstChild.append(n);
    }
    rows.append(updRow);
    rows.append(makeRow('Check automatically', 'Look for a new version a little after Constellations starts. Nothing about you is sent.', makeSwitch(settings.autoUpdateCheck !== false, (val) => {
      settings.autoUpdateCheck = val;
      saveSettings(settings);
      if (onUpdate) onUpdate('autoUpdateCheck', val);
      renderSettings(container, state, onUpdate);
    })));
    const urlBox = makeTextInput(settings.updateUrl || '', 'Default server', false, (v) => {
      settings.updateUrl = v.trim();
      saveSettings(settings);
      if (onUpdate) onUpdate('updateUrl', settings.updateUrl);
    });
    rows.append(makeRow('Update server', 'Leave empty for the official one. Only https addresses are used.', urlBox));

    content.append(rows);
  }

  };

  const aside = el('aside', 'settings-aside');
  const show = () => {
    content.replaceChildren();
    aside.replaceChildren();
    const words = asked.trim();
    nav.dataset.searching = words ? '1' : '0';
    for (const b of nav.querySelectorAll('button')) {
      const here = !words && b.textContent === currentSection;
      b.style.background = here ? 'var(--w-nav-selected)' : 'none';
      b.style.color = here ? 'var(--text)' : 'var(--text-muted)';
    }
    if (words) { results(words); return; }
    fill(currentSection, content);
    if (plain) return;
    const kind = { Appearance: 'page', 'New tab': 'newtab' }[currentSection];
    if (kind) aside.append(lookPreview(shownSettings(state), kind, wallpaperPicture()));
    const trail = groupTrail(content, scroller);
    if (trail) aside.append(trail);
  };
  const results = (words) => {
    const found = searchSections(sections, fill);
    const count = found.reduce((n, f) => n + f.rows.length, 0);
    const title = el('h1', null, count ? 'Found' : 'Nothing found');
    title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
    const sub = el('div', null, count ? `${count} ${count === 1 ? 'setting' : 'settings'} for “${words}”.` : `No setting has “${words}” in it. Try one word, such as “stars” or “cookies”.`);
    sub.style.cssText = 'margin-top:8px;font-size:15px;color:var(--text-muted);';
    sub.setAttribute('role', 'status');
    content.append(title, sub);
    for (const f of found) {
      const go = el('button', 'settings-group settings-found');
      go.append(icon(SECTION_ICONS[f.sec], 16), el('span', null, f.sec));
      go.title = `Open ${f.sec}`;
      go.addEventListener('click', () => { asked = ''; savedScroll = 0; state.settingsSection = f.sec; renderSettings(container, state, onUpdate); });
      content.append(go, ...f.rows.map((r) => r.node));
    }
  };
  query.addEventListener('input', () => { asked = query.value.slice(0, 80); scroller.scrollTop = 0; savedScroll = 0; show(); });
  query.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !asked) return;
    e.stopPropagation(); e.preventDefault();
    asked = ''; query.value = ''; show();
  });
  show();
  if (!plain) scroller.insertBefore(aside, content);
  if (typing) {
    const back = () => { query.focus({ preventScroll: true }); query.setSelectionRange(...typing); };
    if (container.isConnected) requestAnimationFrame(back); else queueMicrotask(() => requestAnimationFrame(back));
  }

  container.append(scroller);
  scroller.addEventListener('scroll', () => { savedScroll = scroller.scrollTop; });
  if (sameSection && prevScroll) {
    // The page may not be in the document yet: set it now and once it has been laid out
    scroller.scrollTop = prevScroll;
    requestAnimationFrame(() => { scroller.scrollTop = prevScroll; });
  }
}
