"""H7: Settings has a search over all sections whose results are the settings themselves, groups with a small
trail of them beside the page, and a live window that shows the look with the change made."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui(f'JSON.stringify({e})'))


def key(name, code, text=None):
    s = cdp.ws_connect(ui_ws())
    for i, kind in enumerate(('keyDown' if text else 'rawKeyDown', 'keyUp')):
        cdp.send(s, {"id": i, "method": "Input.dispatchKeyEvent", "params": {"type": kind, "key": name, "windowsVirtualKeyCode": code, **({"text": text} if text and i == 0 else {})}})
        while cdp.recv(s).get('id') != i: pass
    s.close()


def find(words):
    ui("(()=>{const i=document.querySelector('.settings-find input');i.focus();i.value=%s;i.dispatchEvent(new Event('input',{bubbles:true}));return 1})()" % json.dumps(words)); time.sleep(.3)
def rows(): return V("[...document.querySelectorAll('.settings-column .settings-row')].map(r=>r.querySelector(':scope > div > div').textContent)")
def found(): return V("[...document.querySelectorAll('.settings-found')].map(b=>b.textContent)")
def section(name): ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent===%s).click();1" % json.dumps(name)); time.sleep(.5)
def pick(row, choice): ui("(()=>{const r=[...document.querySelectorAll('.settings-row')].find(r=>r.querySelector(':scope > div > div').textContent===%s);[...r.querySelectorAll('button')].find(b=>b.textContent===%s||b.getAttribute('role')==='switch').click();return 1})()" % (json.dumps(row), json.dumps(choice))); time.sleep(.9)
def part(name): return V("(()=>{const w=document.querySelector('.look').getBoundingClientRect(),r=document.querySelector('.look-%s').getBoundingClientRect();return [(r.x-w.x)/w.width,(r.y-w.y)/w.height,r.width/w.width,r.height/w.height]})()" % name)


p = launch([], tempfile.mkdtemp(prefix='cons-prof-'))
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2); host.resize(0, 0, 1700, 980)
    bridge({'type': 'open', 'url': 'constellations://settings'}); wait(lambda: V("!!document.querySelector('.settings-find')"), 8, .2); time.sleep(.5)

    # Search
    find('star'); check('what is called so comes first', found()[0] == 'Appearance' and rows()[0] in ('Stars', 'Shooting stars', 'Star density', 'Stars follow the cursor'), (found(), rows()[:4]))
    find('zoom'); check('other words for a thing find it', rows()[0] == 'Interface size', rows())
    find('cookie delete'); check('all words have to fit', rows() == ['Cookies and site data'], rows())
    find('reload'); check('keyboard shortcuts are found too', 'Shortcuts' in found(), found())
    find('xyzzy'); check('nothing found is said, with a way on', rows() == [] and 'Nothing found' in V("document.querySelector('.settings-column').textContent"), rows())
    find('roundness'); pick('Corner roundness', 'Round')
    check('a setting can be changed in the results, and the search stays', V("window.__uiState.settings.radius") == 'Round' and rows() == ['Corner roundness'], rows())
    find('glas'); key('s', 83, 's'); time.sleep(.3)
    check('typing goes on where it was', V("document.querySelector('.settings-find input').value") == 'glass' and rows()[0] == 'Glass' and V("document.activeElement===document.querySelector('.settings-find input')"), rows())
    key('Escape', 27); time.sleep(.3)
    check('Escape ends the search', not found() and 'Match my system' in rows() or 'Stars' in rows(), rows()[:3])
    find('wallpaper'); ui("document.querySelector('.settings-found').click();1"); time.sleep(.4)
    check('the heading of a result opens its section', V("document.querySelector('.settings-column h1').textContent") == 'New tab' and V("document.querySelector('.settings-find input').value") == '', rows()[:3])

    # Groups
    for name in ('General', 'Appearance', 'New tab', 'Shields', 'Downloads', 'Performance', 'Privacy'):
        section(name); groups = V("[...document.querySelectorAll('.settings-group')].map(g=>g.textContent)"); trail = V("[...document.querySelectorAll('.settings-trail button')].map(g=>g.textContent)")
        check(f'{name}: groups, and the same beside it', len(groups) >= 2 and groups == trail, (groups, trail))
    section('Appearance'); ui("[...document.querySelectorAll('.settings-trail button')].find(b=>b.textContent==='Trail').click();1"); time.sleep(1.2)
    check('a star of it goes to its group and is lit', V("document.querySelector('.settings-trail [aria-current]').textContent") == 'Trail' and abs(V("[...document.querySelectorAll('.settings-group')].find(g=>g.textContent==='Trail').getBoundingClientRect().top") - 64) < 12, V("document.querySelector('.settings-trail [aria-current]').textContent"))

    # The live window
    check('it stays in sight', 0 < V("document.querySelector('.look').getBoundingClientRect().top") < 120)
    low = part('helm'); pick('Address bar position', 'Top left'); up = part('helm'); check('the Helm moves', low[1] > .8 and up[1] < .1 and up[0] < low[0], (low, up))
    pick('Address bar position', 'Bottom'); narrow = part('page'); pick('Floating trail', ''); check('the trail floats and the page gets the whole width', part('page')[0] < .01 < narrow[0], (narrow, part('page')))
    pick('Floating trail', ''); n = len(V("[...document.querySelectorAll('.look-sky circle')].map(c=>1)")); pick('Star density', '25%'); check('fewer stars', len(V("[...document.querySelectorAll('.look-sky circle')].map(c=>1)")) * 4 == n, n)
    pick('Interface size', '125%'); big = part('helm'); check('the interface grows', big[3] > low[3] * 1.15, (low, big)); pick('Interface size', '100%')
    pick('Window buttons', 'Circles'); check('the window buttons', V("document.querySelector('.look-notch').dataset.winButtons") == 'Circles')
    pick('Glass', 'Off'); check('no glass', V("getComputedStyle(document.querySelector('.look-helm')).backdropFilter") == 'none')
    pick('Reduce motion', 'On'); pick('Address bar position', 'Top'); check('with reduced motion it is there at once', part('helm')[1] < .1, part('helm'))
    host.capture(os.path.join(ROOT, 'out', 'live', 'settings-page'), 1, 10)
    section('New tab'); pick('Clock and date', ''); check('the new tab without its clock', V("document.querySelector('.look-clock').getClientRects().length") == 0)
    check('nothing in the window moves by itself', V("document.querySelector('.look').getAnimations({subtree:true}).length") == 0)

    host.resize(0, 0, 1000, 760); time.sleep(.8)
    check('no room beside it: only the settings', V("getComputedStyle(document.querySelector('.settings-aside')).display") == 'none' and V("document.querySelector('.settings-content').scrollWidth<=document.querySelector('.settings-content').clientWidth"))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
