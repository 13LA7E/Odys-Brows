"""Both OSes (F1): the curves of the floating trail, the notch and the page are smooth at every size of
the interface, with every roundness, over light and dark pages. Each pixel along a curve is compared with
the ideal blend; before, the engine cut the notch and the page as if the interface were at 100%, and a
broken line of an older picture of the page showed in the gap. SCALE=1.25 for a scaled screen, else all."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

OUT = os.path.join(ROOT, 'out', 'live', 'sizes-'); os.makedirs(os.path.dirname(OUT), exist_ok=True)
open(os.path.join(site, 'white.html'), 'w').write(
    '<!doctype html><title>white</title><body style="background:#fff;height:100vh;margin:0"><script>window.paint=c=>document.body.style.background=c</script>')
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
BOX = "(e=>(b=>[b.x,b.y,b.right,b.bottom,parseFloat(getComputedStyle(e).%s)])(e.getBoundingClientRect()))(document.querySelector('%s'))"
px = lambda v: int(v + .5)


# Windows draws a line of its own around the window.
EDGE = 1 if os.name == 'nt' else 0


def off(im, box, r, which, page, ours, outside=False):
    """The worst difference from the ideal curve in the square around one corner."""
    x0, y0, x1, y1 = box; worst = 0
    for j in range(int(r + .999)):
        for i in range(int(r + .999)):
            x, y = (x0 + i if 'l' in which else x1 - 1 - i), (y0 + j if 't' in which else y1 - 1 - j)
            share = max(0., min(1., r + .5 - ((r - i - .5) ** 2 + (r - j - .5) ** 2) ** .5))
            if not (EDGE <= x < im.width - EDGE and EDGE <= y < im.height - EDGE) or share == 1: continue
            if outside: share = 1 - share
            worst = max(worst, max(abs(g - (o * share + p * (1 - share))) for g, o, p in zip(im.getpixel((x, y)), ours, page)))
    return round(worst)


def look(scale):
    prof = tempfile.mkdtemp(prefix='cons-prof-')
    open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/white.html\n')
    p = launch([f'--force-device-scale-factor={scale}', f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
    try:
        wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40)
        page = wait(lambda: page_ws('/white.html'), 15); time.sleep(3)
        for size, radius, float_ in (('100%', 'Default', True), ('110%', 'Round', True), ('110%', 'Default', False), ('125%', 'Round', True), ('90%', 'Sharp', False)):
            ui("(()=>{const s={...window.__uiState.settings,...%s};window.__uiState.settings=s;window.odysseyBridge(JSON.stringify({type:'save-settings',settings:s}));return 1})()"
               % json.dumps({'uiScale': size, 'radius': radius, 'floatingRail': float_, 'theme': 'Void', 'showGuideBar': False})); time.sleep(1)
            for name, colour in (('light', (255, 255, 255)), ('dark', (30, 30, 34))):
                ev(page, f"paint('rgb{colour}'); 1")
                ui("for (const k of ['rail', 'notch']) document.querySelector('#app').dataset[k] = 'shown'; 1"); time.sleep(.9)
                file = f'{scale}-{size[:-1]}-{radius}-{name}'; host.capture(OUT + file, 1, 10)
                im = Image.open(f'{OUT}{file}-00.png').convert('RGB'); k = V('devicePixelRatio'); z = int(size[:-1]) / 100
                found = {}
                b = V(BOX % ('borderBottomLeftRadius', '.notch')); box = [px(v * k) for v in b[:4]]
                found['notch'] = off(im, box, b[4] * z * k, 'bl', colour, (0, 0, 0))
                if float_:
                    b = V(BOX % ('borderTopLeftRadius', '.rail')); box = [px(v * k) for v in b[:4]]
                    edge = im.getpixel(((box[0] + box[2]) // 2, box[1]))
                    for c in ('tl', 'tr', 'bl', 'br'): found['trail ' + c] = off(im, box, b[4] * z * k, c, colour, edge)
                else:
                    b = V(BOX % ('borderTopLeftRadius', '.page')); box = [px(v * k) for v in b[:4]]
                    for c in ('tl', 'bl'): found['page ' + c] = off(im, box, b[4] * z * k, c, colour, (0, 0, 0), True)
                if max(found.values()) > 40: print(V('__overlayRects()'), V("document.querySelector('#app').style.cssText"), b, V("document.querySelector('.rail').getAnimations().length"))
                check(f'screen at {scale}, interface {size}, {radius}, {name} page: smooth', max(found.values()) <= 40, found)
    finally:
        kill(p); shutil.rmtree(prof, ignore_errors=True)


try:
    for s in ([os.environ['SCALE']] if os.environ.get('SCALE') else ['1'] if os.name == 'nt' else ['1', '1.25', '1.5', '2']): look(s)   # Windows: our side asks the system, which the switch doesn't change
finally:
    srv.shutdown()
bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
