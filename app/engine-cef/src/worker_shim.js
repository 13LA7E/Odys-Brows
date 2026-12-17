// Tab groups for extension workers. Every tab of ours is a window of its own, and Chromium only
// groups tabs of a normal browser window ("Tabs can only be moved to and from normal windows"),
// so chrome.tabs.group() fails. Claude's panel sets up a group for itself first and says it
// cannot reach Claude when that fails. This keeps the groups in memory, as the extension sees
// them: tab.groupId, tabs.query({groupId}), tabs.group/ungroup and chrome.tabGroups. Nothing is
// drawn; our trail has no groups. It also tells the worker that a side panel is not a tab: ours
// is a window of its own, so Chromium names a tab as the sender, and Claude's worker refuses
// messages from a panel that has one. Runs once per worker start, before the extension's own
// code (see `dtpipe::watch_workers`), and only for an extension that asks for the side panel.
(() => {
  const api = globalThis.chrome;
  if (!api || !api.tabs || !api.tabGroups || globalThis.__constellationsGroups) return;
  const manifest = api.runtime.getManifest();
  if (!(manifest.permissions || []).includes('sidePanel')) return;
  const panel = manifest.side_panel && manifest.side_panel.default_path;
  const PANEL_PATHS = ['/sidepanel.html', '/side_panel.html', ...(panel ? ['/' + String(panel).replace(/^\//, '')] : [])];
  globalThis.__constellationsGroups = true;

  const isPanel = (sender) => {
    if (!sender || !sender.tab || !sender.url) return false;
    try {
      const u = new URL(sender.url);
      return u.origin === `chrome-extension://${api.runtime.id}` && PANEL_PATHS.includes(u.pathname);
    } catch { return false; }
  };
  const untabbed = (sender) => { const { tab, ...rest } = sender; return rest; };
  const wrapEvent = (event, wrapListener) => {
    if (!event || !event.addListener) return;
    const real = event.addListener.bind(event);
    const own = new Map();
    event.addListener = (fn, ...more) => {
      const wrapped = wrapListener(fn);
      own.set(fn, wrapped);
      return real(wrapped, ...more);
    };
    if (event.removeListener) {
      const removeReal = event.removeListener.bind(event);
      event.removeListener = (fn) => { removeReal(own.get(fn) || fn); own.delete(fn); };
    }
    if (event.hasListener) {
      const hasReal = event.hasListener.bind(event);
      event.hasListener = (fn) => hasReal(own.get(fn) || fn);
    }
  };
  // What the panel asks of the worker and what it gets back goes to the debug log (type, ok and
  // the error text only, never the content), so a panel that cannot reach its worker can be
  // diagnosed from `chrome_debug.log`.
  const note = (text) => { try { console.log('[constellations] ' + text); } catch { /* nothing to do */ } };
  const answerLogged = (type, respond) => (reply) => {
    note(type + ' -> ' + (reply && typeof reply === 'object' ? JSON.stringify({ ok: reply.ok, error: reply.error }) : typeof reply));
    return respond(reply);
  };
  wrapEvent(api.runtime.onMessage, (fn) => (message, sender, respond) => {
    const panelSender = isPanel(sender);
    const type = message && typeof message.type === 'string' && message.type.startsWith('CIC_') ? message.type : null;
    if (type) note(type + ' from ' + (panelSender ? 'the panel' : 'elsewhere'));
    return fn(message, panelSender ? untabbed(sender) : sender, type && typeof respond === 'function' ? answerLogged(type, respond) : respond);
  });
  wrapEvent(api.runtime.onConnect, (fn) => (port) => {
    if (!isPanel(port.sender)) return fn(port);
    const sender = untabbed(port.sender);
    return fn(new Proxy(port, {
      get: (target, key) => (key === 'sender' ? sender : typeof target[key] === 'function' ? target[key].bind(target) : target[key]),
    }));
  });
  const NONE = -1;
  const groups = new Map(); // id -> { id, title, color, collapsed, windowId }
  const members = new Map(); // tab id -> group id
  let next = 1;
  const listeners = { onCreated: [], onUpdated: [], onRemoved: [], onMoved: [] };
  for (const name of Object.keys(listeners)) {
    const real = api.tabGroups[name];
    api.tabGroups[name] = {
      addListener: (fn) => { listeners[name].push(fn); },
      removeListener: (fn) => { listeners[name] = listeners[name].filter((f) => f !== fn); },
      hasListener: (fn) => listeners[name].includes(fn),
      hasListeners: () => listeners[name].length > 0,
      __real: real,
    };
  }
  const fire = (name, ...args) => {
    for (const fn of listeners[name].slice()) { try { fn(...args); } catch (e) { console.error(e); } }
  };
  const call = (impl) => (...args) => {
    const callback = typeof args[args.length - 1] === 'function' ? args.pop() : null;
    const run = Promise.resolve().then(() => impl(...args));
    run.catch((e) => note('a tab-group call failed: ' + String((e && e.message) || e)));
    if (!callback) return run;
    run.then((v) => callback(v), (e) => { api.runtime.lastError = { message: String(e.message || e) }; callback(); delete api.runtime.lastError; });
  };
  const copy = (g) => ({ id: g.id, title: g.title, color: g.color, collapsed: g.collapsed, windowId: g.windowId });
  const drop = (tabId) => {
    const id = members.get(tabId);
    if (id === undefined) return;
    members.delete(tabId);
    if (![...members.values()].includes(id)) {
      const g = groups.get(id);
      groups.delete(id);
      if (g) fire('onRemoved', copy(g));
    }
  };
  const tabIdsOf = (v) => (Array.isArray(v) ? v : [v]);

  const realTabs = {};
  for (const m of ['query', 'get', 'group', 'ungroup']) realTabs[m] = api.tabs[m] && api.tabs[m].bind(api.tabs);
  const mark = (tab) => { if (tab && typeof tab === 'object') tab.groupId = members.has(tab.id) ? members.get(tab.id) : NONE; return tab; };

  api.tabs.query = call(async (info = {}) => {
    const { groupId, ...rest } = info;
    const all = await realTabs.query(rest);
    all.forEach(mark);
    return groupId === undefined ? all : all.filter((t) => t.groupId === groupId);
  });
  api.tabs.get = call(async (id) => mark(await realTabs.get(id)));
  api.tabs.group = call(async (options = {}) => {
    const ids = tabIdsOf(options.tabIds);
    if (!ids.length) throw new Error('Error: No tabs specified.');
    let id = options.groupId;
    if (id === undefined) {
      const first = await realTabs.get(ids[0]);
      id = next++;
      const g = { id, title: '', color: 'grey', collapsed: false, windowId: (options.createProperties && options.createProperties.windowId) || first.windowId };
      groups.set(id, g);
      for (const t of ids) drop(t);
      groups.set(id, g);
      ids.forEach((t) => members.set(t, id));
      fire('onCreated', copy(g));
    } else {
      if (!groups.has(id)) throw new Error(`No group with id: ${id}.`);
      ids.forEach((t) => { if (members.get(t) !== id) { drop(t); members.set(t, id); } });
    }
    return id;
  });
  api.tabs.ungroup = call(async (v) => { tabIdsOf(v).forEach(drop); });
  api.tabs.onRemoved.addListener((tabId) => drop(tabId));

  const real = api.tabGroups;
  real.TAB_GROUP_ID_NONE = NONE;
  real.get = call(async (id) => {
    if (!groups.has(id)) throw new Error(`No group with id: ${id}.`);
    return copy(groups.get(id));
  });
  real.query = call(async (info = {}) => [...groups.values()].filter((g) =>
    (info.title === undefined || g.title === info.title) && (info.color === undefined || g.color === info.color) &&
    (info.collapsed === undefined || g.collapsed === info.collapsed) &&
    (info.windowId === undefined || info.windowId === -2 || g.windowId === info.windowId)).map(copy));
  real.update = call(async (id, props = {}) => {
    const g = groups.get(id);
    if (!g) throw new Error(`No group with id: ${id}.`);
    for (const k of ['title', 'color', 'collapsed']) if (props[k] !== undefined) g[k] = props[k];
    fire('onUpdated', copy(g));
    return copy(g);
  });
  real.move = call(async (id) => {
    const g = groups.get(id);
    if (!g) throw new Error(`No group with id: ${id}.`);
    return copy(g);
  });
})();
