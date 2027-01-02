"""Both OSes: what a page keeps at its lower edge stands above the Helm while that is there, can be clicked, and is
back in its place, with nothing left behind, when the Helm has gone. Local pages, real pointer."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

LONG = '<div style="height:3000px">long</div><p id=last>the last line</p>'
BAR = 'position:fixed;left:0;right:0;bottom:0;height:60px;background:#246'
PAGES = {
    'banner': f'{LONG}<div id=it style="{BAR}"><button id=go onclick="window.hit=(window.hit||0)+1" style="position:absolute;left:50%;top:10px;width:120px;height:40px;margin-left:-60px">Accept</button></div>',
    'stack': f'{LONG}<div id=it style="{BAR}"><button id=go onclick="window.hit=1" style="position:absolute;left:50%;top:10px;width:120px;height:40px;margin-left:-60px">Bar</button></div>'
             '<div id=above style="position:fixed;left:30%;right:30%;bottom:64px;height:70px;background:#642"><button>Cookies</button></div>',
    'chat': '<body style="margin:0;height:100vh;display:flex;flex-direction:column"><div style="flex:1;overflow:auto"><div style="height:3000px">talk</div></div>'
            '<div id=it style="height:64px;background:#264"><input id=go onclick="window.hit=1" style="display:block;margin:10px auto;width:60%;height:40px"></div>',
    'sticky': f'<div style="height:3000px">long</div><div id=it style="position:sticky;bottom:0;height:60px;background:#426"><button id=go onclick="window.hit=1" style="display:block;margin:auto;width:120px;height:40px">Buy</button></div>',
    'late': f'{LONG}<script>setTimeout(()=>{{document.body.insertAdjacentHTML("beforeend",`<div id=it style="{BAR}"><button id=go onclick="window.hit=1" style="position:absolute;left:50%;top:10px;width:120px;height:40px;margin-left:-60px">Late</button></div>`)}},1500)</script>',
    'plain': f'{LONG}<div id=it style="position:fixed;inset:0;pointer-events:none"></div><div id=side style="position:fixed;left:0;top:0;bottom:0;width:120px;background:#333"><a href="#">side</a></div>',
    # A film over the whole window, in wrappers that have no height of their own.
    'film': '<style>html,body{margin:0;height:100%;background:#000}</style><div id=app><div><div><div id=v style="position:absolute;left:0;top:0;width:100%;height:100%;background:#25c"></div>'
            '<div id=it style="position:absolute;left:0;right:0;bottom:0;height:90px;background:#c32"><button id=go onclick="window.hit=1" style="display:block;margin:20px auto;width:120px;height:40px">Pause</button></div></div></div></div>',
    'film2': '<style>html,body{margin:0;height:100%;background:#000}</style><div id=app><div style="position:absolute;left:0;right:0;bottom:0;height:90px"><video id=v muted loop style="position:fixed;left:0;top:0;width:100%;height:100%;background:#25c"></video>'
             '<div id=it style="position:absolute;inset:0;background:#c32"><button id=go onclick="window.hit=1" style="display:block;margin:20px auto;width:120px;height:40px">Pause</button></div></div></div>',
    # A film's own page: its player's buttons stay where they are (owner, 2 Jan 2027).
    'player': '<style>html,body{margin:0;height:100%;background:#000}</style><video id=v style="position:fixed;left:0;top:0;width:100%;height:100%;background:#25c"></video>'
              '<div id=it style="position:fixed;left:0;right:0;bottom:0;height:90px;background:#c32"><button id=go>Pause</button></div>',
    'own': f'{LONG}<div id=it style="{BAR};translate:0 -3px"><button id=go>Own</button></div>',
}
for name, body in PAGES.items():
    open(os.path.join(site, f'{name}.html'), 'w').write(f'<!doctype html><title>{name}</title><meta name=viewport content="width=device-width">{body}')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
helm = lambda: ui("document.getElementById('app').dataset.helm")
# The Helm's upper edge where it stands, in the page's own pixels (the page starts at the window's top).
edge = lambda: ui("(()=>{const h=document.querySelector('.helm'),m=new DOMMatrixReadOnly(getComputedStyle(h).transform);return h.getBoundingClientRect().top-m.m42})()")
box = lambda w, sel: ev(w, f"(()=>{{const r=document.querySelector('{sel}').getBoundingClientRect();return [r.left,r.top,r.right,r.bottom].map(Math.round)}})()")
tall = lambda w: ev(w, 'innerHeight')
offset = lambda: ui("document.querySelector('.page').getBoundingClientRect().left")


def up(w, sel='#it'):
    return wait(lambda: box(w, sel)[3] <= edge() + 1, 5, 0.1)


def show(name):
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/{name}.html'})
    return wait(lambda: page_ws(f'/{name}.html'), 10, 0.2)


def reveal():
    """The Helm comes back for its edge, as with a hand."""
    real_cursor(400, 300); real_cursor(ui('innerWidth') / 2, -2)
    return wait(lambda: helm() == 'shown', 5, 0.1)


def rest(w, sel='#it', bottom=None):
    real_cursor(400, 300)
    wait(lambda: helm() == 'hidden', 12, 0.2); time.sleep(0.8)
    return box(w, sel)[3] == (bottom or tall(w))


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    for name in ('banner', 'stack', 'chat', 'sticky', 'late', 'film', 'film2'):
        w = show(name)
        wait(lambda: ev(w, "!!document.querySelector('#it')"), 5, 0.2)
        check(f'{name}: above the Helm', up(w), (box(w, '#it'), edge()))
        if name.startswith('film'): check(f'{name}: the film fills the window as before', box(w, '#v') == [0, 0, ev(w, 'innerWidth'), tall(w)], box(w, '#v'))
        if name == 'stack':
            check('stack: what stood on it still does', box(w, '#above')[3] <= box(w, '#it')[1], (box(w, '#above'), box(w, '#it')))
        b = box(w, '#go')
        real_cursor(offset() + (b[0] + b[2]) / 2, (b[1] + b[3]) / 2)
        _w, wx, wy, _ww, _wh = host.main_window(); dpi = ui('devicePixelRatio')
        host.click_at(int(wx + (offset() + (b[0] + b[2]) / 2) * dpi), int(wy + (b[1] + b[3]) / 2 * dpi))
        check(f'{name}: a click gets there', wait(lambda: ev(w, 'window.hit') == 1, 3, 0.1), ev(w, 'window.hit'))
        check(f'{name}: back in its place without the Helm', rest(w), (box(w, '#it'), tall(w), helm()))
        check(f'{name}: nothing of it is left', ev(w, "document.querySelector('#it').style.translate + '|' + document.querySelector('#it').style.transition") == '|')
        reveal()
        check(f'{name}: up again', up(w), (box(w, '#it'), edge()))
    # The end of a page.
    w = show('banner'); up(w)
    ev(w, 'scrollTo(0, 1e6)'); time.sleep(0.5)
    check('the last line can be pulled above the Helm and what stands there', box(w, '#last')[3] <= edge() + 1, (box(w, '#last'), edge()))
    at = ev(w, 'scrollY'); rest(w)
    check('the page does not move when the Helm goes', ev(w, 'scrollY') == at, (at, ev(w, 'scrollY')))
    # What is to be left alone.
    w = show('plain'); time.sleep(2)
    check('a bar at the side and a clear sheet stay', box(w, '#side')[3] == tall(w) and box(w, '#it')[3] == tall(w), (box(w, '#side'), box(w, '#it')))
    w = show('player'); time.sleep(2)
    check("a film's own page: the player's buttons stay where they are", helm() == 'shown' and box(w, '#it')[3] == tall(w), (helm(), box(w, '#it'), tall(w)))
    w = show('own'); time.sleep(2)
    check("a page's own shift is not touched", ev(w, "document.querySelector('#it').style.translate") == '0px -3px', ev(w, "document.querySelector('#it').style.translate"))
    # Full screen, and a Helm at the top.
    w = show('banner'); up(w)
    ev(w, 'document.documentElement.requestFullscreen()', True); time.sleep(2)
    check('full screen: in its place', box(w, '#it')[3] == tall(w), (box(w, '#it'), tall(w)))
    ev(w, 'document.exitFullscreen()', True); time.sleep(1.5)
    check('the page cannot tell who it is', ev(w, "Object.keys(window).filter(k=>/helm|odyssey|constell/i.test(k)).length") == 0)
    ui("document.getElementById('app').dataset.helmAt = 'top'"); rest(w); reveal(); time.sleep(0.8)
    check('with the Helm at the top nothing moves', box(w, '#it')[3] == tall(w), box(w, '#it'))
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
