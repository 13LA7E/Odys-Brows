"""Both OSes (Q-52): the round corners of the Helm, the cards and the page itself are blended with the
page, not stepped. A window's shape has whole pixels only; the engine draws the pixels in between
(corners.rs). Looks at the real screen, over a white page."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

OUT = os.path.join(ROOT, 'out', 'live', 'corners' + os.environ.get('SCALE', '') + '-'); os.makedirs(os.path.dirname(OUT), exist_ok=True)
open(os.path.join(site, 'white.html'), 'w').write(
    '<!doctype html><title>white</title><body style="background:#fff;height:100vh;margin:0"><script>window.clicks=0;'
    'addEventListener("mousedown",()=>clicks++);window.paint=c=>document.body.style.background=c</script>')
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))


def mouse(x, y):
    s = cdp.ws_connect(ui_ws()); cdp.send(s, {"id": 1, "method": "Input.dispatchMouseEvent", "params": {"type": "mouseMoved", "x": x, "y": y}})
    while cdp.recv(s).get('id') != 1: pass
    s.close()


def over(selector):
    x, y = V(f"(r=>[r.x+r.width/2,r.y+r.height/2])(document.querySelector('{selector}').getBoundingClientRect())")
    if WINDOWS: mouse(x, y)
    else:
        _w, wx, wy, _ww, _wh = host.main_window()
        host.focus(); k = _ww / V('innerWidth'); host.pointer_to(wx + x * k, wy + y * k - 3); time.sleep(0.1); host.pointer_to(wx + x * k, wy + y * k)
    time.sleep(1.2)


def shot(name):
    host.capture(OUT + name, 1, 10)
    return Image.open(f'{OUT}{name}-00.png').convert('RGB')


def corner(im, box, radius, which, page, outside=False, first=0):
    """The pixels along one corner of a box (screen pixels), as (worst difference from the blended curve,
    how many pixels are a mix). `which`: tl, tr, bl or br. Rows above `first` are not on the screen."""
    x0, y0, x1, y1 = box
    n = int(radius + 0.999)
    ours = im.getpixel(((x0 + x1) // 2, y0 + 3)) if not outside else None
    worst = mixed = 0
    for j in range(n):
        for i in range(n):
            x = x0 + i if 'l' in which else x1 - 1 - i
            y = y0 + j if 't' in which else y1 - 1 - j
            d = ((radius - i - .5) ** 2 + (radius - j - .5) ** 2) ** .5
            share = max(0.0, min(1.0, radius + .5 - d))
            if share in (0.0, 1.0) or not first <= y < im.height: continue   # all theirs or all ours: there may be a button there
            if outside: share = 1 - share
            mine = ours or (0, 0, 0)
            got, want = im.getpixel((x, y)), [m * share + p * (1 - share) for m, p in zip(mine, page)]
            worst = max(worst, max(abs(a - b) for a, b in zip(got, want)))
            mixed += 0.05 < share < 0.95 and 12 < sum(got) / 3 < 243 and abs(sum(got) - sum(mine)) > 24
    return round(worst), mixed


def corners(im, selector):
    x, y, w, h, r, s = V("(e=>(b=>[b.x,b.y,b.width,b.height,Math.min(parseFloat(getComputedStyle(e).borderTopLeftRadius),b.height/2),"
                         f"devicePixelRatio])(e.getBoundingClientRect()))(document.querySelector('{selector}'))")
    box = [px(v * s) for v in (x, y, x + w, y + h)]
    return {c: corner(im, box, r * s, c, (255, 255, 255)) for c in ('tl', 'tr', 'bl', 'br')}


px = lambda v: int(v + .5)   # Python rounds halves to even
good = lambda found: all(worst <= 40 and mixed >= 8 for worst, mixed in found.values())
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/white.html\n')
EXTRA = [f'--force-device-scale-factor={os.environ["SCALE"]}'] if os.environ.get('SCALE') else []   # a screen at 125%, say
p = launch(EXTRA + [f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40)
    page = wait(lambda: page_ws('/white.html'), 15); time.sleep(5)
    over('.helm-grip')
    im = shot('helm')
    found = corners(im, '.helm')
    check('the corners of the address bar are blended with the page', good(found), found)
    s = V('devicePixelRatio')
    left = px(V("parseFloat(getComputedStyle(document.querySelector('#app')).getPropertyValue('--rail'))") * s)
    box = (left, 0, im.width, px(V('innerHeight') * s))   # may end a part of a pixel past the window
    found = {c: corner(im, box, 16 * s, c, (255, 255, 255), outside=True) for c in ('tl', 'bl')}
    check('so are the corners of the page', all(w <= 40 and m >= 4 for w, m in found.values()), found)
    ev(page, "paint('#0a0'); 1"); time.sleep(0.6)
    im = shot('green')
    x, y, w, h = V("(b=>[b.x,b.y,b.width,b.height])(document.querySelector('.helm').getBoundingClientRect())")
    edge = [im.getpixel((round(x * s) + i, round(y * s) + j)) for i in range(round(8 * s)) for j in range(round(26 * s))]
    mix = sum(40 < c[1] < 150 for c in edge)
    check('and follow the page when it changes colour', not any(min(c) > 120 for c in edge) and mix >= 8, (max(edge), mix))
    ev(page, "paint('#fff'); 1")

    ui("document.querySelector('.notch-shields').click(); 1")
    wait(lambda: ui("!!document.querySelector('.shields-popover')") is True, 5); time.sleep(1)
    found = corners(shot('card'), '.shields-popover')
    check('a card has smooth corners too', good(found), found)
    ui("document.querySelector('.notch-shields').click(); 1"); time.sleep(3)

    # Q-67: the corners were cut to the size the window had a moment ago, which could end the browser.
    # For scales up to 150%: at 175% a maximised window is 2 pixels off, at 200% the smallest one is taller than the screen.
    for i in range(24):
        bridge({'type': 'maximize-window'}); time.sleep((0.02, 0.15, 0.4)[i % 3])
    time.sleep(2)
    for name in ('one size', 'the other size'):
        check(f'the browser survives fast changes of size ({name})', p.poll() is None and bool(ui_ws()))
        s = V('devicePixelRatio'); im = shot('resized')
        left = px(V("parseFloat(getComputedStyle(document.querySelector('#app')).getPropertyValue('--rail'))") * s)
        # Windows: a maximised window goes on past the edges of the screen, and the picture with it, black there.
        frame = max(0, round((im.width - V('innerWidth') * s) / 2))
        first = next((y for y in range(frame + 3) if im.getpixel((im.width // 2, y)) == (255, 255, 255)), 0)
        box = (frame + left, frame, im.width - frame, frame + px(V('innerHeight') * s))
        found = {c: corner(im, box, 16 * s, c, (255, 255, 255), outside=True, first=first) for c in ('tl', 'bl')}
        check(f'and the page has its smooth corners again ({name})', all(d <= 40 and m >= 4 for d, m in found.values()), (im.size, box, first, found))
        bridge({'type': 'maximize-window'}); time.sleep(2)

    if not WINDOWS: over('.page'); 
    else: mouse(500, 200)
    time.sleep(5)
    im = shot('gone')
    hidden = V("document.querySelector('#app').dataset.helm")
    area = im.crop((left + round(20 * s), round(im.height * .5), im.width - 4, im.height - round(8 * s)))
    check('nothing of them stays behind when the bar slides away', hidden == 'hidden' and area.getextrema() == ((255, 255),) * 3, (hidden, area.getextrema()))
    check('no corner failed', 'could not be shaped' not in open(os.path.join(prof, 'stderr.txt')).read())
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True); srv.shutdown()
bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
