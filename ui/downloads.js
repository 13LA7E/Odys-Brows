// The Downloads page (N-09), laid out like History. Not one of the design boards.

const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};

const size = (n) => {
  if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toFixed(1)} GB`;
  if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n || 0} B`;
};

const host = (url) => {
  try { return new URL(url).host; } catch (_) { return ''; }
};

const day = (secs) => (secs ? new Date(secs * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }) : '');

const STATE_WORDS = { active: 'Downloading', paused: 'Paused', cancelled: 'Cancelled', failed: 'Did not finish', infected: 'Harmful' };

function note(item, live) {
  if (item.state === 'active' && live?.detail) return [live.detail, host(item.url)].filter(Boolean).join(' · ');
  if (item.state === 'paused') return ['Paused', `${size(item.received)} of ${size(item.size)}`, host(item.url), day(item.when)].filter(Boolean).join(' · ');
  const state = STATE_WORDS[item.state] || (item.exists ? '' : 'File moved or deleted');
  return [state, item.size > 0 ? size(item.size) : '', host(item.url), day(item.when)].filter(Boolean).join(' · ');
}

/** What a file can be turned into (Q-21); the shell decides again. */
function convertLabel(item) {
  if (!item.exists || item.state !== 'done') return '';
  if (/\.pdf$/i.test(item.name)) return 'To Word';
  return /\.(docx?|odt|rtf)$/i.test(item.name) ? 'To PDF' : '';
}

/** What our Pictures and PDF pages can work on (Q-29, Q-30); the shell decides again. */
const editable = (item) => item.exists && item.state === 'done' && /\.(jpe?g|png|webp|gif|avif|bmp|svg|pdf)$/i.test(item.name);

/** How a conversion goes, under the file's name or under the search. */
function convertLine(note, callbacks) {
  const line = el('div', 'downloads-convert');
  line.setAttribute('role', 'status');
  line.style.cssText = 'font-size:12.5px;color:var(--text-soft);margin-top:3px;display:flex;align-items:baseline;gap:8px;';
  line.append(el('span', null, note.text));
  if (note.missing) {
    const get = action('Get LibreOffice', callbacks.onOffice, true);
    get.style.fontSize = '12.5px';
    get.style.padding = '0';
    line.append(get);
  }
  return line;
}

function action(label, run, strong) {
  const b = el('button', 'downloads-action', label);
  b.style.cssText = `border:0;background:none;font:inherit;font-size:13px;padding:6px 4px;cursor:pointer;color:var(${strong ? '--accent' : '--text-soft'});flex:none;`;
  b.addEventListener('click', run);
  return b;
}

/** Shows what a running download reports on its row, without drawing the page again. */
export function updateDownloadRow(d) {
  const row = document.querySelector(`.downloads-row[data-id="${CSS.escape(String(d.id))}"]`);
  if (!row) return;
  const text = row.querySelector('.downloads-note');
  text.textContent = [d.detail, row.dataset.host].filter(Boolean).join(' · ');
  row.querySelector('.downloads-bar').style.width = `${Math.round((d.progress || 0) * 100)}%`;
  row.querySelector('.downloads-pause').textContent = d.paused ? 'Resume' : 'Pause';
}

/** The rows for the items that match the search. */
function fill(list, items, query, callbacks, convert, live) {
  const words = query.trim().toLowerCase();
  const shown = items.filter((i) => !words || `${i.name} ${i.url}`.toLowerCase().includes(words));
  list.replaceChildren();
  if (!shown.length) {
    const empty = el('div', 'downloads-empty', items.length ? 'Nothing matches.' : 'Nothing here yet.');
    empty.style.cssText = 'font-size:14px;color:var(--text-muted);padding:14px 0;';
    list.append(empty);
    return;
  }
  for (const item of shown) {
    const row = el('div', 'downloads-row');
    row.style.cssText = 'display:flex;align-items:center;gap:14px;padding:12px 0;';
    const info = el('div');
    info.style.cssText = 'flex:1;min-width:0;';
    const name = el('div', 'downloads-name', item.name);
    name.style.cssText = `font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;color:var(${item.exists ? '--text' : '--text-soft'});`;
    // The first report of a new one can still be on its way.
    const now = item.state === 'active' && item.id != null ? (live || []).find((d) => d.id === String(item.id)) || { id: String(item.id) } : null;
    const detail = el('div', 'downloads-note', note(item, now));
    detail.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:3px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
    info.append(name, detail);
    if (now) {
      row.dataset.id = now.id;
      row.dataset.host = host(item.url);
      const track = el('div');
      track.style.cssText = 'height:2px;border-radius:1px;background:var(--w-progress-track);margin-top:9px;';
      const bar = el('div', 'downloads-bar');
      bar.style.cssText = `height:2px;border-radius:1px;background:var(--accent);width:${Math.round((now.progress || 0) * 100)}%;`;
      track.append(bar);
      info.append(track);
    }
    if (convert && convert.key === item.key) info.append(convertLine(convert, callbacks));
    row.append(info);
    if (now) {
      const pause = action(now.paused ? 'Resume' : 'Pause', () => callbacks.onControl(now.id, now.paused ? 'resume' : 'pause'), true);
      pause.classList.add('downloads-pause');
      row.append(pause, action('Cancel', () => callbacks.onControl(now.id, 'cancel')));
    }
    if (item.state === 'paused') row.append(action('Resume', () => callbacks.onResume(item.key), true), action('Cancel', () => callbacks.onRemove(item.key)));
    if (item.exists && item.state === 'done') row.append(action('Open', () => callbacks.onOpen(item.path), true));
    const to = convertLabel(item);
    if (to) row.append(action(to, () => callbacks.onConvert(item.key)));
    if (editable(item)) row.append(action('Edit', () => callbacks.onEdit(item.key)));
    if (item.exists && (item.state === 'done' || item.state === 'infected')) row.append(action('Show in folder', () => callbacks.onShow(item.path)));
    const again = item.state === 'failed' || item.state === 'cancelled' || (item.state === 'done' && !item.exists);
    if (again && /^https?:/i.test(item.url)) row.append(action('Download again', () => callbacks.onRetry(item.key), true));
    if (item.state !== 'active' && item.state !== 'paused') row.append(action('Remove', () => callbacks.onRemove(item.key)));
    list.append(row);
  }
}

/** An address to download, typed or pasted. */
function addressField(callbacks) {
  const form = el('form', 'downloads-address');
  form.style.cssText = 'display:flex;align-items:center;gap:12px;margin-top:20px;';
  const field = el('input');
  field.type = 'text';
  field.placeholder = 'https://';
  field.setAttribute('aria-label', 'Address of the file');
  field.style.cssText = 'flex:1;height:46px;box-sizing:border-box;border:0;border-radius:12px;background:var(--w-field);color:var(--text);font:inherit;font-size:15px;padding:0 16px;';
  const get = action('Download', () => {}, true);
  get.type = 'submit';
  form.append(field, get);
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const typed = field.value.trim();
    const url = /^[a-z][a-z0-9+.-]*:/i.test(typed) ? typed : `https://${typed}`;
    let ok = false;
    try { ok = /^https?:$/.test(new URL(url).protocol) && !/\s/.test(typed) && !!typed; } catch (_) { /* not an address */ }
    if (!ok) { field.setAttribute('aria-invalid', 'true'); field.style.color = 'var(--text-muted)'; return; }
    callbacks.onAddress(url);
    field.value = '';
  });
  field.addEventListener('input', () => { field.removeAttribute('aria-invalid'); field.style.color = 'var(--text)'; });
  return form;
}

export function renderDownloadsPage(container, data, callbacks) {
  container.replaceChildren();
  const page = el('div', 'downloads-page');
  page.style.cssText = 'position:absolute;left:120px;top:56px;width:660px;padding-bottom:140px;';

  const head = el('div');
  head.style.cssText = 'display:flex;align-items:baseline;gap:16px;';
  const title = el('div', 'downloads-title', 'Downloads');
  title.style.cssText = 'flex:1;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
  const byAddress = action('From an address', () => {
    const open = page.querySelector('.downloads-address');
    callbacks.onAddressOpen(!open);
    if (open) { open.remove(); return; }
    head.after(addressField(callbacks));
    page.querySelector('.downloads-address input').focus();
  });
  head.append(title, byAddress, action('Convert a file', () => callbacks.onConvert(null)));
  if (data.items.some((i) => i.state !== 'active' && i.state !== 'paused')) head.append(action('Clear list', callbacks.onClear));

  const search = el('input', 'downloads-search');
  search.type = 'text';
  search.placeholder = 'Search downloads';
  search.setAttribute('aria-label', 'Search downloads');
  search.value = data.query;
  search.style.cssText = 'width:100%;height:46px;margin:20px 0 14px 0;box-sizing:border-box;border:0;border-radius:12px;background:var(--w-field);color:var(--text);font:inherit;font-size:15px;padding:0 16px;';

  const list = el('div', 'downloads-list');
  search.addEventListener('input', () => {
    callbacks.onSearch(search.value);
    fill(list, data.items, search.value, callbacks, data.convert, data.live);
  });
  fill(list, data.items, data.query, callbacks, data.convert, data.live);

  const foot = el('div', 'downloads-foot', 'Removing an entry keeps the file. A private window keeps no list.');
  foot.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:18px;';

  page.append(head);
  if (data.address) page.append(addressField(callbacks));
  page.append(search);
  if (data.convert && data.convert.key == null) page.append(convertLine(data.convert, callbacks));
  page.append(list, foot);
  container.append(page);
}
