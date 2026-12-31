"""Both OSes. Q-71: a page that opens with the browser has the scripts of your extensions in it, at every
start. Before, the page and the extensions raced each other: 4 of 5 such pages had none (Linux, 31 Dec
2026). `STARTS=20` for more starts than the 8 of an ordinary run.

The page has nothing to do with the check of the extension itself (`extensions.py`)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

STARTS = int(os.environ.get('STARTS', 8))
ext = tempfile.mkdtemp(prefix='cons-ext-')
open(os.path.join(ext, 'manifest.json'), 'w').write(json.dumps({'manifest_version': 3, 'name': 'First Page', 'version': '1.0', 'description': 'x',
    'content_scripts': [{'matches': ['http://127.0.0.1/*'], 'js': ['c.js'], 'run_at': 'document_start'}]}))
open(os.path.join(ext, 'c.js'), 'w').write("document.documentElement.setAttribute('data-live-ext', 'yes')")
prof = tempfile.mkdtemp(prefix='cons-prof-')
A, B = (f'http://127.0.0.1:{SRV}/{n}.html' for n in 'bc')
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
MARK = "document.readyState === 'complete' && location.href.startsWith('http') ? document.documentElement.getAttribute('data-live-ext') || 'none' : ''"
ready = lambda: wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.1)


def stop(p):
    p.kill(); host.kill_all(); time.sleep(1)


p = launch([], prof)
try:
    ready(); time.sleep(1)
    bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(1.5)
    check('the extension is there', len(V('window.__uiState.extensions')) == 1)
    stop(p)
    marks = []
    for n in range(STARTS):
        p = launch([A] if n % 2 else [A, B], prof)   # as from another program, one address or two
        t = time.time()
        got = [wait(lambda: ev(page_ws(u[-7:]), MARK), 20, 0.05) for u in ([A] if n % 2 else [A, B])]
        marks.append(got); took = time.time() - t
        if n == 0:
            check('no empty page lies behind it', ev(page_ws('/b.html'), 'history.length') == 1, ev(page_ws('/b.html'), 'history.length'))
            check('both are tabs with their address', wait(lambda: {A, B} <= set(V('window.__uiState.tabs.map(t => t.url)')), 5, 0.2), V('window.__uiState.tabs.map(t => t.url)'))
        stop(p)
    check(f'the first pages have its script, {STARTS} starts', all(m == 'yes' for got in marks for m in got), marks)

    # An extension whose folder is gone never starts: the page must not wait for it for long.
    shutil.rmtree(ext)
    p = launch([A], prof); t = time.time()
    seen = wait(lambda: ev(page_ws('/b.html'), MARK), 20, 0.05)
    check('an extension that can not start holds nothing up', seen == 'none' and time.time() - t < 8, (seen, round(time.time() - t, 1)))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
