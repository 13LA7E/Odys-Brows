"""The interface's start-up: a first load of live.js that fails right at start (seen on a busy
machine, it left the window black until the next start) is tried again. Runs the real
`ui/startup.js` in the real interface page, with loads that fail on purpose."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    check('the interface comes up', ui('typeof window.__uiState') == 'object')
    RUN = """(async () => {
      const { loadWithRetry } = await import('./startup.js?probe=%d');
      const seen = [];
      const quiet = console.error; console.error = () => {};
      const got = await loadWithRetry(async (n) => { seen.push(n); if (n < %d) throw new TypeError('Failed to fetch dynamically imported module'); return { ok: true } }, { wait: () => 5 });
      console.error = quiet;
      return JSON.stringify({ got, seen });
    })()"""
    r = json.loads(ui(RUN % (1, 0)))
    check('a load that works is used at once, once', r == {'got': {'ok': True}, 'seen': [0]}, r)
    r = json.loads(ui(RUN % (2, 2)))
    check('a load that fails twice is tried again until it works', r == {'got': {'ok': True}, 'seen': [0, 1, 2]}, r)
    r = json.loads(ui(RUN % (3, 99)))
    check('a load that never works gives up after six tries, with nothing', r == {'got': None, 'seen': [0, 1, 2, 3, 4, 5]}, r)
    # A module the page already failed to fetch is remembered: the new address is what works.
    r = ui("""(async () => { const a = await import('./live.js?same=1').then(() => 'ok', () => 'failed');
      return a })()""")
    check('the retry address of the real live.js loads', r == 'ok', r)
    check('the interface still has its rail and Helm', ui("!!document.querySelector('.rail, #rail, .helm, .rail-tab-btn')") is True)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
