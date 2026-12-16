"""Both OSes (N-03): each look of the window buttons is drawn, its three buttons are there, and
the choice survives a restart."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

out = os.path.join(ROOT, 'out', 'live', 'window-buttons')
os.makedirs(out, exist_ok=True)
prof = tempfile.mkdtemp(prefix='cons-prof-')
S = lambda e: ui(f'JSON.stringify({e})')


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def buttons():
    return json.loads(S("[...document.querySelectorAll('.notch-button')].map(b=>({label:b.getAttribute('aria-label'),"
                        "w:b.getBoundingClientRect().width,look:b.parentElement.dataset.winButtons||'Default'}))"))


def choose(look):
    bridge({'type': 'open', 'url': 'constellations://settings'})
    time.sleep(0.8)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Appearance')[0].click(); 1")
    time.sleep(0.6)
    ui(f"[...document.querySelectorAll('.settings-content button')].find(b=>b.textContent==='{look}'"
       " && b.parentElement.textContent.includes('Breeze')).click(); 1")
    time.sleep(0.8)


p = start()
try:
    for look, width in (('Default', 42), ('Windows', 46), ('Breeze', 30), ('Circles', 22)):
        choose(look)
        got = buttons()
        check(f'{look}: minimise, maximise and close, drawn that way',
              [b['label'] for b in got] == ['Minimize', 'Maximize', 'Close']
              and all(b['look'] == look and round(b['w']) == width for b in got), got)
        if not WINDOWS:
            host.capture(os.path.join(out, look), 1)
    time.sleep(1.5)
finally:
    kill(p)

p = start()
try:
    got = buttons()
    check('the chosen look is there after a restart', bool(got) and got[0]['look'] == 'Circles', got)
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
