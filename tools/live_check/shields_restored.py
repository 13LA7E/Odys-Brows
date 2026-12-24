"""Both OSes (Q-37): a tab restored from last time, or woken from sleep, loads its page with the Shields
rules, and they run once. Such a tab has no page process when the rules are registered, and its first page
came without them: YouTube with its ads (owner report, 24 Dec 2026). Local pages, no internet."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

HOST = f'ads.test:{SRV}'
open(os.path.join(site, 'ads.html'), 'w').write('''<!doctype html><title>Ads</title>
<div class="zz-site-only">hide me</div><p id="text">keep me</p>''')
open(os.path.join(site, 'ready.html'), 'w').write('<!doctype html><title>Ready</title><div class="zz-ready">x</div>')
prof = tempfile.mkdtemp(prefix='cons-prof-')
mine = os.path.join(prof, 'Constellations', 'shields')
os.makedirs(mine)
open(os.path.join(mine, 'my-filters.rules'), 'w').write('ads.test##.zz-site-only\nready.test##.zz-ready\n')
json.dump({'startup': 'Restore tabs'}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
state = lambda e: json.loads(ui(f'JSON.stringify({e})'))
TAB = "window.__uiState.tabs.find(t=>(t.url||'').includes('ads.html'))"


def start():
    p = launch(['--host-resolver-rules=MAP *.test 127.0.0.1'], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    # A debug build needs seconds to read the lists in (a release build half a second); before that no
    # page has its rules, and that is not what is asked here. Another site, so the tab keeps no process.
    bridge({'type': 'open', 'url': f'http://ready.test:{SRV}/ready.html'})

    def ready():
        ws = page_ws('ready.html')
        if ev(ws, "getComputedStyle(document.querySelector('.zz-ready')).display") == 'none':
            return True
        ev(ws, 'location.reload();1')
    check('the lists are read in', wait(ready, 60, 1.5))
    return p


def look():
    ws = wait(lambda: page_ws('ads.html'), 10)
    time.sleep(1.5)
    return ws and ev(ws, "({box: getComputedStyle(document.querySelector('.zz-site-only')).display,"
                         " text: getComputedStyle(document.getElementById('text')).display,"
                         " styles: document.querySelectorAll('style[data-constellations]').length})")


def good(seen):
    return bool(seen) and seen['box'] == 'none' and seen['text'] == 'block'


p = start()
try:
    bridge({'type': 'open', 'url': f'http://{HOST}/ads.html'})
    first = look()
    check('opened normally: the rules apply', good(first), first)
    once = first and first['styles']
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/b.html'}); time.sleep(1.5)
    view = state(TAB + '.id')
    bridge({'type': 'set-tab-sleeping', 'view': view, 'sleeping': True})
    check('the tab sleeps', wait(lambda: not page_ws('ads.html'), 8), [t.get('url') for t in targets()])
    bridge({'type': 'show', 'view': view})
    seen = look()
    check('woken from sleep: the rules apply', good(seen), seen)
    check('... once', seen and seen['styles'] == once, seen)
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/c.html'}); time.sleep(1.5)
finally:
    kill(p)
p = start()
try:
    check('restored, and not loaded yet', bool(state(TAB)) and not page_ws('ads.html'))
    bridge({'type': 'show', 'view': state(TAB + '.id')})
    seen = look()
    check('restored and clicked: the rules apply', good(seen), seen)
    check('... once', seen and seen['styles'] == once, seen)
    ev(page_ws('ads.html'), 'location.reload();1')
    time.sleep(1.5)
    seen = look()
    check('reloaded: the same', good(seen) and seen['styles'] == once, seen)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
