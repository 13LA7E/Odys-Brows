"""Q-12: two pages side by side: where they are, which one the address bar is about, the handle
between them, full screen, and every way it ends. Real clicks and a real drag on Linux."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

for n, c in (('red', '#a33'), ('blue', '#36a'), ('green', '#373')):
    open(os.path.join(site, n + '.html'), 'w').write(
        '<!doctype html><title>%s</title><body style="background:%s;height:100vh;margin:0;color:#fff;font:40px sans-serif">%s<input>'
        '<script>window.clicks=0;addEventListener("mousedown",()=>clicks++)</script>' % (n, c, n))
base = 'http://127.0.0.1:%d/' % SRV
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(''.join(base + n + '.html\n' for n in ('red', 'blue', 'green')))
SHOTS = os.environ.get('SHOTS')


def at(name):
    """Where a page is in the window: [left, width], or None when it is not seen."""
    w = page_ws('/%s.html' % name)
    if not w: return None
    r = ev(w, '[document.visibilityState, innerWidth, screenX]')
    return None if r[0] != 'visible' else [round(r[2] - ui('screenX')), r[1]]


seen = lambda: [n for n in ('red', 'blue', 'green') if at(n)]
active = lambda: V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url || ""').split('/')[-1].split('.')[0]
address = lambda: ui("document.querySelector('.helm-address')?.innerText || ''")
tab = lambda name: V("window.__uiState.tabs.find(t => (t.url || '').endsWith('/%s.html')).id" % name)
show = lambda name: (bridge({'type': 'show', 'view': tab(name)}), time.sleep(1.2))


def menu(name, label=None):
    ui("(() => { const i = window.__uiState.tabs.findIndex(t => (t.url || '').endsWith('/%s.html'));"
       "document.querySelectorAll('.rail-tab-btn')[i].dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, cancelable: true})); return 1 })()" % name)
    time.sleep(0.6)
    items = V("[...document.querySelectorAll('.tab-menu button')].map(b => b.textContent)")
    if label: ev(ui_ws(), "[...document.querySelectorAll('.tab-menu button')].find(b => b.textContent === '%s').click(); 1" % label, gesture=True)
    else: ui("document.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})); 1")
    time.sleep(1.5)
    return items


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('/green.html') and page_ws('/red.html'), 20); time.sleep(2)
    wide = ui('innerWidth')
    for n in ('green', 'blue', 'red'): show(n) # a page never shown yet calls itself visible
    show('red')
    check('one page has the whole area', at('red') == [56, wide - 56] and seen() == ['red'], [at('red'), wide])
    check('the tab you are on offers nothing to put beside itself', 'Open beside this page' not in menu('red'))
    menu('blue', 'Open beside this page')
    half = (wide - 56) / 2
    L, R = at('red'), at('blue')
    check('two pages, half each, with a gap', L and R and abs(L[1] - half + 4) <= 1 and abs(R[0] - 56 - half - 4) <= 1 and R[0] + R[1] == wide, [L, R])
    check('you stay on the page you were on', active() == 'red' and 'red.html' in address(), [active(), address()])
    check('the trail marks the one beside it', V("[...document.querySelectorAll('.rail-tab-btn')].map(b => b.getAttribute('aria-label'))")[1] == 'Tab 2, beside this page')
    if SHOTS and not WINDOWS: host.capture(os.path.join(SHOTS, 'split'), 1)
    if not WINDOWS:
        _w, wx, wy, _ww, _wh = host.main_window()
        host.click_at(wx + R[0] + 200, wy + 300); time.sleep(1.2)
        check('a click in the other page: it gets the click, and the address bar is about it', ev(page_ws('/blue.html'), 'clicks') == 1 and active() == 'blue' and 'blue.html' in address(), [ev(page_ws('/blue.html'), 'clicks'), active(), address()])
        check('...and both stay', at('red') == L and at('blue') == R)
        x, y = wx + R[0] - 4, wy + 400
        host.pointer_to(x, y); time.sleep(0.2); host._x('mousedown', '1')
        for k in range(1, 11): host.pointer_to(x + 20 * k, y); time.sleep(0.05)
        host._x('mouseup', '1'); time.sleep(0.8)
        L2, R2 = at('red'), at('blue')
        check('dragging the handle moves the edge of both', L2 and R2 and abs(L2[1] - L[1] - 200) <= 3 and abs(R2[0] - R[0] - 200) <= 3 and R2[0] + R2[1] == wide, [L2, R2])
        if SHOTS: host.capture(os.path.join(SHOTS, 'split-dragged'), 1)
    show('blue')
    bridge({'type': 'split-at', 'at': 9}); time.sleep(0.6)
    check('neither can be dragged away', at('blue')[1] >= 0.19 * (wide - 56), at('blue'))
    bridge({'type': 'split-at', 'at': 0.5}); time.sleep(0.6)
    ev(page_ws('/blue.html'), 'document.documentElement.requestFullscreen(); 1', gesture=True); time.sleep(2)
    check('full screen is for one page alone', at('blue')[1] >= wide and at('red') is None, [at('blue'), at('red')])
    ev(page_ws('/blue.html'), 'document.exitFullscreen(); 1'); time.sleep(2)
    check('...and afterwards both are back', at('red') == L and at('blue') == R, [at('red'), at('blue')])

    show('green')
    check('another tab has the whole area to itself', seen() == ['green'] and at('green') == [56, wide - 56], [seen(), at('green')])
    show('blue'); time.sleep(0.5)
    check('back to one of the two: both are there', seen() == ['red', 'blue'] and active() == 'blue', [seen(), active()])
    menu('green', 'Open beside this page')
    check('another one beside it takes the place of the first', seen() == ['blue', 'green'] and active() == 'blue', [seen(), active()])
    check('the menu offers to end it', 'End split view' in menu('green'))
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5)
    check('Settings has the whole area', seen() == [] and ui("!!document.querySelector('.settings-content') && !document.querySelector('.split-handle')"), seen())
    show('green'); check('(both again)', seen() == ['blue', 'green'])
    bridge({'type': 'close', 'view': tab('green')}); time.sleep(1.5)
    check('one closed: the other gets the room and the address bar', at('blue') == [56, wide - 56] and active() == 'blue', [at('blue') , active()])
    menu('red', 'Open beside this page'); check('(red beside blue)', seen() == ['red', 'blue'] and active() == 'blue')
    menu('blue', 'End split view')
    check('ended: the page you are on stays', seen() == ['blue'] and at('blue') == [56, wide - 56], [seen(), at('blue')])
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
