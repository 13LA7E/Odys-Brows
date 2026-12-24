"""Q-08: the address bar at the bottom, at the top, left or right: it stays inside the window, hides
over a page and comes back at its own edge, and its list, cards and our own pages make room.
Pictures: with SHOTS=<folder>."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

SHOTS = os.environ.get('SHOTS')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
box = lambda s: V("(()=>{const e=document.querySelector('%s');if(!e)return null;const r=e.getBoundingClientRect();return [r.left,r.top,r.right,r.bottom].map(Math.round)})()" % s)
bar = lambda: ui("document.getElementById('app').dataset.helm")


def place(name):
    ui("(()=>{const s={...window.__uiState.settings,helmPosition:'%s'};window.__uiState.settings=s;window.dispatchEvent(new Event('resize'));window.odysseyBridge(JSON.stringify({type:'save-settings',settings:s}));return 1})()" % name)
    wait(lambda: V("window.__uiState.settings.helmPosition") == name, 5, 0.1)
    time.sleep(0.5)


# Why it stays: what the bar itself says, and where the focus and the pointer are.
WHY = '''import('./shell.js').then((m) => { const { sel, ...h } = m.HIDERS.helm; const f = document.activeElement;
  return JSON.stringify({ ...h, focus: f && f.className + '|' + f.tagName, docFocus: document.hasFocus(), hoverEl: [...document.querySelectorAll(':hover')].pop()?.className,
    page: window.__uiState.page, answer: !!window.__uiState.answer, downloads: !!window.__uiState.downloadsOpen, kind: window.__uiState.helm?.kind }) })'''


def picture(name):
    if SHOTS and not WINDOWS:
        host.capture(os.path.join(SHOTS, name), 1)


def apart(a, b):
    return not a or not b or a[2] <= b[0] or b[2] <= a[0] or a[3] <= b[1] or b[3] <= a[1]


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object' and ui('!!window.__uiState.settings'), 30)
    wait(lambda: V("(window.__uiState.tabs||[]).length") >= 1, 20)
    W, H = V('[innerWidth, innerHeight]')
    web = V('window.__uiState.activeTab')
    for name in ('Top', 'Top left', 'Bottom left', 'Bottom right', 'Bottom'):
        key = name.lower().replace(' ', '-')
        top = name.startswith('Top')
        place(name)
        real_cursor(W // 2, H // 2)
        hid = wait(lambda: bar() == 'hidden', 10, 0.1)
        time.sleep(0.5)
        gone = box('.helm')
        check(f'{name}: it hides over a page, all of it', hid and (gone[3] <= 0 if top else gone[1] >= H), gone)
        if not hid: print('   why:', ui(WHY))
        x = {'left': W // 4, 'right': W * 3 // 4}.get(key.split('-')[-1], W // 2)
        real_cursor(x, 2 if top else H - 2)
        back = wait(lambda: bar() == 'shown', 2, 0.05)
        time.sleep(0.6)
        helm = box('.helm')
        check(f'{name}: it comes back at its own edge', back and helm[0] >= 0 and helm[1] >= 0 and helm[2] <= W and helm[3] <= H
              and (helm[3] < H / 2 if top else helm[1] > H / 2), helm)
        check(f'{name}: the pill in the corner is not covered', apart(helm, box('.notch') if ui("document.getElementById('app').dataset.notch") == 'shown' else None))
        # Our own page and what opens from the bar.
        bridge({'type': 'open', 'url': 'constellations://settings'})
        wait(lambda: V("window.__uiState.pageName") == 'settings' and box('.page-internal'), 8, 0.1)
        time.sleep(0.5)
        check(f'{name}: Settings is not under it', not top or box('.page-internal')[1] >= box('.helm')[3], (box('.page-internal'), box('.helm')))
        picture(f'{key}-settings')
        bridge({'type': 'open', 'url': ''})
        wait(lambda: box('.newtab-header'), 8, 0.1); time.sleep(0.4)
        ui("(()=>{const i=document.querySelector('.helm input');i.focus();i.value='a';i.dispatchEvent(new InputEvent('input',{bubbles:true}));return 1})()")
        listed = wait(lambda: box('.helm-suggest'), 4, 0.1)
        s, h = box('.helm-suggest'), box('.helm')
        check(f'{name}: the list opens away from the edge, inside the window', listed and apart(s, h) and s[1] >= 0 and s[3] <= H, (s, h))
        check(f'{name}: the clock is not under it', apart(h, box('.newtab-header')), (h, box('.newtab-header')))
        picture(f'{key}-newtab')
        bridge({'type': 'show', 'view': web}); time.sleep(0.4)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
