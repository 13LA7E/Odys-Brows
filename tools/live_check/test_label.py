"""CONSTELLATIONS_TEST_LABEL=1: a browser that is only tried out says so, also in its private windows. The usual one does not."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
LABELS = "JSON.stringify([...document.querySelectorAll('.test-tag, .test-badge')].map(e => { const r = e.getBoundingClientRect(); return [e.textContent, getComputedStyle(e).backgroundColor, r.width > 0 && r.left >= 0 && r.right <= innerWidth && r.top >= 0]; }))"
AMBER = 'rgb(242, 196, 109)'
WANTED = [['TEST', AMBER, True], ['Test browser', AMBER, True]]
os.environ.pop('CONSTELLATIONS_TEST_LABEL', None)
for name, value, args, wanted in (('the usual browser has no label', None, [], []), ('the test browser has both', '1', [], WANTED),
                                  ('its private window too', '1', ['--private'], WANTED), ('a private window of the usual one has none', None, ['--private'], [])):
    if value: os.environ['CONSTELLATIONS_TEST_LABEL'] = value
    else: os.environ.pop('CONSTELLATIONS_TEST_LABEL', None)
    prof = tempfile.mkdtemp(prefix='cons-prof-'); p = launch(args, prof)
    try:
        wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object' and ui('!!window.__uiState.settings'), 30); time.sleep(1)
        got = json.loads(ui(LABELS)); check(name, got == wanted, got)
        if value:
            host.capture(os.path.join(ROOT, 'out', 'live', 'test-label' + ('-private' if args else '')), 1)
            ui('window.odysseyBridge(JSON.stringify({type: "open", url: "http://127.0.0.1:%d/a.html"})); 1' % SRV); wait(lambda: page_ws('a.html'), 15); time.sleep(1.5)
            host.capture(os.path.join(ROOT, 'out', 'live', 'test-label-page' + ('-private' if args else '')), 1)
    finally: kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results)); sys.exit(0 if all(r[1] for r in results) else 1)
