// Live browser UI: connects shell chrome to engine events (P2-01+).
import { interfaceScale } from './interface.js';
import { renderShell, requestRender, revealHelm, toggleAsk, wireAskEscape, edgeHover } from './shell.js';
import { onMessage } from './bridge.js';
import { deckHears, deckHint } from './deck.js';
import { reattachChildrenOnClose } from './rail.js';
import { newsIn } from './freestars.js';
import { focusHelm } from './pagebasics.js';
import { helmFiles, helmRates, helmSuggestions, paintLoading } from './helm.js';
import { initShortcuts, setShortcutTable } from './shortcuts.js';
import { generateSky } from './sky.js';
import { setWallpaper, wallpaperVersion } from './newtab.js';
import { translateTexts } from './translator.js';
import { turnPicture } from './turnpicture.js';
import { keepStill, placeStill, stillSoon } from './still.js';
import { hearNotes, saveNotes } from './notes.js';
import { leaveDownloads, updateDownloadRow } from './downloads.js';
import { forgetPlayer, isPlaying, setAside, turnTo } from './media.js';
import { chatAbout, chatUpdate, chatFocusInput, chatAdopt, chatCaptured, chatToast, chatRedraw, chatTranscribed } from './chat.js';

/** Which tabs get your location. The sign stays for 5 seconds at least, so that a page that asks only
 * once is seen too. */
const PLACE_SHOWN_MS = 5000;
function locationUse(state, views, redraw) {
  const now = Date.now();
  const before = state.places || {};
  const places = {};
  for (const v of views) places[v] = before[v] || now;
  for (const [v, since] of Object.entries(before)) {
    if (places[v] || now - since >= PLACE_SHOWN_MS) continue;
    places[v] = since;
    setTimeout(() => {
      if (state.places[v] !== since || state.placesNow.includes(Number(v))) return;
      const { [v]: gone, ...rest } = state.places;
      state.places = rest;
      redraw();
    }, PLACE_SHOWN_MS - (now - since));
  }
  state.placesNow = views;
  state.places = places;
  if (views.includes(state.activeTab) && !before[state.activeTab]) revealHelm();
}

export async function startLive() {
  const app = document.getElementById('app');
  const winW = window.innerWidth / interfaceScale() || 1280;
  const winH = window.innerHeight / interfaceScale() || 800;
  const isPrivate = new URLSearchParams(location.search).get('private') === '1';
  if (new URLSearchParams(location.search).get('test') === '1') {
    // Only for trying things out beside one's usual browser. Pages never cover the rail, so the
    // short one can always be seen.
    for (const [cls, text] of [['test-tag', 'TEST'], ['test-badge', 'Test browser']]) {
      const label = document.createElement('div');
      label.className = cls;
      label.textContent = text;
      document.body.append(label);
    }
  }
  const sky = generateSky(isPrivate ? 'private' : 'newtab', winW, winH);

  const state = {
    private: isPrivate,
    rail: isPrivate ? 'private' : 'collapsed',
    tabs: [],
    activeTab: null,
    page: 'none',
    sky,
    live: true,
    shields: 0,
    downloads: [],
    activeSpace: 0,
    helm: { kind: 'empty' },
  };

  initShortcuts();
  // Read-only handle for automated live checks (tools/live-check); the UI page is ours alone.
  window.__uiState = state;

  // Pages that show Rust-side data ask for it when they open (AUDIT-09).
  let dataPage = '';
  const renderShellLive = () => {
    const name = state.page === 'internal' ? (state.pageName || '') : '';
    if (name !== dataPage) {
      if (dataPage === 'downloads') leaveDownloads(state);
      if (dataPage === 'notes') saveNotes();
      dataPage = name;
      if (name === 'history') {
        state.historyQuery = '';
        window.odysseyBridge?.(JSON.stringify({ type: 'query-history' }));
      } else if (name === 'extensions') {
        window.odysseyBridge?.(JSON.stringify({ type: 'get-extensions' }));
      } else if (name === 'downloads') {
        state.downloadQuery = '';
        window.odysseyBridge?.(JSON.stringify({ type: 'query-downloads' }));
      } else if (name === 'notes') {
        window.odysseyBridge?.(JSON.stringify({ type: 'query-notes' }));
      } else if (name === 'bookmarks') {
        state.bookmarkQuery = '';
        state.bookmarkNote = null;
        window.odysseyBridge?.(JSON.stringify({ type: 'query-bookmarks' }));
      } else if (name === 'chat' || name === 'ai') {
        window.odysseyBridge?.(JSON.stringify({ type: 'chat-list' }));
        if (state.chatOpenId) {
          window.odysseyBridge?.(JSON.stringify({ type: 'chat-open', id: state.chatOpenId }));
          state.chatOpenId = null;
        }
      }
    }
    turnTo(state.activeTab, name === 'downloads');
    requestRender(app, state);
  };

  // What opens over the page opens over the player too: a card, a menu, a question, the Helm once one types there.
  const overPlayer = () => state.helm?.kind === 'asking' || document.activeElement?.classList.contains('helm-input')
    || [...app.querySelectorAll('.deck, .tab-menu, .helm-suggest, .downloads-popover, .answer-card, .shields-popover, .find-bar, .permission-card')].some((e) => !e.closest('.leaving'));
  let back = 0;
  const lookOver = () => {
    if (!isPlaying()) return;
    clearTimeout(back);
    if (overPlayer()) setAside(true); else back = setTimeout(() => { if (!overPlayer()) setAside(false); }, 200);
  };
  new MutationObserver(lookOver).observe(app, { childList: true, subtree: true });
  app.addEventListener('focusin', lookOver); app.addEventListener('focusout', lookOver);

  const timeLeft = (secs) => {
    if (secs < 60) return `${Math.max(1, Math.round(secs))} s left`;
    if (secs < 3600) return `${Math.round(secs / 60)} min left`;
    return `${Math.floor(secs / 3600)} h ${Math.round((secs % 3600) / 60)} min left`;
  };

  const fmtBytes = (n) => {
    if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toFixed(1)} GB`;
    if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toFixed(n >= 100 * 1024 ** 2 ? 0 : 1)} MB`;
    if (n >= 1024) return `${Math.round(n / 1024)} KB`;
    return `${n} B`;
  };

  const onDownloadsPage = () => state.page === 'internal' && state.pageName === 'downloads';
  const applyDownload = (msg) => {
    let d = state.downloads.find((x) => x.id === String(msg.id));
    const wasActive = !!d && d.active;
    if (!d) {
      d = { id: String(msg.id), name: msg.file_name || 'Download', path: msg.path, received: 0, total: null };
      state.downloads.unshift(d);
      // A new download shows its card, except over the Downloads page, which has it already.
      if (!onDownloadsPage()) state.downloadsOpen = true;
    }
    d.name = msg.file_name || d.name;
    if (msg.path) d.path = msg.path;
    d.private = !!msg.private;
    // Our own downloader (it names a phase) begins at 0 again, whatever the engine had by then.
    if (msg.received > 0 || msg.phase) d.received = msg.received;
    if (msg.total != null) d.total = msg.total;
    d.speed = msg.speed || 0;
    d.cancellable = true;
    if (msg.complete) {
      d.active = false; d.done = true; d.failed = false; if (!d.installed) d.detail = d.private ? 'Moving to the private folder…' : 'Done';
      if (wasActive) {
        // The ring stays for a moment at 100% and pulses once.
        state.dlDoneAt = Date.now();
        setTimeout(() => { state.dlTick = Date.now(); renderShellLive(); }, 1300);
        // The card goes away by itself a few seconds after the last download finishes (the button stays).
        clearTimeout(state.dlCloseTimer);
        state.dlCloseTimer = setTimeout(() => {
          if (!state.downloads.some((x) => x.active) && state.downloadsOpen) { state.downloadsOpen = false; renderShellLive(); }
        }, 6000);
      }
    } else if (msg.cancelled) {
      d.active = false; d.done = false; d.failed = true; d.detail = 'Cancelled';
    } else if (msg.interrupted) {
      // Chromium may still resume it by itself; the next report then makes it active again.
      d.active = false; d.done = false; d.failed = true; d.kept = !!msg.kept; d.detail = msg.error || 'Did not finish';
    } else {
      d.active = true; d.done = false; d.failed = false;
      d.progress = d.total ? Math.min(1, d.received / d.total) : 0;
      // Our own downloader says what it does; the engine's does not, so the card remembers.
      if (msg.phase) d.paused = msg.phase === 'paused';
      const parts = [d.total ? `${fmtBytes(d.received)} of ${fmtBytes(d.total)}` : fmtBytes(d.received)];
      if (d.speed > 0) parts.push(`${fmtBytes(d.speed)}/s`);
      if (d.speed > 0 && d.total > d.received) parts.push(timeLeft((d.total - d.received) / d.speed));
      if (msg.connections > 1) parts.push(`${msg.connections} connections`);
      if (d.paused) d.detail = `Paused, ${parts[0]}`;
      else d.detail = msg.phase === 'waiting' ? 'Waiting for the others' : parts.join(', ');
      if (d.private) d.detail = `For the private folder, ${d.detail}`;
    }
    if (!d.active) d.paused = false;
    updateDownloadRow(d);
    if (d.note) d.detail = d.note; // what we said about it (installed, or why not) stays
    if (state.downloads.length > 20) state.downloads.length = 20;
    if (state.downloads.some((x) => x.active) && !onDownloadsPage()) state.downloadsOpen = state.downloadsOpen ?? true;
  };

  // What the assistant sends while it works: steps, answer text, sources, browser actions.
  const onAiEvent = (ev) => {
    const origin = state.aiOrigin === 'chat' ? 'chat' : 'helm';
    // A question sent straight over the bridge (no card of ours yet) still gets a card.
    if (origin === 'helm' && !state.answer && state.aiOrigin == null) {
      const provider = state.aiConfig?.provider;
      state.answer = {
        live: true, question: '', text: '', steps: [], sources: [], done: false,
        footer: provider === 'odysseus' ? 'Answered by your Odysseus server' : (provider === 'cloud' ? 'Answered by Cloud AI' : (provider === 'local' ? 'Answered by local AI' : 'AI not configured')),
      };
    }
    const target = origin === 'chat' ? state.chatStream : state.answer;
    if (!target) return;
    if (ev.type === 'delta') {
      target.text += ev.data;
    } else if (ev.type === 'step') {
      target.steps = [...(target.steps || []), ev.data];
    } else if (ev.type === 'source') {
      const title = ev.data?.title || ev.data?.url;
      if (title && !(target.sources || []).some((x) => x.url === ev.data?.url)) {
        target.sources = [...(target.sources || []), { title, url: ev.data?.url || '' }];
      }
    } else if (ev.type === 'used') {
      if (!(target.tools ||= []).includes(ev.data)) target.tools.push(ev.data);
    } else if (ev.type === 'picture') {
      (target.images ||= []).push(ev.data);
    } else if (ev.type === 'action') {
      // The assistant opens a page in a new tab through the same path as you would.
      if (ev.data?.kind === 'open' && ev.data.url) window.odysseyBridge?.(JSON.stringify({ type: 'open', url: ev.data.url }));
    } else if (ev.type === 'error') {
      target.error = String(ev.data);
      if (!target.text) target.text = `Error: ${ev.data}`;
    } else if (ev.type === 'done') {
      target.done = true;
      // A question to you is void once the assistant has finished or been stopped.
      if (state.prompts?.some((p) => p.kind === 'agent-confirm')) state.prompts = state.prompts.filter((p) => p.kind !== 'agent-confirm');
      if (origin === 'chat' && state.chat) {
        const m = { role: 'assistant', text: target.text || (target.images?.length ? '' : '(No answer)'), steps: target.steps, sources: target.sources, tools: target.tools, images: target.images, time: Math.floor(Date.now() / 1000), failed: !!target.error && target.text.startsWith('Error: ') || !target.text && !target.images?.length };
        state.chat.messages = [...state.chat.messages, m];
        state.chatStream = null;
      } else if (!target.text) {
        target.text = '(No answer)';
      }
    }
    if (origin === 'chat') chatUpdate(state); else renderShellLive();
  };

  wireAskEscape(app, state);

  const askAbout = () => window.odysseyBridge?.(JSON.stringify({ type: 'ai-about', chat: state.chat?.id || null }));
  hearNotes();
  onMessage((msg) => {
    if (!msg || typeof msg !== 'object') return;
    if (deckHears(state, msg)) {
      renderShellLive();
      deckHint(app, state);
    } else if (msg.type === 'view-opened') {
      if (!state.tabs) state.tabs = [];
      let tab = state.tabs.find((t) => t.id === msg.view);
      if (!tab) {
        tab = { id: msg.view, title: 'New tab', parent: msg.opener, url: msg.url || '', space: msg.space ?? 0 };
        state.tabs.push(tab);
      } else {
        if (msg.url) tab.url = msg.url;
        tab.space = msg.space ?? tab.space ?? 0;
        // An early url/title event may have created this tab out of order; the replay from
        // Rust defines the order, so move it to the end.
        state.tabs = state.tabs.filter((t) => t !== tab);
        state.tabs.push(tab);
        if (msg.opener != null) tab.parent = msg.opener;
      }
      state.activeTab = msg.view;
      state.shields = 0;
      const url = tab.url || msg.url || '';
      if (url && url !== 'about:blank' && !url.startsWith('constellations://')) {
        state.page = 'web';
        try {
          const u = new URL(url);
          state.helm = { kind: 'address', address: { kind: 'web', host: u.host, path: u.pathname, url: u.href } };
        } catch (_) {
          state.helm = { kind: 'address', address: { kind: 'web', host: url, path: '' } };
        }
      } else if (url && url.startsWith('constellations://')) {
        state.page = 'internal';
        const name = url.replace(/^constellations:\/\//, '').replace(/\/$/, '');
        state.pageName = name;
        state.helm = { kind: 'address', address: { kind: 'internal', name } };
      } else {
        state.page = 'none';
        state.helm = { kind: 'empty' };
      }
      renderShellLive();
    } else if (msg.type === 'view-shown') {
      state.activeTab = msg.view;
      const tab = state.tabs?.find((t) => t.id === msg.view);
      if (tab) tab.news = false;
      const url = tab?.url || '';
      if (url && url !== 'about:blank' && !url.startsWith('constellations://')) {
        state.page = 'web';
        try {
          const u = new URL(url);
          state.helm = { kind: 'address', address: { kind: 'web', host: u.host, path: u.pathname, url: u.href } };
        } catch (_) {
          state.helm = { kind: 'address', address: { kind: 'web', host: url, path: '' } };
        }
      } else if (url && url.startsWith('constellations://')) {
        state.page = 'internal';
        const name = url.replace(/^constellations:\/\//, '').replace(/\/$/, '');
        state.pageName = name;
        state.helm = { kind: 'address', address: { kind: 'internal', name } };
      } else {
        state.page = 'none';
        state.helm = { kind: 'empty' };
      }
      renderShellLive();
    } else if (msg.type === 'agent-confirm') {
      state.prompts = (state.prompts || []).filter((p) => p.kind !== 'agent-confirm');
      state.prompts.push({ kind: 'agent-confirm', view: state.activeTab, request: msg.request, text: msg.text });
      renderShellLive();
    } else if (msg.type === 'toggle-ask') {
      setAside(true); // nothing can take the keyboard under it
      revealHelm();
      toggleAsk(app, state);
    } else if (msg.type === 'download-note') {
      let d = state.downloads.find((x) => x.id === String(msg.id));
      // The note can arrive before the first progress report of its download.
      const early = !d;
      if (!d) { d = { id: String(msg.id), name: 'Extension', received: 0, total: null, active: false }; state.downloads.unshift(d); }
      d.note = msg.text; d.detail = msg.text; d.offer = !!msg.install; if (msg.closed) d.installed = true;
      if (msg.install || (!onDownloadsPage() && (early || !msg.quiet))) state.downloadsOpen = true; renderShellLive();
    } else if (msg.type === 'edge-hover') {
      edgeHover(msg.zone);
    } else if (msg.type === 'rates') {
      helmRates(msg);
    } else if (msg.type === 'files-found') {
      helmFiles(msg);
    } else if (msg.type === 'run-file') {
      state.prompts = (state.prompts || []).filter((p) => p.kind !== 'run-file');
      state.prompts.push({ kind: 'run-file', request: msg.request, name: msg.name, folder: msg.folder });
      renderShellLive();
    } else if (msg.type === 'suggestions') {
      helmSuggestions(msg.query, msg.items);
    } else if (msg.type === 'helm-focus') {
      setAside(true);
      revealHelm();
      focusHelm();
      const given = document.querySelector('.helm-input')?.value;
      // Again, in case the keyboard was not ours yet. What has been typed meanwhile must stay: selected,
      // the next letter would replace it, and with it the colon that keeps it out of the web (S-02).
      setTimeout(() => {
        const input = document.querySelector('.helm-input');
        if (!input || input.style.display === 'none' || input.value === given) focusHelm();
        else input.focus();
      }, 150);
    } else if (msg.type === 'find-in-page-prompt') {
      setAside(true);
      import('./pagebasics.js').then(({ toggleFindBar }) => {
        toggleFindBar(app, msg.view || state.activeTab);
      });
    } else if (msg.type === 'closed') {
      forgetPlayer(msg.view);
      if (state.prompts) state.prompts = state.prompts.filter((p) => p.view !== msg.view);
      if (state.tabs) {
        state.tabs = reattachChildrenOnClose(state.tabs, msg.view);
        if (state.activeTab === msg.view) {
          state.activeTab = state.tabs[state.tabs.length - 1]?.id ?? null;
          if (state.activeTab) {
            const current = state.tabs.find((t) => t.id === state.activeTab);
            if (current?.url && current.url !== 'about:blank' && !current.url.startsWith('constellations://')) {
              state.page = 'web';
              try {
                const u = new URL(current.url);
                state.helm = { kind: 'address', address: { kind: 'web', host: u.host, path: u.pathname, url: u.href } };
              } catch (_) {
                state.helm = { kind: 'address', address: { kind: 'web', host: current.url, path: '' } };
              }
            } else if (current?.url?.startsWith('constellations://')) {
              state.page = 'internal';
              try {
                const u = new URL(current.url);
                state.pageName = u.hostname;
                state.helm = { kind: 'address', address: { kind: 'internal', name: u.hostname } };
              } catch (_) {
                state.helm = { kind: 'empty' };
              }
            } else {
              state.page = 'none';
              state.helm = { kind: 'empty' };
            }
          } else {
            state.page = 'none';
            state.helm = { kind: 'empty' };
          }
        }
      }
      renderShellLive();
    } else if (msg.type === 'url') {
      if (!state.tabs) state.tabs = [];
      let tab = state.tabs.find((t) => t.id === msg.view);
      if (!tab) {
        tab = { id: msg.view, title: 'New tab' };
        state.tabs.push(tab);
      }
      if (tab.url !== msg.url && state.activeTab === msg.view) state.shields = 0;
      // A permission question belongs to the page that asked; a new page makes it stale.
      if (tab.url !== msg.url && state.prompts) {
        state.prompts = state.prompts.filter((p) => !(p.view === msg.view && (p.kind === 'permission' || p.kind === 'fill-choice')));
      }
      tab.url = msg.url;
      if (state.activeTab === msg.view || state.activeTab == null) {
        state.activeTab = msg.view;
        if (!msg.url || msg.url === 'about:blank') {
          state.page = 'none';
          state.helm = { kind: 'empty' };
        } else {
          try {
            const u = new URL(msg.url);
            if (u.protocol === 'constellations:') {
              state.page = 'internal';
              state.pageName = u.hostname;
              state.helm = { kind: 'address', address: { kind: 'internal', name: u.hostname } };
            } else {
              state.page = 'web';
              state.helm = { kind: 'address', address: { kind: 'web', host: u.host, path: u.pathname, url: u.href } };
            }
          } catch (_) {
            if (msg.url.startsWith('constellations://')) {
              state.page = 'internal';
              const name = msg.url.slice('constellations://'.length).replace(/\/$/, '');
              state.pageName = name;
              state.helm = { kind: 'address', address: { kind: 'internal', name } };
            } else {
              state.page = 'web';
              state.helm = { kind: 'address', address: { kind: 'web', host: msg.url, path: '' } };
            }
          }
        }
      }
      renderShellLive();
    } else if (msg.type === 'icon') {
      const tab = state.tabs?.find((t) => t.id === msg.view);
      if (tab) tab.icon = msg.icon || '';
      renderShellLive();
    } else if (msg.type === 'pinned') {
      const tab = state.tabs?.find((t) => t.id === msg.view);
      if (tab) {
        tab.pinned = msg.pinned;
        tab.place = msg.place ?? null;
        // Same order as the shell: pinned tabs first, otherwise as they were.
        state.tabs = [...state.tabs].sort((a, b) => (a.pinned ? 0 : 1) - (b.pinned ? 0 : 1));
      }
      renderShellLive();
    } else if (msg.type === 'app') {
      const tab = state.tabs?.find((t) => t.id === msg.view);
      if (tab) tab.app = msg.app;
      renderShellLive();
    } else if (msg.type === 'tab-sound') {
      const tab = state.tabs?.find((t) => t.id === msg.view);
      if (!tab || !!tab.playing === msg.playing) return;
      tab.playing = msg.playing;
      renderShellLive();
    } else if (msg.type === 'title') {
      if (state.tabs) {
        const tab = state.tabs.find((t) => t.id === msg.view);
        if (tab) {
          // More unread things than before, while you are elsewhere (G6).
          if (tab.id !== state.activeTab && newsIn(msg.title) > newsIn(tab.title)) tab.news = true;
          else if (!newsIn(msg.title)) tab.news = false;
          tab.title = msg.title;
        }
      }
      renderShellLive();
    } else if (msg.type === 'loading') {
      if (!msg.loading && state.activeTab === msg.view) stillSoon(state);
      if (state.activeTab === msg.view && state.helm && state.helm.kind === 'address') {
        state.isLoading = msg.loading;
        paintLoading(!!msg.loading && state.page === 'web');
        state.canGoBack = msg.can_go_back;
        state.canGoForward = msg.can_go_forward;
      }
    } else if (msg.type === 'wallpaper') {
      setWallpaper(msg.data);
      state.wallpaper = { has: !!msg.data, error: msg.error || '', rev: wallpaperVersion() };
      renderShellLive();
    } else if (msg.type === 'shortcuts') {
      setShortcutTable(msg.commands);
      state.shortcutList = msg.commands;
      renderShellLive();
    } else if (msg.type === 'shortcut-result') {
      state.shortcutResult = { ok: msg.ok, message: msg.message, at: Date.now() };
      if (state.settings) state.settings.shortcuts = msg.shortcuts;
      renderShellLive();
    } else if (msg.type === 'settings-loaded') {
      state.settings = msg.settings;
      renderShellLive();
    } else if (msg.type === 'system-look') {
      state.systemLook = { look: msg.look, missing: msg.missing };
      renderShellLive();
    } else if (msg.type === 'program-version') {
      state.programVersion = msg.version;
      state.engineVersion = msg.engine;
      renderShellLive();
    } else if (msg.type === 'downloads-go-to') {
      if (state.downloadsFolder !== msg.folder) { state.downloadsFolder = msg.folder; renderShellLive(); }
    } else if (msg.type === 'scanners') {
      state.scanners = msg.names;
    } else if (msg.type === 'space-changed') {
      state.activeSpace = msg.space;
      renderShellLive();
    } else if (msg.type === 'split-changed') {
      state.split = msg.left ? { left: msg.left, right: msg.right, at: msg.at } : null;
      renderShellLive();
    } else if (msg.type === 'side-panel') {
      state.sidePanel = msg.width ? { name: msg.name, width: msg.width } : null;
      renderShellLive();
    } else if (msg.type === 'performance') {
      const saved = !!state.savingPower;
      state.savingPower = msg.saving;
      state.performance = { ...msg, at: Date.now() };
      if (saved !== msg.saving || state.pageName === 'settings') renderShellLive();
    } else if (msg.type === 'bookmarks') {
      const before = state.bookmarks;
      state.bookmarks = msg.items;
      state.bookmarkUndo = msg.undo;
      state.bookmarksReadOnly = msg.read_only;
      if (msg.sources) state.bookmarkSources = msg.sources;
      renderShellLive();
      // Ctrl+D on a page: the star beside the address says it worked.
      if (before && before.length !== msg.items.length && state.page === 'web') revealHelm();
    } else if (msg.type === 'note-kept' || msg.type === 'note-ask') {
      const card = { kind: msg.type, view: msg.view, id: msg.id, title: msg.title, error: msg.error };
      state.prompts = [...(state.prompts || []).filter((p) => p.kind !== 'note-kept' && p.kind !== 'note-ask'), card];
      renderShellLive();
      // Good news goes by itself.
      if (msg.type === 'note-kept' && !msg.error) {
        setTimeout(() => {
          if (!(state.prompts || []).includes(card)) return;
          state.prompts = state.prompts.filter((p) => p !== card);
          renderShellLive();
        }, 6000);
      }
    } else if (msg.type === 'bookmark-note') {
      const added = msg.added;
      if (added != null) {
        const sum = (state.bookmarkNote?.sum || 0) + added;
        state.bookmarkNote = { sum, text: sum ? `${sum} ${sum === 1 ? 'bookmark' : 'bookmarks'} added.` : 'You have them all already.' };
      } else state.bookmarkNote = { text: msg.text, path: msg.path };
      renderShellLive();
    } else if (msg.type === 'file-given') {
      state.given = { page: msg.page, name: msg.name, url: msg.url };
      renderShellLive();
    } else if (msg.type === 'turn-picture') {
      turnPicture(msg);
    } else if (msg.type === 'convert-note') {
      state.convertNote = msg;
      if (state.pageName === 'downloads') renderShellLive();
    } else if (msg.type === 'private-folder') {
      // A file that was still moving when the page was left: the folder stays closed.
      if (msg.open && state.pageName !== 'downloads') { window.odysseyBridge?.(JSON.stringify({ type: 'private-lock' })); return; }
      state.privateFolder = msg.open ? msg : null;
      if (!msg.open) state.convertNote = msg.note ? { key: null, text: msg.note } : null;
      if (state.pageName === 'downloads') renderShellLive();
    } else if (msg.type === 'downloads-list') {
      state.downloadList = msg.items;
      if (state.pageName === 'downloads') renderShellLive();
    } else if (msg.type === 'history-loaded') {
      state.history = msg.groups;
      renderShellLive();
    } else if (msg.type === 'save-login-prompt') {
      // Only the site and username arrive here; the password stays in Rust.
      state.prompts = (state.prompts || []).filter((p) => !(p.kind === 'save-login' && p.view === msg.view));
      state.prompts.push({ kind: 'save-login', view: msg.view, request: msg.request, host: msg.host, username: msg.username, update: msg.update });
      renderShellLive();
    } else if (msg.type === 'fill-choices') {
      state.prompts = (state.prompts || []).filter((p) => !(p.kind === 'fill-choice' && p.view === msg.view));
      state.prompts.push({ kind: 'fill-choice', view: msg.view, request: msg.request, host: msg.host, logins: msg.logins });
      renderShellLive();
    } else if (msg.type === 'prompt-gone') {
      state.prompts = (state.prompts || []).filter((p) => !(p.kind === msg.kind && p.request === msg.request));
      renderShellLive();
    } else if (msg.type === 'vault-error') {
      state.prompts = (state.prompts || []).filter((p) => p.kind !== 'vault-error');
      state.prompts.push({ kind: 'vault-error', text: msg.message });
      renderShellLive();
    } else if (msg.type === 'vault-exported') {
      state.vaultExport = { ok: msg.ok, path: msg.path, message: msg.message };
      renderShell(app, state);
    } else if (msg.type === 'vault-imported') {
      state.vaultImport = { added: msg.added, skipped: msg.skipped, error: msg.error };
      renderShell(app, state);
    } else if (msg.type === 'permission-request') {
      state.prompts = (state.prompts || []).filter((p) => p.request !== msg.request);
      state.prompts.push({ kind: 'permission', view: msg.view, request: msg.request, origin: msg.origin, what: msg.kind });
      renderShellLive();
    } else if (msg.type === 'certificate-error') {
      state.prompts = (state.prompts || []).filter((p) => p.request !== msg.request);
      state.prompts.push({ kind: 'certificate', view: msg.view, request: msg.request, url: msg.url, error: msg.error });
      renderShellLive();
    } else if (msg.type === 'download-progress') {
      applyDownload(msg);
      renderShellLive();
    } else if (msg.type === 'closed-tabs-updated') {
      state.closed = msg.tabs;
      renderShellLive();
    } else if (msg.type === 'shields-status') {
      if (state.activeTab === msg.view || state.activeTab == null) {
        state.shields = msg.count;
        state.shieldsEnabled = msg.enabled;
        renderShellLive();
      }
    } else if (msg.type === 'page-still') {
      keepStill(msg.view, msg.data);
      placeStill(app, state);
    } else if (msg.type === 'pinned-put-away') {
      // A pinned tab was closed: it keeps its place, and loads again when chosen.
      const tabs = (state.tabs || []).filter((t) => t.id !== msg.old);
      const old = state.tabs?.find((t) => t.id === msg.old);
      tabs.splice(msg.at, 0, {
        ...old, id: msg.view, url: msg.url, title: msg.title, icon: msg.icon || '', space: msg.space, pinned: true, sleeping: true, muted: false, playing: false, news: false,
      });
      for (const t of tabs) if (t.parent === msg.old) t.parent = msg.view;
      state.tabs = tabs;
      if (state.prompts) state.prompts = state.prompts.filter((p) => p.view !== msg.old);
      renderShellLive();
    } else if (msg.type === 'tab-sleeping') {
      if (state.tabs) {
        const tab = state.tabs.find((t) => t.id === msg.view);
        if (tab) tab.sleeping = msg.sleeping;
      }
      renderShellLive();
    } else if (msg.type === 'extensions-loaded') {
      state.extensions = msg.extensions;
      renderShellLive();
    } else if (msg.type === 'ai-about') {
      if ((msg.chat || null) === (state.chat?.id || null)) { state.aiAbout = msg; chatAbout(); }
    } else if (msg.type === 'mcp-servers') {
      const good = msg.ok || !msg.about;
      state.mcp = { servers: msg.servers || [], about: msg.about, ok: good, message: msg.message };
      if (good && msg.about && state.mcpEdit && (state.mcpEdit.id || 'new') === msg.about) state.mcpEdit = null;
      renderShellLive();
    } else if (msg.type === 'ai-config-loaded') {
      state.aiConfig = msg.config;
      if (state.page === 'internal') askAbout();
      renderShellLive();
    } else if (msg.type === 'ai-test-result') {
      state.aiTestResult = msg;
      renderShellLive();
    } else if (msg.type === 'ai-event') {
      if (msg.event) onAiEvent(msg.event);
    } else if (msg.type === 'chat-list') {
      state.chatList = msg.chats || [];
      if (state.chat?.id) {
        const row = state.chatList.find((c) => c.id === state.chat.id);
        if (row) { state.chat.title = row.title; state.chat.pinned = row.pinned; }
      }
      chatUpdate(state);
    } else if (msg.type === 'chat-found') {
      if (msg.query === state.chatQuery) { state.chatFound = msg.chats || []; chatUpdate(state); }
    } else if (msg.type === 'chat-exported') {
      chatToast(msg.ok ? `Saved to ${msg.path}` : (msg.message || 'Could not save'));
    } else if (msg.type === 'ai-models') {
      state.aiModels = { models: msg.models || [], error: msg.error || '' };
      chatUpdate(state);
    } else if (msg.type === 'translate-texts') {
      translateTexts(msg);
    } else if (msg.type === 'page-captured') {
      chatCaptured(msg);
    } else if (msg.type === 'update-status') {
      state.update = { state: msg.state, version: msg.version, notes: msg.notes, message: msg.message, progress: msg.progress };
      renderShellLive();
    } else if (msg.type === 'transcribed') {
      chatTranscribed(msg, state);
    } else if (msg.type === 'chat-data') {
      chatRedraw();
      state.chat = msg.chat ? { id: msg.chat.id, title: msg.chat.title, pinned: !!msg.chat.pinned, messages: msg.chat.messages || [] } : null;
      chatUpdate(state);
      chatFocusInput();
      askAbout();
    } else if (msg.type === 'chat-started') {
      if (state.aiOrigin === 'chat' && state.chat) {
        state.chat.id = msg.id;
        chatAdopt(msg.id);
      } else {
        state.helmChat = msg.id;
      }
    } else if (msg.type === 'chat-saved') {
      window.odysseyBridge?.(JSON.stringify({ type: 'chat-list' }));
      askAbout();
      if (state.chatRefresh && state.chat?.id) {
        state.chatRefresh = false;
        window.odysseyBridge?.(JSON.stringify({ type: 'chat-open', id: state.chat.id }));
      }
    } else if (msg.type === 'vault-loaded') {
      state.vaultEntries = msg.entries;
      state.vaultNever = msg.never || [];
      state.vaultNotice = msg.notice || '';
      renderShellLive();
    } else if (msg.type === 'vault-credentials') {
      state.vaultAuth = null;
      state.revealedPassword = { id: msg.id, username: msg.username, password: msg.password };
      renderShellLive();
      // Hide it again after 30 seconds.
      const shownId = msg.id;
      setTimeout(() => {
        if (state.revealedPassword && state.revealedPassword.id === shownId) {
          state.revealedPassword = null;
          renderShellLive();
        }
      }, 30000);
    } else if (msg.type === 'vault-checked') {
      const dates = new Map((state.vaultEntries || []).map((e) => [e.id, e.updated_at]));
      // A login changed since then is no longer what was checked.
      state.vaultCheck = { ...msg, findings: msg.findings.map((f) => ({ ...f, at: dates.get(f.id) })) };
      renderShellLive();
    } else if (msg.type === 'devices') {
      if (!msg.code.length) clearTimeout(state.codeTimer);
      state.devices = msg;
      // A tab that a device sent asks what to do with it, one after the other.
      const cards = (state.prompts || []).filter((p) => p.kind !== 'arrived');
      const next = (msg.arrived || [])[0];
      if (next) cards.push((state.prompts || []).find((p) => p.kind === 'arrived' && p.id === next.id) || { kind: 'arrived', ...next });
      const many = cards.findIndex((p) => p.kind === 'many-deleted');
      if (many >= 0) cards.splice(many, 1);
      if (msg.deletes) cards.push({ kind: 'many-deleted', ...msg.deletes });
      state.prompts = cards;
      renderShellLive();
    } else if (msg.type === 'backup-done') {
      state.backup = { ok: msg.ok, text: msg.text, path: msg.path };
      renderShellLive();
    } else if (msg.type === 'site-permissions') {
      state.sitePermissions = msg.items;
      renderShellLive();
    } else if (msg.type === 'location-use') {
      locationUse(state, msg.views, renderShellLive);
      state.locationTrouble = msg.trouble;
      renderShellLive();
    } else if (msg.type === 'vault-reveal-denied') {
      state.revealedPassword = null;
      state.vaultAuth = { message: msg.message };
      renderShellLive();
    }
  });

  renderShell(app, state);

  // The new-tab clock is part of a cached region; tick it once a minute.
  state.minute = Math.floor(Date.now() / 60000);
  setInterval(() => {
    const m = Math.floor(Date.now() / 60000);
    if (m !== state.minute) {
      state.minute = m;
      renderShellLive();
    }
  }, 5000);

  // A click while another app is in front brings us forward (page windows are separate windows).
  window.addEventListener('pointerdown', () => {
    if (!document.hasFocus()) window.odysseyBridge?.(JSON.stringify({ type: 'focus-window' }));
  }, true);

  window.addEventListener('resize', () => {
    state.sky = generateSky(isPrivate ? 'private' : 'newtab', window.innerWidth / interfaceScale() || 1280, window.innerHeight / interfaceScale() || 800);
    renderShellLive();
  });

  if (typeof window.odysseyBridge === 'function') {
    window.odysseyBridge(JSON.stringify({ type: 'load-settings' }));
    window.odysseyBridge(JSON.stringify({ type: 'get-extensions' }));
    window.odysseyBridge(JSON.stringify({ type: 'ai-get-config' }));
    window.odysseyBridge(JSON.stringify({ type: 'vault-list' }));
  }
}
