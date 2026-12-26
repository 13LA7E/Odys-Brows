// Settings > Devices (M-03): pairing a phone, and the devices that are paired.
import { relativeTime } from './chat.js';

const NS = 'http://www.w3.org/2000/svg';

/** The code as a picture: dark on white whatever the theme, since cameras expect that. */
export function codePicture(rows) {
  const n = rows.length;
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', `-4 -4 ${n + 8} ${n + 8}`); // the empty edge belongs to the code
  s.setAttribute('width', '232');
  s.setAttribute('height', '232');
  s.setAttribute('role', 'img');
  s.setAttribute('aria-label', 'Code to scan with your phone');
  s.setAttribute('shape-rendering', 'crispEdges');
  s.style.cssText = 'display:block;border-radius:12px;background:var(--white);flex:none;';
  const p = document.createElementNS(NS, 'path');
  let d = '';
  rows.forEach((row, y) => { for (const m of row.matchAll(/1+/g)) d += `M${m.index} ${y}h${m[0].length}v1h-${m[0].length}z`; });
  p.setAttribute('d', d);
  p.setAttribute('fill', 'var(--ink-black)');
  s.append(p);
  return s;
}

let removing = null; // the device whose removal is being asked about
const unfolded = new Set(); // the lists of tabs that are open

/** `parts`: el, makeRow and makeButton of the settings page. */
export function renderDevices(content, state, parts, rerender) {
  const { el, makeRow, makeButton, makeSwitch, setSync } = parts;
  const send = (m) => window.odysseyBridge?.(JSON.stringify(m));
  const d = state.devices || { items: [], code: [], left: 0, asked: null, error: null };
  if (!state.devices) { state.devices = d; send({ type: 'list-devices' }); }

  const title = el('h1', null, 'Devices');
  title.style.cssText = 'margin:0;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
  const sub = el('div', null, 'Your phone and this computer, connected directly. Encrypted between them, with no server in between.');
  sub.style.cssText = 'margin-top:8px;font-size:15px;line-height:1.5;color:var(--text-muted);';
  content.append(title, sub);
  const rows = el('div', 'devices');
  rows.style.cssText = 'margin-top:28px;';
  content.append(rows);
  const words = (text) => {
    const w = el('div', null, text);
    w.style.cssText = 'font-size:13.5px;line-height:1.5;color:var(--text-soft);';
    return w;
  };
  if (state.private) { rows.append(words('A private window is not shared with your devices.')); return; }

  if (d.error) {
    const e = words(d.error);
    e.className = 'devices-error';
    e.setAttribute('role', 'alert');
    e.style.marginBottom = '16px';
    rows.append(e);
  }

  if (d.asked) {
    const box = el('div', 'device-asked');
    box.setAttribute('role', 'alert');
    box.style.cssText = 'display:flex;flex-direction:column;gap:14px;padding:20px;border-radius:14px;background:var(--w-field);margin-bottom:16px;';
    const q = el('div', null, `Add “${d.asked.name}”?`);
    q.style.cssText = 'font-size:16px;font-weight:600;color:var(--text-strong);';
    const foot = el('div');
    foot.style.cssText = 'display:flex;gap:10px;';
    foot.append(
      makeButton('No', false, () => send({ type: 'device-decide', number: d.asked.number, yes: false })),
      makeButton('Add', true, () => send({ type: 'device-decide', number: d.asked.number, yes: true })),
    );
    box.append(q, words('It scanned the code just now. Say no if that was not you. It gets your open tabs, your bookmarks and the history of the last 90 days, unless you switched them off.'), foot);
    rows.append(box);
  } else if (d.code.length) {
    const box = el('div', 'device-code');
    box.style.cssText = 'display:flex;gap:28px;align-items:center;padding:20px;border-radius:14px;background:var(--w-field);margin-bottom:16px;';
    const side = el('div');
    side.style.cssText = 'display:flex;flex-direction:column;gap:14px;align-items:flex-start;';
    const how = el('div', null, 'Scan this with your phone');
    how.style.cssText = 'font-size:16px;font-weight:600;color:var(--text-strong);';
    side.append(how, words('In Constellations on the phone: Settings, then Your devices. Both have to be in the same Wi‑Fi. Open tabs, bookmarks and the history of the last 90 days are then shared; you can switch each off here.'), words(`The code works once and for five minutes. If the phone can’t reach this computer, its firewall has to let port ${d.port} through.`), makeButton('Cancel', false, () => send({ type: 'device-code', on: false })));
    box.append(codePicture(d.code), side);
    rows.append(box);
    // Gone from the screen when it no longer works.
    clearTimeout(state.codeTimer);
    state.codeTimer = setTimeout(() => send({ type: 'device-code', on: false }), d.left * 1000);
  } else {
    rows.append(makeRow('Add a phone', 'Shows a code to scan with Constellations on your phone.', makeButton('Show the code', true, () => send({ type: 'device-code', on: true }))));
  }

  // Also while a phone is being added: what it gets can be chosen before.
  if (d.items.length || d.code.length || d.asked) {
    rows.append(makeRow('Open tabs', 'See what is open on your devices, and send tabs to them. Private tabs are never shared.', makeSwitch(state.settings?.syncTabs !== false, (on) => setSync('syncTabs', on))));
    rows.append(makeRow('Bookmarks', 'The same list everywhere. Deleting one counts everywhere.', makeSwitch(state.settings?.syncBookmarks !== false, (on) => setSync('syncBookmarks', on))));
    // Clearing it here on closing would clear it everywhere.
    if (state.settings?.clearHistoryOnExit) rows.append(makeRow('History', 'Not shared, because this computer clears its history when you close the browser (Settings, Privacy).', el('span')));
    else rows.append(makeRow('History', 'The last 90 days, then everything new. Forgetting a page counts everywhere.', makeSwitch(state.settings?.syncHistory !== false, (on) => setSync('syncHistory', on))));
  }
  /** The tabs that are open on a device; a click opens one here. */
  const openTabs = (key, name, at, tabs) => {
    const open = unfolded.has(key);
    const box = el('div', 'device-tabs');
    const head = el('button', null, `${tabs.length} open ${tabs.length === 1 ? 'tab' : 'tabs'} on ${name}, ${relativeTime(at)}`);
    head.setAttribute('aria-expanded', String(open));
    head.style.cssText = 'border:0;background:none;padding:6px 0;font:inherit;font-size:13.5px;color:var(--accent);cursor:pointer;';
    head.addEventListener('click', () => { if (open) unfolded.delete(key); else unfolded.add(key); rerender(); });
    box.style.cssText = 'padding:0 0 12px;';
    box.append(head);
    if (open) for (const t of tabs) {
      const b = el('button', 'device-tab');
      b.style.cssText = 'display:flex;gap:12px;align-items:baseline;width:100%;border:0;background:none;padding:8px 0;font:inherit;text-align:left;cursor:pointer;';
      const host = t.url.split('/')[2] || '';
      const n = el('span', null, t.title || t.url);
      n.style.cssText = 'font-size:14px;color:var(--text);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
      const h = el('span', null, host);
      h.style.cssText = 'font-size:13px;color:var(--text-muted);flex:none;max-width:45%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
      b.append(n, h);
      b.addEventListener('click', () => send({ type: 'open', url: t.url }));
      box.append(b);
    }
    rows.append(box);
  };

  for (const x of d.items) {
    if (removing === x.id) {
      const both = el('div');
      both.style.cssText = 'display:flex;gap:10px;';
      both.append(
        makeButton('Cancel', false, () => { removing = null; rerender(); }),
        makeButton('Remove', true, () => { removing = null; send({ type: 'device-remove', id: x.id }); }),
      );
      rows.append(makeRow(`Remove “${x.name}”?`, 'It can no longer connect. What it already has stays on it.', both));
    } else {
      rows.append(makeRow(x.name, `${x.kind === 'computer' ? 'Computer' : 'Phone'}, last connected: ${relativeTime(x.seen)}${x.waiting ? `. ${x.waiting} ${x.waiting === 1 ? 'tab is' : 'tabs are'} waiting for it` : ''}`, makeButton('Remove', false, () => { removing = x.id; rerender(); })));
    }
    if (x.tabs?.length) openTabs(x.id, x.name, x.tabs_at, x.tabs);
    // Computers that this one never meets: the phone brings their tabs along.
    (x.others || []).forEach((o, i) => { if (o.tabs.length) openTabs(`${x.id} ${i}`, o.name, o.at, o.tabs); });
  }
}
