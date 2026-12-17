// Browser chrome entry point. Product strings live in brand.js (DESIGN.md section 11).
import { NAME } from './brand.js';
import './bridge.js';
import { loadWithRetry } from './startup.js';

document.title = NAME;

const params = new URLSearchParams(location.search);
const fixture = params.get('fixture');

if (fixture) {
  // Fixture mode (P1-04): sample content, no engine.
  import('./fixture.js').then((m) => m.startFixture(fixture));
} else if (location.hash === '#ipc-selftest') {
  import('./selftest.js');
} else {
  // Live mode: render browser shell and connect to engine.
  startLiveWithRetry();
}

// The first load of our own files can fail right at start-up while the machine is busy (the
// engine has not finished setting this frame up yet). That left the whole window black until the
// next start. A failed module is remembered by the page, so each try asks for a new address.
async function startLiveWithRetry() {
  const live = await loadWithRetry((attempt) =>
    import(attempt === 0 ? './live.js' : `./live.js?retry=${attempt}`));
  if (live) {
    live.startLive();
    return;
  }
  // Never a blank screen without a word (EDGE_CASES section 1).
  const app = document.getElementById('app');
  app.style.cssText = 'display:grid;place-items:center;height:100%;color:var(--text-soft);font:15px var(--font, system-ui)';
  app.textContent = 'The interface did not start. Press Ctrl+R to try again.';
  window.addEventListener('keydown', (event) => {
    if ((event.ctrlKey && event.key.toLowerCase() === 'r') || event.key === 'F5') location.reload();
  });
}
