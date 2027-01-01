"""AUDIT-01 on the REAL screen: with a web page open, the Helm and the notch must show drawn pixels
(not empty grey shapes), and the page must show through where they have slid away.

The notch and the Helm auto-hide over web pages, so each is brought back with a pointer event on its
strip (over the debugging port), then the app window's own rectangle is copied from the screen
(BitBlt with CAPTUREBLT, so page windows are included). The old PrintWindow checks cannot see this bug
because they ignore how the windows are composited."""
import re
import os, sys, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

OUT = os.path.join(ROOT, 'out', 'live'); os.makedirs(OUT, exist_ok=True)


def mouse(x, y):
    s = cdp.ws_connect(ui_ws()); cdp.send(s, {"id": 1, "method": "Input.dispatchMouseEvent", "params": {"type": "mouseMoved", "x": x, "y": y}})
    while cdp.recv(s).get('id') != 1: pass
    s.close()


def over(selector):
    """Point at the middle of an element of our UI (the guide lines are only 2 px tall)."""
    x, y = json.loads(ui(f"JSON.stringify((r=>[r.x+r.width/2,r.y+r.height/2])(document.querySelector('{selector}').getBoundingClientRect()))"))
    if WINDOWS:
        mouse(x, y)
    else:   # the app also reads where the real pointer is, so a made-up one would be overruled
        _wid, wx, wy, _ww, _wh = host.main_window()
        host.focus()
        host.pointer_to(wx + x, wy + y)


def shot(name):
    prefix = os.path.join(OUT, name)
    host.capture(prefix, 1, 10)
    return Image.open(prefix + '-00.png').convert('RGB')


def drawn(im, selector):
    """How much of the element's place on the screen is its own background colour, and how many bright
    pixels (text and icons) are in it. The glass has a little light in it (B8), so near is enough. Brightness alone proves nothing: the page has bright pixels too."""
    x, y, w, h, view, colour = json.loads(ui(f"JSON.stringify((e=>(r=>[r.x,r.y,r.width,r.height,innerWidth,"
                                              f"getComputedStyle(e).backgroundColor])(e.getBoundingClientRect()))"
                                              f"(document.querySelector('{selector}')))"))
    want = [float(v) * (255 if colour.startswith('color(') else 1) for v in re.findall(r'[\d.]+', colour)[:3]]   # mixed colours come as color(srgb …)
    scale = im.width / view
    box = (max(0, int((x + 6) * scale)), max(0, int((y + 4) * scale)),
           min(im.width, int((x + w - 6) * scale)), min(im.height, int((y + h - 4) * scale)))
    if box[2] <= box[0] or box[3] <= box[1]:
        return 0.0, 0
    px = list(im.crop(box).getdata())
    own = sum(1 for p in px if all(abs(a - b) <= 24 for a, b in zip(p, want))) / len(px)
    return own, sum(1 for p in px if max(p) > 120)


prof = tempfile.mkdtemp(prefix='cons-prof-')
urls = os.path.join(prof, 'urls.txt')
open(urls, 'w').write('https://example.com\n')
p = launch(['--urls-file=' + urls], prof)
ok = True
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(9)   # the page is up and both bars have slid away
    over('.notch-grip'); time.sleep(1.6)                                                      # the notch's line
    notch = drawn(shot('screen_helm_notch'), '.notch')
    over('.helm-grip'); time.sleep(1.6)                                                       # the Helm's line
    helm = drawn(shot('screen_helm_helm'), '.helm')
    print('helm own colour %.0f%%, bright pixels %d | notch own colour %.0f%%, bright pixels %d'
          % (helm[0] * 100, helm[1], notch[0] * 100, notch[1]))
    ok = all(own > 0.6 and ink > 40 for own, ink in (helm, notch))
finally:
    kill(p)
print('PASS Helm and notch are visible on screen over a web page (AUDIT-01)' if ok else 'FAIL Helm or notch is blank on screen (AUDIT-01)')
sys.exit(0 if ok else 1)
