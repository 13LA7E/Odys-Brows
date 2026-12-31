// A still picture of the page you are on (Q-49). A web page is a window of its own above ours, and the
// desktop's window previews (KDE's Overview and task switcher) draw our window only: black where the
// page is. The picture lies behind the page's window, so in the browser itself it is never seen.

const EVERY = 30_000; // while the page stays on screen
const SETTLED = 1_200; // after a page has loaded or was switched to

let still = { view: null, url: '' };
let full = { view: null, url: '' }; // ... while the page covers the whole screen (a video)
let fullView = null;                // the page that does
let placedFor = null;
let soon = 0;
let timer = 0;

function ask(state) {
  if (state.page !== 'web' || state.pageError || (state.split && fullView === null) || document.hidden || state.activeTab == null) return;
  window.odysseyBridge?.(JSON.stringify({ type: 'take-still', view: fullView ?? state.activeTab }));
}

/** Takes one shortly, and then now and then (not while saving power). */
export function stillSoon(state) {
  if (!state.live) return;
  clearTimeout(soon);
  soon = setTimeout(() => ask(state), SETTLED);
  timer ||= setInterval(() => { if (!state.savingPower) ask(state); }, EVERY);
}

/** The picture that arrived (JPEG, base64). */
export function keepStill(view, data, covers = false) {
  if (covers && view !== fullView) return; // over meanwhile
  const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
  const old = covers ? full.url : still.url;
  const now = { view, url: URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' })) };
  if (covers) full = now; else still = now;
  document.documentElement.style.setProperty(covers ? '--full-still' : '--page-still', `url("${now.url}")`);
  if (old) URL.revokeObjectURL(old);
  if (covers) document.documentElement.dataset.fullStill = '1';
}

/** A page covers the whole screen now (null: none does): its picture covers our whole window then. */
export function fullPage(state, view) {
  fullView = view;
  if (view !== null) { stillSoon(state); return; }
  // At once: our window is about to be seen again.
  delete document.documentElement.dataset.fullStill;
  document.documentElement.style.removeProperty('--full-still');
  if (full.url) URL.revokeObjectURL(full.url);
  full = { view: null, url: '' };
}

/** Shows it only for the page it is of. True when another page has come on screen since the last call. */
export function placeStill(root, state) {
  const web = state.live && state.page === 'web' && !state.pageError && !state.split;
  root.dataset.still = web && still.view === state.activeTab ? '1' : '0';
  const now = web ? state.activeTab : null;
  const changed = now !== null && now !== placedFor;
  placedFor = now;
  return changed;
}
