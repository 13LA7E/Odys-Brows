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

const STATE_WORDS = { active: 'Downloading', cancelled: 'Cancelled', failed: 'Did not finish', infected: 'Harmful' };

function note(item) {
  const state = STATE_WORDS[item.state] || (item.exists ? '' : 'File moved or deleted');
  return [state, item.size > 0 ? size(item.size) : '', host(item.url), day(item.when)].filter(Boolean).join(' · ');
}

/** What a file can be turned into (Q-21); the shell decides again. */
function convertLabel(item) {
  if (!item.exists || item.state !== 'done') return '';
  if (/\.pdf$/i.test(item.name)) return 'To Word';
  return /\.(docx?|odt|rtf)$/i.test(item.name) ? 'To PDF' : '';
}

/** What our Pictures page can work on (Q-29); the shell decides again. */
const editable = (item) => item.exists && item.state === 'done' && /\.(jpe?g|png|webp|gif|avif|bmp|svg)$/i.test(item.name);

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

/** The rows for the items that match the search. */
function fill(list, items, query, callbacks, convert) {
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
    const detail = el('div', 'downloads-note', note(item));
    detail.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:3px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
    info.append(name, detail);
    if (convert && convert.key === item.key) info.append(convertLine(convert, callbacks));
    row.append(info);
    if (item.exists && item.state === 'done') row.append(action('Open', () => callbacks.onOpen(item.path), true));
    const to = convertLabel(item);
    if (to) row.append(action(to, () => callbacks.onConvert(item.key)));
    if (editable(item)) row.append(action('Edit', () => callbacks.onEdit(item.key)));
    if (item.exists && (item.state === 'done' || item.state === 'infected')) row.append(action('Show in folder', () => callbacks.onShow(item.path)));
    const again = item.state === 'failed' || item.state === 'cancelled' || (item.state === 'done' && !item.exists);
    if (again && /^https?:/i.test(item.url)) row.append(action('Download again', () => callbacks.onRetry(item.key), true));
    if (item.state !== 'active') row.append(action('Remove', () => callbacks.onRemove(item.key)));
    list.append(row);
  }
}

export function renderDownloadsPage(container, data, callbacks) {
  container.replaceChildren();
  const page = el('div', 'downloads-page');
  page.style.cssText = 'position:absolute;left:120px;top:56px;width:660px;padding-bottom:140px;';

  const head = el('div');
  head.style.cssText = 'display:flex;align-items:baseline;gap:16px;';
  const title = el('div', 'downloads-title', 'Downloads');
  title.style.cssText = 'flex:1;font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';
  head.append(title, action('Convert a file', () => callbacks.onConvert(null)));
  if (data.items.some((i) => i.state !== 'active')) head.append(action('Clear list', callbacks.onClear));

  const search = el('input', 'downloads-search');
  search.type = 'text';
  search.placeholder = 'Search downloads';
  search.setAttribute('aria-label', 'Search downloads');
  search.value = data.query;
  search.style.cssText = 'width:100%;height:46px;margin:20px 0 14px 0;box-sizing:border-box;border:0;border-radius:12px;background:var(--w-field);color:var(--text);font:inherit;font-size:15px;padding:0 16px;';

  const list = el('div', 'downloads-list');
  search.addEventListener('input', () => {
    callbacks.onSearch(search.value);
    fill(list, data.items, search.value, callbacks, data.convert);
  });
  fill(list, data.items, data.query, callbacks, data.convert);

  const foot = el('div', 'downloads-foot', 'Removing an entry keeps the file. A private window keeps no list.');
  foot.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:18px;';

  page.append(head, search);
  if (data.convert && data.convert.key == null) page.append(convertLine(data.convert, callbacks));
  page.append(list, foot);
  container.append(page);
}
