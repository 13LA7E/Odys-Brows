"""L-06: the holes cut into page windows (X SHAPE), so the notch, the Helm and cards show over web
pages and can be used there. Real pointer, clicks and keys; pixels read from a picture of the
window. Linux only."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')
from PIL import Image

RED, BLUE = (204, 0, 0), (0, 0, 204)
for n, c in (('red', '#c00'), ('blue', '#00c')):
    open(os.path.join(site, n + '.html'), 'w').write(
        f'<!doctype html><title>{n}</title><body style="background:{c};height:100vh;margin:0">'
        '<script>window.clicks=0;addEventListener("mousedown",()=>clicks++)</script>')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/red.html\nhttp://127.0.0.1:{SRV}/blue.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
OUT = os.path.join(ROOT, 'out', 'live', 'holes-')


def picture(name):
    host.capture(OUT + name, 1, 10)
    return Image.open(f'{OUT}{name}-00.png').convert('RGB')


def rect(selector):
    """An element of our UI, as (left, top, width, height) in the window."""
    r = ui(f"JSON.stringify((e=>e&&e.getBoundingClientRect())(document.querySelector('{selector}')))")
    r = json.loads(r) if isinstance(r, str) else None
    return r and (round(r['x']), round(r['y']), round(r['width']), round(r['height']))


def hover(x, y):
    _w, wx, wy, _ww, _wh = host.main_window()
    host.pointer_to(wx + x, wy + y - 3); time.sleep(0.1)
    host.pointer_to(wx + x, wy + y); time.sleep(1.2)


def click(x, y):
    _w, wx, wy, _ww, _wh = host.main_window()
    host.click_at(wx + x, wy + y); time.sleep(1.0)


def page_shape():
    """Rectangles in the shape of the page window that is up."""
    main = host.main_window()[0]
    ps = [w[0] for w in host.windows() if w[0] != main]
    return host.shape_rects(ps[0]) if len(ps) == 1 else 0


def centre(r):
    return r[0] + r[2] // 2, r[1] + r[3] // 2


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40)
    red = wait(lambda: page_ws('/red.html'), 15)
    time.sleep(5)   # the notch and Helm slide away a few seconds after a page appears
    W, H = host.main_window()[3:]
    im = picture('start')
    check('left corners of the page are rounded',
          im.getpixel((57, 1)) != RED and im.getpixel((57, H - 2)) != RED and im.getpixel((80, 4)) == RED,
          [im.getpixel((57, 1)), im.getpixel((57, H - 2))])
    check('right corners are square', im.getpixel((W - 1, H - 1)) == RED, im.getpixel((W - 1, H - 1)))
    check('the page fills the middle and the corner under the hidden notch',
          im.getpixel((W // 2, H // 2)) == RED and im.getpixel((W - 100, 20)) == RED)

    grip = rect('.helm-grip')
    check('the Helm guide line shows through', grip and im.getpixel(centre(grip)) != RED, grip)
    hover(*centre(grip))
    helm = rect('.helm')
    im = picture('helm')
    hx, hy, hw, hh = helm
    check('hovering the line brings the Helm up', hy + hh <= H and hy > H // 2, helm)
    check('the Helm shows over the page', all(im.getpixel(s) != RED for s in (
        (hx + 30, hy + hh // 2), (hx + hw // 2, hy + 6), (hx + hw - 30, hy + hh // 2))), helm)
    check('its rounded corners leave the page', im.getpixel((hx + 1, hy + 1)) == RED, im.getpixel((hx + 1, hy + 1)))
    check('the page is whole around it', im.getpixel((hx - 6, hy + hh // 2)) == RED and im.getpixel((hx + hw // 2, hy - 30)) == RED)

    # Leave by way of the Helm: straight from the 2 px guide line Chromium reports no leave (L-08).
    hover(*centre(helm)); hover(W // 2, H // 3); time.sleep(5)
    im = picture('helm-gone')
    check('when the Helm slides away the page is whole there again',
          im.getpixel((hx + hw // 2, hy + hh // 2)) == RED, im.getpixel((hx + hw // 2, hy + hh // 2)))
    hover(*centre(grip))

    address = rect('.helm-address')
    click(*centre(address))
    focused = ui('document.activeElement && document.activeElement.className')
    check('a real click in the hole reaches the Helm', focused == 'helm-input', focused)
    host.type_text('zzz'); time.sleep(1)
    typed = ui("document.querySelector('.helm-input').value")
    check('typing goes into the address field', typed.startswith('zzz'), typed)
    check('the page stays shaped while the Helm has the keyboard', page_shape() > 1, page_shape())
    host.press('Escape'); time.sleep(0.5)

    click(W // 2, H // 3)
    check('a click beside the Helm reaches the page', ev(red, 'clicks') == 1, ev(red, 'clicks'))
    check('the page stays shaped when the keyboard goes back to it', page_shape() > 1, page_shape())

    time.sleep(4)
    ngrip = rect('.notch-grip')
    hover(*centre(ngrip))
    notch = rect('.notch')
    im = picture('notch')
    nx, ny, nw, nh = notch
    check('hovering the top line brings the notch down', ny == 0 and nh >= 30, notch)
    check('the notch shows over the page', im.getpixel((nx + 8, 4)) != RED and im.getpixel((W - 4, 4)) != RED, notch)
    check('the page continues beside and under it', im.getpixel((nx - 6, 10)) == RED and im.getpixel((W - 60, nh + 6)) == RED)
    check('its bottom left corner is rounded', im.getpixel((nx + 1, nh - 1)) == RED, im.getpixel((nx + 1, nh - 1)))

    maximise = json.loads(ui("JSON.stringify([...document.querySelectorAll('.notch button')].map(b=>{const r=b.getBoundingClientRect();return [b.getAttribute('aria-label')||b.title||'',Math.round(r.x+r.width/2),Math.round(r.y+r.height/2)]}))"))
    button = [b for b in maximise if 'aximi' in b[0] or 'estore' in b[0]]
    check('the notch has a maximise button', button, maximise)
    click(button[0][1], button[0][2]); time.sleep(1)
    W2, H2 = host.main_window()[3:]
    check('a real click on a notch button works', (W2, H2) == (1920, 1080), (W2, H2))
    time.sleep(5)
    im = picture('maximised')
    check('the shape follows the new size',
          im.getpixel((W2 - 2, H2 - 2)) == RED and im.getpixel((57, H2 - 2)) != RED
          and im.getpixel((W2 - 100, 20)) == RED, [im.getpixel((W2 - 2, H2 - 2)), im.getpixel((57, H2 - 2))])
    bridge({'type': 'maximize-window'}); time.sleep(2)

    def shows(selector, name):
        card = wait(lambda: rect(selector), 8)
        time.sleep(1.2)
        card = rect(selector)
        im = picture(name)
        ok = bool(card) and all(im.getpixel(s) != RED for s in (
            (card[0] + card[2] // 2, card[1] + 8), (card[0] + card[2] // 2, card[1] + card[3] // 2),
            (card[0] + card[2] // 2, card[1] + card[3] - 8)))
        return ok, card

    hover(*centre(rect('.notch-grip')))
    shields = [b for b in json.loads(ui("JSON.stringify([...document.querySelectorAll('.notch button')].map(b=>{const r=b.getBoundingClientRect();return [b.getAttribute('aria-label')||'',Math.round(r.x+r.width/2),Math.round(r.y+r.height/2)]}))")) if b[0].startswith('Shields')]
    click(shields[0][1], shields[0][2])
    ok, card = shows('.shields-popover', 'shields')
    check('the shields card shows over the page', ok, card)
    click(shields[0][1], shields[0][2]); time.sleep(1)

    ev(red, 'navigator.geolocation.getCurrentPosition(()=>{},()=>{}); 1', gesture=True)
    ok, card = shows('.permission-card', 'permission')
    check('a permission request shows over the page', ok, card)
    block = json.loads(ui("JSON.stringify([...document.querySelectorAll('.permission-card button')].map(b=>{const r=b.getBoundingClientRect();return [b.textContent,Math.round(r.x+r.width/2),Math.round(r.y+r.height/2)]}))"))
    refuse = [b for b in block if b[0].strip().lower() in ('block', 'deny', "don't allow")]
    check('its buttons can be clicked', refuse, block)
    if refuse:
        click(refuse[0][1], refuse[0][2]); time.sleep(1.5)
        check('answering it closes the card and the page is whole', rect('.permission-card') is None and page_shape() > 1,
              rect('.permission-card'))

    ids = json.loads(ui('JSON.stringify(window.__uiState.tabs.map(t=>t.id))'))
    bridge({'type': 'show', 'view': ids[1]}); time.sleep(5)
    im = picture('second-tab')
    check('the second tab has the same shape',
          im.getpixel((W // 2, H // 2)) == BLUE and im.getpixel((57, 1)) != BLUE and im.getpixel(centre(rect('.helm-grip'))) != BLUE,
          [im.getpixel((W // 2, H // 2)), im.getpixel((57, 1))])
    shapes = []
    for view in (ids[0], ids[1], ids[0], ids[1]):   # each window has been hidden before
        bridge({'type': 'show', 'view': view}); time.sleep(0.25)
        shapes.append(page_shape())
    check('a tab that is shown again is shaped at once', all(n > 1 for n in shapes), shapes)
    _w, wx, wy, _ww, _wh = host.main_window()
    host._x('windowsize', host.main_window()[0], '1000', '700'); time.sleep(0.8)
    check('a resized window is shaped', page_shape() > 1, page_shape())
    def watcher_ticks():
        """How often the thread that keeps the shapes (see x11.rs) has woken up."""
        for pid in host.app_pids():
            try:
                for tid in os.listdir(f'/proc/{pid}/task'):
                    base = f'/proc/{pid}/task/{tid}/'
                    if open(base + 'comm').read().strip() == 'x11-shapes':
                        status = open(base + 'status').read()
                        return int(status.split('voluntary_ctxt_switches:')[1].split()[0])
            except OSError:
                pass
        return None

    time.sleep(8)   # the bars slide away a few seconds after a change: let that finish
    before = watcher_ticks(); time.sleep(10); after = watcher_ticks()
    check('the shape watcher sleeps when nothing changes', before is not None and after == before, [before, after])
    errors = open(os.path.join(prof, 'stderr.txt')).read()
    check('no page window failed to be shaped or marked', 'could not be' not in errors)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
