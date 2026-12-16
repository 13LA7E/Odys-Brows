"""Linux, by hand: needs the network and the real Chrome Web Store, whose page can change at any
time. "Add to Chrome" installs one copy of the extension, the one Settings manages (L-13).

    python3 tools/live_check/linux_webstore.py
"""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

STORE_ID = 'eimadpbcbfnmbkopoojfekhnkhdbieeh'   # Dark Reader, as in the Windows spike (P0-05)
prof = tempfile.mkdtemp(prefix='cons-prof-')


def page_window():
    for w in host.windows():
        kind = subprocess.run(['xprop', '-id', w[0], '_NET_WM_WINDOW_TYPE'], capture_output=True, text=True).stdout
        if 'UTILITY' in kind:
            return w


p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    bridge({'type': 'open', 'url': f'https://chromewebstore.google.com/detail/dark-reader/{STORE_ID}?hl=en'})
    time.sleep(10)
    ws = wait(lambda: page_ws('google.com'), 20)
    if 'consent' in ev(ws, 'location.host'):   # Google's cookie question, where asked
        ev(ws, "[...document.querySelectorAll('button')].find(b => /reject all/i.test(b.textContent)).click(); 1", gesture=True)
        time.sleep(8)
        ws = wait(lambda: page_ws('chromewebstore'), 20)
    button = "[...document.querySelectorAll('button')].find(b => /add to chrome/i.test(b.textContent))"
    wait(lambda: ev(ws, f'!!{button} && !{button}.disabled') is True, 60)
    x, y = json.loads(ev(ws, f'JSON.stringify((r => [r.x + r.width / 2, r.y + r.height / 2])({button}.getBoundingClientRect()))'))
    _id, wx, wy, _w, _h = page_window()
    host.click_at(wx + x, wy + y)
    prompt = wait(lambda: [w for w in host.windows() if w[3] < 800], 20)
    check('the store\'s button brings up Chromium\'s permission prompt', bool(prompt), prompt)
    time.sleep(1.5)
    _id, px, py, pw, ph = prompt[0]
    host.pointer_to(px + pw - 90, py + ph - 40)   # "Add extension", bottom right
    host._x('click', '1')
    ours = wait(lambda: json.loads(ui('JSON.stringify((window.__uiState.extensions || []).map(e => [e.name, e.live]))')), 60)
    check('the extension is installed and listed in Settings, running', ours == [['Dark Reader', True]], ours)
    time.sleep(10)
    workers = [t['url'] for t in targets() if 'service_worker' in t.get('type', '')]
    check('only one copy of it is running', len(workers) == 1, workers)
    folder = os.path.join(prof, 'Constellations', 'Default', 'Extensions')
    check('Chromium installed no copy of its own', STORE_ID not in (os.listdir(folder) if os.path.isdir(folder) else []))
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/a.html'})
    ws = wait(lambda: page_ws('a.html'), 10)
    mode = wait(lambda: ev(ws, "(document.documentElement && document.documentElement.getAttribute('data-darkreader-mode')) || ''"), 15)
    check('it works on a page', mode == 'dynamic', mode)
    left = [f for f in os.listdir(downloads_dir(prof))]
    check('no extension file is left in Downloads', not left, left)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
