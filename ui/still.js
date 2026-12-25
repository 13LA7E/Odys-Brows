// A still picture of the page you are on (Q-49). A web page is a window of its own above ours, and the
// desktop's window previews (KDE's Overview and task switcher) draw our window only: black where the
// page is. The picture lies behind the page's window, so in the browser itself it is never seen.

const EVERY = 30_000; // while the page stays on screen
const SETTLED = 1_200; // after a page has loaded or was switched to

let still = { view: null, url: '' };
let placedFor = null;
let soon = 0;
let timer = 0;

function ask(state) {
  if (state.page !== 'web' || state.pageError || state.split || document.hidden || state.activeTab == null) return;
  window.odysseyBridge?.(JSON.stringify({ type: 'take-still', view: state.activeTab }));
}

/** Takes one shortly, and then now and then (not while saving power). */
export function stillSoon(state) {
  if (!state.live) return;
  clearTimeout(soon);
  soon = setTimeout(() => ask(state), SETTLED);
  timer ||= setInterval(() => { if (!state.savingPower) ask(state); }, EVERY);
}

/** The picture that arrived (JPEG, base64). */
export function keepStill(view, data) {
  const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
  const old = still.url;
  still = { view, url: URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' })) };
  document.documentElement.style.setProperty('--page-still', `url("${still.url}")`);
  if (old) URL.revokeObjectURL(old);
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
