"""The trail and the new-tab constellation with many tabs (Q-07): nothing runs under the buttons at
the bottom, New tab and the active tab are always in view, no lines cross and no names overlap."""
import functools
import http.server
import sys
import threading
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


class Server(http.server.ThreadingHTTPServer):
    # One connection at a time and a queue of five is too little for a browser: on Windows a file
    # of the page was refused once, and the page stayed empty.
    request_queue_size = 64


RAIL = '''async () => {
  const m = await import('./rail.js');
  const bad = [];
  const box = document.createElement('nav');
  box.className = 'rail';
  document.getElementById('app').append(box);
  for (const kind of ['Collapsed', 'Expanded']) for (const isPrivate of [false, true])
  for (const height of [560, 700, 800, 1160]) for (const n of [1, 5, 8, 9, 11, 14, 20, 60]) {
    const tabs = Array.from({ length: n }, (_, i) => ({ id: i + 1, title: 'T' + i, parent: i % 5 === 4 ? i : null }));
    const closed = kind === 'Expanded' ? [1, 2, 3].map((i) => ({ id: 900 + i, title: 'c' })) : [];
    for (const activeTab of [n, 1, Math.ceil(n / 2)]) {
      box.style.cssText = `bottom:auto;height:${height}px;width:${kind === 'Expanded' ? 264 : 56}px;`;
      m[`render${kind}Rail`](box, { tabs, activeTab, isPrivate, height, closed, pins: m.railPins({}, kind === 'Expanded') });
      await new Promise((r) => setTimeout(r));
      const R = (s) => [...box.querySelectorAll(s)].map((e) => e.getBoundingClientRect());
      const ring = R('.rail-newtab-btn, .rail-newtab-row')[0];
      const lowest = Math.min(...R('.rail-spaces, .rail-bottom, .rail-settings-btn').map((r) => r.top));
      const active = R('.rail-tab-btn, .rail-tab-row')[activeTab - 1];
      const scrolls = !!box.querySelector('.rail-scroll');
      const middle = (r) => (r.top + r.bottom) / 2;
      if (middle(ring) + 10 > lowest) bad.push(['New tab under the buttons', kind, isPrivate, height, n]);
      if (R('.rail-closed-row').some((r) => r.bottom > lowest)) bad.push(['closed tabs under the buttons', kind, height, n]);
      if (middle(active) + 9 > middle(ring) - 9 || middle(active) < 100) bad.push(['active tab out of sight', kind, isPrivate, height, n, activeTab]);
      if (n <= 5 && height >= 800 && scrolls) bad.push(['scrolls without need', kind, height, n]);
    }
  }
  box.remove();
  return bad;
}'''

SKY = '''async () => {
  const { layoutConstellation } = await import('./newtab.js');
  const side = (p, q, r) => Math.sign((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x));
  const cross = (a, b, c, d) => side(a, b, c) !== side(a, b, d) && side(c, d, a) !== side(c, d, b);
  const bad = [];
  for (const [width, height] of [[1280, 800], [1920, 1160], [900, 600]])
  for (const n of [2, 5, 9, 14, 26, 60, 150]) {
    const tabs = Array.from({ length: n }, (_, i) => ({ id: i + 1, title: 'Some page title ' + i, parent: i % 5 === 4 ? i - 1 : null }));
    const { points: P, edges: E } = layoutConstellation(tabs, n, { width, height });
    const at = [width, height, n];
    E.forEach(([a, b], i) => E.slice(0, i).forEach(([c, d]) => {
      if (new Set([a, b, c, d]).size === 4 && cross(P[a], P[b], P[c], P[d])) bad.push(['lines cross', ...at]);
    }));
    // The old layout's box: long lines exactly along the page's sides.
    const straight = E.filter(([a, b]) => Math.abs(P[a].x - P[b].x) < 2 && Math.abs(P[a].y - P[b].y) > 60).length;
    if (straight > 1) bad.push(['straight sides', straight, ...at]);
    const L = P.filter((p) => p.label).map((p) => p.label);
    L.forEach((a, i) => L.slice(0, i).forEach((b) => {
      if (a.x < b.x + b.width && b.x < a.x + a.width && Math.abs(a.y - b.y) < 18) bad.push(['names overlap', ...at]);
    }));
    if (!P[n - 1].label) bad.push(['the current tab has no name', ...at]);
    if (P.some((p) => p.x < 70 || p.x > width || p.y < 30 || p.y > height - 90 || (p.x < 440 && p.y < 300 && width > 1000))) bad.push(['off the page or on the clock', ...at]);
    // One more tab leaves the others where they are (inside one size step).
    if (n === 14) {
      const more = layoutConstellation([...tabs, { id: 99, title: 'x' }], 99, { width, height }).points;
      if (P.some((p, i) => p.x !== more[i].x || p.y !== more[i].y)) bad.push(['stars moved for a new tab', ...at]);
    }
  }
  return bad;
}'''

httpd = Server(('127.0.0.1', 0), functools.partial(Quiet, directory=str(ROOT)))
threading.Thread(target=httpd.serve_forever, daemon=True).start()
try:
    with sync_playwright() as p:
        browser = p.chromium.launch(args=['--no-sandbox'])
        page = browser.new_page(viewport={'width': 1280, 'height': 1200})
        page.on('requestfailed', lambda r: print('   not loaded:', r.url, r.failure))
        page.on('pageerror', lambda e: print('   page error:', e))
        page.goto(f'http://127.0.0.1:{httpd.server_address[1]}/ui/index.html?fixture=Main', wait_until='networkidle')
        page.wait_for_selector('.newtab-header')
        page.evaluate("document.getElementById('app').style.height = '1200px'")
        bad = page.evaluate(RAIL) + page.evaluate(SKY)
        browser.close()
finally:
    httpd.shutdown()
for b in bad[:20]:
    print('  ', b)
print('Trail with many tabs: ' + ('PASSED' if not bad else f'{len(bad)} problems'))
sys.exit(1 if bad else 0)
