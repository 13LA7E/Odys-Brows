// Browser chrome entry point. Product strings live in brand.js (DESIGN.md section 11).
import { NAME } from './brand.js';
import './bridge.js';

document.title = NAME;

const params = new URLSearchParams(location.search);
const fixture = params.get('fixture');

// index.html waits for this, and loads the page again if any of our files did not arrive.
export const started = start();

async function start() {
  if (fixture) {
    // Fixture mode (P1-04): sample content, no engine.
    await (await import('./fixture.js')).startFixture(fixture);
  } else if (location.hash === '#ipc-selftest') {
    await import('./selftest.js');
  } else {
    // Live mode: render browser shell and connect to engine.
    await (await import('./live.js')).startLive();
  }
}
