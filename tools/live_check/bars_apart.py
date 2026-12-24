"""With a floating trail and a larger interface: the address bar is beside the trail in all its places, not
on it, and the page leaves the whole top pill free (owner report, 24 Dec 2026)."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
box = lambda s: json.loads(ui("(()=>{const r=document.querySelector('%s').getBoundingClientRect();return JSON.stringify([r.left,r.top,r.right,r.bottom].map(Math.round))})()" % s))
shown = lambda name: ui(f"document.getElementById('app').dataset.{name}") == 'shown'


def choose(**changes):
    ui("(()=>{const s={...window.__uiState.settings,...%s};window.__uiState.settings=s;window.odysseyBridge(JSON.stringify({type:'save-settings',settings:s}));return 1})()" % json.dumps(changes))
    time.sleep(0.8)


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object' and ui('!!window.__uiState.settings'), 30)
    wait(lambda: ui('window.__uiState.page') == 'web', 20)
    W, H = ui('innerWidth'), ui('innerHeight')
    for size in ('100%', '110%'):
        for place in ('Bottom left', 'Bottom', 'Bottom right', 'Top left', 'Top'):
            choose(floatingRail=True, radius='Round', uiScale=size, helmPosition=place)
            # Where they are when out does not depend on whether they are out now, but for the way they slide.
            rail_right = ui("(()=>{const r=document.querySelector('.rail');return (r.offsetLeft+r.offsetWidth)})()")
            left, width, room = json.loads(ui("(()=>{const h=document.querySelector('.helm');return JSON.stringify([h.offsetLeft,h.offsetWidth,document.getElementById('app').offsetWidth])})()"))
            check(f'{size}, {place}: beside the trail and inside the window', left >= rail_right + 8 and left + width <= room, (rail_right, left, width, room))
    if not WINDOWS:
        real_cursor(W // 2, H // 2); wait(lambda: not shown('notch'), 9, 0.1); time.sleep(0.5)
        real_cursor(-60, 1); wait(lambda: shown('notch'), 3, 0.05); time.sleep(0.6)
        l, t, r, b = box('.notch')
        check('at 110% the page leaves the whole pill free', b > 34 and not host.covered(l + 30, 3) and not host.covered(r - 20, b - 2), (l, t, r, b))
        check('...and nothing beside it', host.covered(r - 20, b + 3) is True)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
