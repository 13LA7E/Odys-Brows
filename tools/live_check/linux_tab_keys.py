"""Ctrl+T, Ctrl+P and Ctrl+W reach the browser whichever way a tab came up: clicked in the trail, left over
when another one was closed, or reopened. The page's window was in front, but the page did not have the
keyboard (owner report, 24 Dec 2026). Real keys and clicks. Linux only."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
T = lambda: json.loads(ui('JSON.stringify([window.__uiState.tabs.length, window.__uiState.page])'))
FOCUS = lambda: ui("document.hasFocus() + ' ' + (document.activeElement?.className || document.activeElement?.tagName)")
prints = lambda: any('chrome://print' in t.get('url', '') for t in targets())


def star(part):
    """A real click on that page's tab in the trail."""
    r = json.loads(ui("(()=>{const i=window.__uiState.tabs.findIndex(t=>(t.url||'').includes('%s'));const b=document.querySelector('.rail [aria-label=\"Tab '+(i+1)+'\"]').getBoundingClientRect();return JSON.stringify([b.x+b.width/2,b.y+b.height/2])})()" % part))
    _w, x, y, _ww, _wh = host.main_window()
    host.click_at(x + r[0], y + r[1])
    time.sleep(0.9)


def key(name, combo, done, secs=2):
    before, focus = T(), FOCUS()
    host.press(combo)
    ok = wait(lambda: done(before), secs, 0.05)
    check(name, ok, (before, focus))
    time.sleep(0.6)
    return ok


more = lambda n: T()[0] == n[0] + 1
less = lambda n: T()[0] == n[0] - 1
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) == 2, 30)
    host.focus()
    for n in 'bc':
        bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/{n}.html'}); time.sleep(1)
    host.press('ctrl+t'); time.sleep(1)
    star('c.html')
    key('a tab was clicked: Ctrl+T', 'ctrl+t', more)
    star('b.html')
    key('...Ctrl+P', 'ctrl+p', lambda _n: prints(), 5)
    time.sleep(1.5)
    host.press('Escape')
    check('the first Esc closes the print window', wait(lambda: not prints(), 4, 0.1), [t.get('url', '')[:40] for t in targets()])
    time.sleep(0.8)
    key('back on the page: Ctrl+T', 'ctrl+t', more)
    key('...and Ctrl+W', 'ctrl+w', less)
    star('b.html')
    key('...Ctrl+W', 'ctrl+w', less)
    key('the tab after it: Ctrl+Shift+T', 'ctrl+shift+t', more)
    key('a reopened tab: Ctrl+T', 'ctrl+t', more)
    while T()[0] > 1 and key(f'one tab after the other, {T()[0]} left: Ctrl+W', 'ctrl+w', less):
        pass
    check('all but one are closed', T()[0] == 1, T())
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
