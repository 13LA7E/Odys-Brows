// Tab groups for extension workers. Every tab of ours is a window of its own, and Chromium only
// groups tabs of a normal browser window ("Tabs can only be moved to and from normal windows"),
// so chrome.tabs.group() fails. Claude's panel sets up a group for itself first and says it
// cannot reach Claude when that fails. This keeps the groups in memory, as the extension sees
// them: tab.groupId, tabs.query({groupId}), tabs.group/ungroup and chrome.tabGroups. Nothing is
// drawn; our trail has no groups. It also tells the worker that a side panel is not a tab: ours
// is a window of its own, so Chromium names a tab as the sender, and Claude's worker refuses
// messages from a panel that has one. The same goes for everything inside the panel: claude.ai
// runs there in a frame, and Claude's worker keeps its account and abilities from a page in a tab.
// So for the worker, as in Chrome: the panel is in no list of tabs and is never the current tab,
// `runtime.getContexts` calls it SIDE_PANEL, our page windows are "normal" windows, and
// `tabs.create` gives the tab that opened (ours opens the page in a window of its own, so the one
// Chromium names is gone at once). Runs once per worker start, before the extension's own code
// (see `dtpipe::watch_workers`), and only for an extension that asks for the side panel.
(() => {
  const api = globalThis.chrome;
  if (!api || !api.runtime || globalThis.__constellationsGroups) return;
  const manifest = api.runtime.getManifest();
  if (!(manifest.permissions || []).includes('sidePanel')) return;
  const panel = manifest.side_panel && manifest.side_panel.default_path;
  const PANEL_PATHS = ['/sidepanel.html', '/side_panel.html', ...(panel ? ['/' + String(panel).replace(/^\//, '')] : [])];
  globalThis.__constellationsGroups = true;

  const isPanelUrl = (address) => {
    try {
      const u = new URL(address);
      return u.origin === `chrome-extension://${api.runtime.id}` && PANEL_PATHS.includes(u.pathname);
    } catch { return false; }
  };
  const isPanelTab = (tab) => !!tab && (isPanelUrl(tab.url) || isPanelUrl(tab.pendingUrl));
  // The panel's own page, or anything in a frame inside it.
  const isPanel = (sender) => !!(sender && sender.tab) && (isPanelUrl(sender.url) || isPanelTab(sender.tab));
  // Chrome names a frame and document only together with a tab.
  const untabbed = (sender) => {
    const { tab, frameId, documentId, documentLifecycle, ...rest } = sender;
    return rest;
  };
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
  const heard = (fn) => (message, sender, respond) => {
    const panelSender = isPanel(sender);
    const named = message && typeof message.type === 'string' ? message.type.slice(0, 40) : null;
    const type = named && (named.startsWith('CIC_') || (panelSender && !isPanelUrl(sender.url))) ? named : null;
    if (type) note(type + ' from ' + (panelSender ? 'the panel' : 'elsewhere'));
    return fn(message, panelSender ? untabbed(sender) : sender, type && typeof respond === 'function' ? answerLogged(type, respond) : respond);
  };
  const connected = (fn) => (port) => {
    if (!isPanel(port.sender)) return fn(port);
    const sender = untabbed(port.sender);
    return fn(new Proxy(port, {
      get: (target, key) => (key === 'sender' ? sender : typeof target[key] === 'function' ? target[key].bind(target) : target[key]),
    }));
  };
  // Chromium takes every extension we load for a new one and says "installed" at each start. An
  // extension the user had already (`HAD_BEFORE`, the version that ran last) hears what Chrome would
  // say: "started", or "updated" when the version is another one. Claude's opened its sign-in page
  // at every start otherwise.
  if (typeof HAD_BEFORE === 'string') {
    const atStartup = [];
    const addStartup = api.runtime.onStartup.addListener.bind(api.runtime.onStartup);
    api.runtime.onStartup.addListener = (fn) => { atStartup.push(fn); return addStartup(fn); };
    let started = false;
    wrapEvent(api.runtime.onInstalled, (fn) => (details) => {
      if (!details || details.reason !== 'install') return fn(details);
      if (HAD_BEFORE !== manifest.version) return fn({ ...details, reason: 'update', previousVersion: HAD_BEFORE });
      if (started) return undefined;
      started = true;
      for (const start of atStartup) { try { start(); } catch (e) { console.error(e); } }
      return undefined;
    });
  }
  if (!api.tabs || !api.tabGroups) return;
  wrapEvent(api.runtime.onMessage, heard);
  wrapEvent(api.runtime.onMessageExternal, heard);
  wrapEvent(api.runtime.onConnect, connected);
  wrapEvent(api.runtime.onConnectExternal, connected);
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
  for (const m of ['query', 'get', 'create']) realTabs[m] = api.tabs[m] && api.tabs[m].bind(api.tabs);
  // A new tab of ours has no address for Chromium; in Chrome an extension sees its new-tab page there.
  const seesAddresses = (manifest.permissions || []).includes('tabs');
  const mark = (tab) => {
    if (!tab || typeof tab !== 'object') return tab;
    tab.groupId = members.has(tab.id) ? members.get(tab.id) : NONE;
    if (seesAddresses && !tab.url && !tab.pendingUrl) { tab.url = 'chrome://newtab/'; tab.title = tab.title || 'New Tab'; }
    return tab;
  };

  const pages = async (info) => (await realTabs.query(info)).filter((t) => !isPanelTab(t));
  // Every page is the active tab of its own window; the one on screen was looked at last.
  const onScreen = async () => (await pages({})).reduce((a, b) => (!a || (b.lastAccessed || 0) > (a.lastAccessed || 0) ? b : a), undefined);
  const CURRENT = -2;
  api.tabs.query = call(async (info = {}) => {
    const { groupId, currentWindow, lastFocusedWindow, windowType, ...rest } = info;
    let all;
    if (currentWindow === true || lastFocusedWindow === true || rest.windowId === CURRENT) {
      const here = await onScreen();
      all = here ? await pages({ ...rest, windowId: here.windowId }) : [];
    } else {
      all = await pages(rest);
      if (currentWindow === false || lastFocusedWindow === false) {
        const here = await onScreen();
        all = all.filter((t) => !here || t.windowId !== here.windowId);
      }
    }
    if (windowType) {
      const kinds = await Promise.all(all.map((t) => windowKind(t.windowId)));
      all = all.filter((_, i) => kinds[i] === windowType);
    }
    all.forEach(mark);
    return groupId === undefined ? all : all.filter((t) => t.groupId === groupId);
  });
  api.tabs.create = call(async (options = {}) => {
    const before = new Set((await realTabs.query({})).map((t) => t.id));
    const made = await realTabs.create(options);
    const asked = options.url ? new URL(options.url, api.runtime.getURL('')).href : '';
    const wanted = /^chrome:\/\/(newtab|new-tab-page)\/?$/.test(asked) ? '' : asked;
    for (let i = 0; i < 40; i++) {
      const fresh = (await pages({})).filter((t) => !before.has(t.id) && t.id !== made.id);
      const found = fresh.find((t) => (wanted ? t.pendingUrl === wanted || t.url === wanted : !t.pendingUrl && !t.url)) || (i > 9 ? fresh[0] : undefined);
      if (found) return mark(found);
      await new Promise((r) => setTimeout(r, 50));
    }
    return mark(await realTabs.get(made.id).catch(() => made));
  });

  // Windows: ours are Chromium "popup" windows, one per page. A window the extension asked for as a
  // popup stays one.
  const popups = new Set();
  const realWindows = {};
  if (api.windows) for (const m of ['get', 'getAll', 'getCurrent', 'getLastFocused', 'create']) realWindows[m] = api.windows[m] && api.windows[m].bind(api.windows);
  const ALL_KINDS = ['normal', 'popup', 'app', 'panel', 'devtools'];
  const asNormal = (w) => {
    if (w && w.type === 'popup' && !popups.has(w.id)) w.type = 'normal';
    if (w && w.tabs) w.tabs = w.tabs.filter((t) => !isPanelTab(t)).map(mark);
    return w;
  };
  const windowKind = async (id) => (realWindows.get ? (asNormal(await realWindows.get(id, { windowTypes: ALL_KINDS }).catch(() => null)) || {}).type : 'normal');
  if (api.windows) {
    const wide = (info) => { const { windowTypes, ...rest } = info || {}; return { ...rest, windowTypes: ALL_KINDS }; };
    const current = async (info) => {
      const all = await realWindows.getAll(wide());
      const here = await onScreen();
      if (!here) return asNormal(await realWindows.getLastFocused(wide(info)));
      const w = asNormal(await realWindows.get(here.windowId, wide(info)));
      // The panel is part of the window it sits beside.
      w.focused = all.some((x) => x.focused);
      return w;
    };
    api.windows.get = call(async (id, info) => (id === CURRENT ? current(info) : asNormal(await realWindows.get(id, wide(info)))));
    api.windows.getCurrent = call(current);
    api.windows.getLastFocused = call(current);
    api.windows.getAll = call(async (info) => {
      const panels = new Set((await realTabs.query({})).filter(isPanelTab).map((t) => t.windowId));
      const all = (await realWindows.getAll(wide(info))).filter((w) => !panels.has(w.id)).map(asNormal);
      return info && info.windowTypes ? all.filter((w) => info.windowTypes.includes(w.type)) : all;
    });
    api.windows.create = call(async (options = {}) => {
      const w = await realWindows.create(options);
      if (w && options.type === 'popup') popups.add(w.id);
      return asNormal(w);
    });
  }

  // The open panel is a tab to Chromium; an extension looks for its panel among the contexts.
  if (api.runtime.getContexts) {
    const realContexts = api.runtime.getContexts.bind(api.runtime);
    api.runtime.getContexts = call(async (filter = {}) => {
      const { contextTypes, tabIds, windowIds, ...rest } = filter;
      const here = await onScreen();
      const all = (await realContexts(rest)).map((c) => (c.contextType === 'TAB' && isPanelUrl(c.documentUrl)
        ? { ...c, contextType: 'SIDE_PANEL', tabId: -1, frameId: -1, windowId: here ? here.windowId : c.windowId } : c));
      return all.filter((c) => (!contextTypes || contextTypes.includes(c.contextType)) &&
        (!tabIds || tabIds.includes(c.tabId)) && (!windowIds || windowIds.includes(c.windowId)));
    });
  }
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
