"""Both OSes (N-05): the engine fetches each site's icon, the trail can show it instead of a
star, and right-click pins a tab to the start of the trail. Both survive a restart."""
import base64, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

# A 16 px red square: a PNG made once, so the check needs no imaging library.
RED = ('iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAIUlEQVR4nGM8wUAaYCJRPcOoBmIAE1GqkMCo'
       'BmIAyaEEAJfmAOhcPlTPAAAAAElFTkSuQmCC')
open(os.path.join(site, 'red.png'), 'wb').write(base64.b64decode(RED))
open(os.path.join(site, 'icon.html'), 'w').write(
    '<!doctype html><title>Icon page</title><link rel="icon" href="/red.png">icon')
out = os.path.join(ROOT, 'out', 'live', 'tab-icons')
os.makedirs(out, exist_ok=True)
prof = tempfile.mkdtemp(prefix='cons-prof-')
S = lambda e: ui(f'JSON.stringify({e})')


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def tabs():
    return json.loads(S("window.__uiState.tabs.map(t=>({id:t.id,url:t.url||'',pinned:!!t.pinned,"
                        "icon:(t.icon||'').slice(0,22)}))"))


def icons_drawn():
    return ui("document.querySelectorAll('.rail .rail-site-icon').length")


p = start()
try:
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/a.html'}); time.sleep(2)
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/icon.html'})
    got = wait(lambda: [t for t in tabs() if 'icon.html' in t['url'] and t['icon']], 10)
    check('the engine hands over the page\'s icon as a picture', bool(got) and got[0]['icon'] == 'data:image/png;base64,', tabs())
    check('stars by default: no icon is drawn', icons_drawn() == 0, icons_drawn())
    bridge({'type': 'save-settings', 'settings': {'tabIcons': 'Site icons'}}); time.sleep(0.5)
    bridge({'type': 'load-settings'}); time.sleep(1.5)
    check('"Site icons": the icon is drawn in the trail', bool(wait(icons_drawn, 8, 0.5)), icons_drawn())
    # pin it through the real menu
    ui("(()=>{const bs=[...document.querySelectorAll('.rail-tab-btn')];const b=bs[bs.length-1];"
       "b.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));return 1})()")
    time.sleep(0.8)
    items = json.loads(S("[...document.querySelectorAll('.tab-menu button')].map(b=>b.textContent)"))
    check('right-click on a tab opens its menu, pin first and close last', items[:1] == ['Pin tab'] and items[-1:] == ['Close tab'], items)
    if not WINDOWS:
        host.capture(os.path.join(out, 'menu'), 1)
    ui("document.querySelector('.tab-menu button').click(); 1"); time.sleep(1)
    first = tabs()[0]
    check('the pinned tab moves to the start of the trail', first['pinned'] and 'icon.html' in first['url'], tabs())
    check('the menu closed', ui("!document.querySelector('.tab-menu')") is True)
    time.sleep(2)
finally:
    kill(p)

p = start()
try:
    got = tabs()
    check('after a restart: still pinned, first, with its icon',
          got[0]['pinned'] and 'icon.html' in got[0]['url'] and got[0]['icon'] == 'data:image/png;base64,', got)
    bridge({'type': 'save-settings', 'settings': {'tabIcons': 'Site icons', 'startup': 'New tab'}}); time.sleep(1.5)
finally:
    kill(p)

p = start()
try:
    got = tabs()
    check('startup "New tab" keeps the pinned tab beside the empty one',
          len(got) == 2 and got[0]['pinned'] and 'icon.html' in got[0]['url'], got)
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
