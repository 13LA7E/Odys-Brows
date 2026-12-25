"""Both OSes (Q-50): the window opens maximised, or in its normal size when Settings > General says so.
The restore button gives a normal window either way."""
import os, sys, time
os.environ['WINDOW'] = ''   # the setting decides here, see host.launch
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
SIZE = '[innerWidth,innerHeight,screen.availWidth,screen.availHeight]'


def start(args=()):
    p = launch(list(args), prof)
    wait(lambda: ui_ws() and ui('!!window.__uiState?.settings') is True, 30)
    time.sleep(1.5)
    return p


def full(size):
    # A few pixels of frame may be left on Windows.
    return size[0] >= size[2] - 20 and size[1] >= size[3] - 20


def normal(size):
    return abs(size[0] - 1280) <= 20 and abs(size[1] - 800) <= 20


p = start()
try:
    size = V(SIZE)
    check('a first start opens maximised', full(size) and not normal(size), size)
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/b.html'})
    page = wait(lambda: page_ws('b.html') and json.loads(ev(page_ws('b.html'), 'JSON.stringify([innerWidth,innerHeight])')), 10)
    time.sleep(1)
    page = json.loads(ev(page_ws('b.html'), 'JSON.stringify([innerWidth,innerHeight])'))
    check('a page fills it', page[0] >= size[0] - 80 and page[1] >= size[1] - 20, (page, size))
    bridge({'type': 'maximize-window'}); time.sleep(1.5)
    check('the restore button gives a normal window', normal(V(SIZE)), V(SIZE))
    bridge({'type': 'maximize-window'}); time.sleep(1.5)
    check('and back', full(V(SIZE)), V(SIZE))
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='General')[0].click(); 1"); time.sleep(0.5)
    ui("[...document.querySelectorAll('.settings-content button')].find(b=>b.textContent==='Normal size').click(); 1"); time.sleep(1.5)
    check('choosing "Normal size" is saved', V('window.__uiState.settings.windowStart') == 'Normal size')
    if not WINDOWS:
        os.makedirs(os.path.join(ROOT, 'out', 'live'), exist_ok=True)
        host.capture(os.path.join(ROOT, 'out', 'live', 'window-start'), 1)
finally:
    kill(p)

p = start()
try:
    check('the next start opens in the normal size', normal(V(SIZE)), V(SIZE))
finally:
    kill(p)

p = start(['--window=maximised'])
try:
    check('--window=maximised goes before the setting', full(V(SIZE)), V(SIZE))
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
