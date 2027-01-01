// The Bookmarks page (Q-04), laid out like Downloads. Not one of the design boards.

const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};

const place = (url) => String(url).replace(/^https?:\/\//, '').replace(/^www\./, '').replace(/\/$/, '');

function action(label, run, strong) {
  const b = el('button', 'bookmarks-action', label);
  b.style.cssText = `border:0;background:none;font:inherit;font-size:13px;padding:6px 4px;cursor:pointer;color:var(${strong ? '--accent' : '--text-soft'});flex:none;`;
  b.addEventListener('click', run);
  return b;
}

function field(value, placeholder) {
  const i = el('input');
  i.type = 'text';
  i.value = value;
  i.placeholder = placeholder;
  i.setAttribute('aria-label', placeholder);
  i.style.cssText = 'flex:1;min-width:0;height:36px;box-sizing:border-box;border:0;border-radius:10px;background:var(--w-field);color:var(--text);font:inherit;font-size:14px;padding:0 12px;';
  return i;
}

/**
 * The bookmarks in a file every browser can write (Netscape format), with the name of the folder
 * each is in. The page is only taken apart, never shown: nothing in it runs or loads.
 */
export function readBookmarkFile(html) {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const out = [];
  for (const a of doc.querySelectorAll('a[href]')) {
    const url = a.getAttribute('href').trim();
    if (!/^https?:\/\//i.test(url)) continue;
    // A folder is <DT><H3>name</H3><DL>...</DL>; the toolbar's own name says nothing.
    const list = a.closest('dl');
    const head = list?.parentElement?.closest('dl') ? (list.previousElementSibling?.matches('h3') ? list.previousElementSibling : list.parentElement.querySelector(':scope > h3')) : null;
    const root = !head || head.hasAttribute('personal_toolbar_folder') || head.hasAttribute('unfiled_bookmarks_folder');
    out.push({ url, title: a.textContent.trim(), folder: root ? '' : head.textContent.trim() });
  }
  return out;
}

let editing = null; // the key of the row being changed

function rowFor(item, data, callbacks, redraw) {
  const row = el('div', 'bookmarks-row');
  row.style.cssText = 'display:flex;align-items:center;gap:14px;padding:10px 0;';
  if (editing === item.key) {
    const name = field(item.title, 'Name');
    const folder = field(item.folder, 'Folder (optional)');
    folder.style.flex = '0 1 180px';
    folder.setAttribute('list', 'bookmark-folders');
    const save = () => { editing = null; callbacks.onEdit(item.key, name.value, folder.value); redraw(); };
    const cancel = () => { editing = null; redraw(); };
    row.addEventListener('keydown', (e) => {
      if (e.isComposing) return;
      if (e.key === 'Enter' && e.target.tagName === 'INPUT') save();
      else if (e.key === 'Escape') { e.stopPropagation(); cancel(); }
    });
    row.append(name, folder, action('Save', save, true), action('Cancel', cancel));
    requestAnimationFrame(() => { if (document.contains(name) && !row.contains(document.activeElement)) name.select(); });
    return row;
  }
  const open = el('button', 'bookmarks-open');
  open.style.cssText = 'flex:1;min-width:0;border:0;background:none;padding:0;font:inherit;text-align:left;cursor:pointer;';
  const name = el('div', 'bookmarks-name', item.title || place(item.url));
  name.style.cssText = 'font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;color:var(--text);';
  const where = el('div', null, place(item.url));
  where.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:3px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
  open.append(name, where);
  open.addEventListener('click', () => callbacks.onOpen(item.url));
  row.append(open);
  if (!data.readOnly) {
    row.append(
      action('Edit', () => { editing = item.key; redraw(); }),
      action('Remove', () => callbacks.onRemove(item.key)));
  }
  return row;
}

const MOST = 400; // rows drawn at once; searching finds the others

function fill(list, data, callbacks) {
  const words = data.query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const shown = data.items.filter((i) => {
    const text = `${i.title} ${i.url} ${i.folder}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
  const redraw = () => fill(list, data, callbacks);
  list.replaceChildren();
  if (!shown.length) {
    const empty = el('div', 'bookmarks-empty', data.items.length ? 'Nothing matches.' : 'Nothing here yet. Ctrl+D keeps the page you are on.');
    empty.style.cssText = 'font-size:14px;color:var(--text-muted);padding:14px 0;';
    list.append(empty);
    return;
  }
  const folders = [...new Set(shown.map((i) => i.folder))].sort((a, b) => a.localeCompare(b)); // no folder first
  let left = MOST;
  for (const folder of folders) {
    if (left <= 0) break;
    if (folder) {
      const h = el('div', 'bookmarks-folder', folder);
      h.style.cssText = 'font-size:13px;font-weight:600;color:var(--text-soft);margin:22px 0 4px 0;';
      list.append(h);
    }
    for (const item of shown.filter((i) => i.folder === folder).slice(0, left)) {
      list.append(rowFor(item, data, callbacks, redraw));
      left -= 1;
    }
  }
  if (shown.length > MOST) {
    const more = el('div', null, `${shown.length - MOST} more. Search to find them.`);
    more.style.cssText = 'font-size:13px;color:var(--text-muted);padding:14px 0;';
    list.append(more);
  }
}

export function renderBookmarksPage(container, data, callbacks) {
  container.replaceChildren();
  const page = el('div', 'bookmarks-page');
  page.style.cssText = 'position:absolute;left:var(--page-left);top:56px;width:var(--page-w);padding-bottom:140px;';

  const title = el('div', 'bookmarks-title', 'Bookmarks');
  title.style.cssText = 'font-size:32px;font-weight:600;letter-spacing:-.5px;color:var(--text-strong);';

  const search = field(data.query, 'Search bookmarks');
  search.className = 'bookmarks-search';
  search.style.cssText += 'width:100%;height:46px;margin:20px 0 14px 0;border-radius:12px;font-size:15px;padding:0 16px;';

  const names = el('datalist');
  names.id = 'bookmark-folders';
  [...new Set(data.items.map((i) => i.folder).filter(Boolean))].forEach((f) => { const o = el('option'); o.value = f; names.append(o); });

  const list = el('div', 'bookmarks-list');
  search.addEventListener('input', () => {
    data.query = search.value;
    callbacks.onSearch(search.value);
    fill(list, data, callbacks);
  });
  fill(list, data, callbacks);

  page.append(title, search, names);
  if (data.note || data.undo) {
    const note = el('div', 'bookmarks-note');
    note.setAttribute('role', 'status');
    note.style.cssText = 'display:flex;align-items:center;gap:12px;font-size:13.5px;color:var(--text-soft);margin-bottom:6px;overflow-wrap:anywhere;';
    note.append(el('span', null, data.note?.text || 'Bookmark removed.'));
    if (data.note?.path) note.append(action('Show in folder', () => callbacks.onShow(data.note.path)));
    else if (!data.note) note.append(action('Undo', callbacks.onUndo, true));
    page.append(note);
  }
  page.append(list);

  if (data.readOnly) {
    const foot = el('div', 'bookmarks-foot', 'A private window opens bookmarks but does not change them.');
    foot.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:18px;';
    page.append(foot);
  } else {
    const head = el('div', null, 'Bring yours along');
    head.style.cssText = 'font-size:13px;font-weight:600;color:var(--text-soft);margin:30px 0 4px 0;';
    const row = el('div', 'bookmarks-import');
    row.style.cssText = 'display:flex;gap:18px;flex-wrap:wrap;';
    (data.sources || []).forEach((name) => row.append(action(`From ${name}`, () => callbacks.onImport(name), true)));
    const file = el('input');
    file.type = 'file';
    file.accept = '.html,.htm,text/html';
    file.style.display = 'none';
    file.addEventListener('change', async () => {
      const f = file.files && file.files[0];
      if (f) callbacks.onFile(f.size > 50 * 1024 * 1024 ? null : readBookmarkFile(await f.text()));
    });
    row.append(action('From a file', () => file.click()), file);
    if (data.items.length) row.append(action('Save as a file', callbacks.onExport));
    const foot = el('div', 'bookmarks-foot', 'Everything stays on this computer. The other browser keeps its own.');
    foot.style.cssText = 'font-size:12.5px;color:var(--text-muted);margin-top:8px;';
    page.append(head, row, foot);
  }
  container.append(page);
}
