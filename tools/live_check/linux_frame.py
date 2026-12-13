"""L-07: our own window frame on Linux. Drag by the notch, double-click to maximise, resize from
every edge and corner (the page window covers three of them), the minimum size, the three window
buttons, and the window class and icon. Linux only."""
import os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

open(os.path.join(site, 'one.html'), 'w').write(
    '<!doctype html><title>one</title><body style="margin:0;background:#a00">'
    '<script>onclick=e=>document.title="clicked "+(innerWidth-e.clientX)</script>')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/one.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)


def x(*a):
    return subprocess.run(a, capture_output=True, text=True, timeout=30).stdout.strip()


def geo(wid):
    g = dict(l.split('=') for l in x('xdotool', 'getwindowgeometry', '--shell', wid).splitlines() if '=' in l)
    return tuple(int(g[k]) for k in ('X', 'Y', 'WIDTH', 'HEIGHT'))


def prop(wid, name):
    return x('xprop', '-id', wid, '-notype', name)


def page():
    return next(w[0] for w in host.windows() if w[0] != MAIN)


def follows():
    """The page window covers the main window except the rail."""
    mx, my, mw, mh = geo(MAIN)
    return wait(lambda: geo(page()) == (mx + RAIL, my, mw - RAIL, mh), 5, 0.2)


def maximized():
    return 'MAXIMIZED' in prop(MAIN, '_NET_WM_STATE')


def put():
    """A known normal size and place."""
    x('xdotool', 'windowsize', MAIN, '1280', '800')
    x('xdotool', 'windowmove', MAIN, '300', '150')
    wait(lambda: geo(MAIN) == (300, 150, 1280, 800) and follows(), 8, 0.2)
    time.sleep(0.5)
    return geo(MAIN)


def drag(x0, y0, dx, dy):
    """A real press, move and release. No `--sync` while the button is down: once KWin takes over
    a move or resize, the X server stops reporting the pointer and xdotool would wait for ever."""
    host.focus(); host.pointer_to(x0, y0); time.sleep(0.5)
    host._x('mousedown', '1'); time.sleep(0.15)
    for i in range(1, 9):
        host._x('mousemove', str(int(x0 + dx * i / 8)), str(int(y0 + dy * i / 8))); time.sleep(0.05)
    time.sleep(0.2); host._x('mouseup', '1'); time.sleep(0.8)


def rect(selector, index=0):
    return json.loads(ui(f"JSON.stringify((r=>[r.x,r.y,r.width,r.height])"
                         f"(document.querySelectorAll('{selector}')[{index}].getBoundingClientRect()))"))


def show_notch():
    """It slides away over web pages; its guide line brings it back."""
    mx, my, _, _ = geo(MAIN)
    gx, gy, gw, gh = rect('.notch-grip')
    host.pointer_to(mx + gx + gw / 2, my + gy + gh / 2)
    wait(lambda: rect('.notch')[1] == 0, 5, 0.2)
    time.sleep(0.4)


def notch_spot():
    """A part of the notch with no button on it."""
    show_notch()
    mx, my, _, _ = geo(MAIN)
    nx, _, _, nh = rect('.notch')
    return mx + nx + 2, my + nh / 2


def notch_button(index):
    show_notch()
    mx, my, _, _ = geo(MAIN)
    bx, by, bw, bh = rect('.notch-button', index)
    host.click_at(mx + bx + bw / 2, my + by + bh / 2)


def margins():
    """How far the page's pointer area stops short of its right, top and bottom edges."""
    w = page()
    _, _, width, height = geo(w)
    r = host.shape(w, 2)
    return (width - max(a + c for a, b, c, d in r), min(b for a, b, c, d in r),
            height - max(b + d for a, b, c, d in r))


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) == 2, 30)
    time.sleep(8)   # the page is up and both bars have slid away
    MAIN = host.main_window()[0]
    RAIL = geo(page())[0] - geo(MAIN)[0]

    for name, w in (('main', MAIN), ('page', page())):
        got = prop(w, 'WM_CLASS')
        check(f'{name} window has our window class', '"constellations", "Constellations"' in got, got)
    icon = x('xprop', '-id', MAIN, '-notype', '-len', '4000000', '-f', '_NET_WM_ICON', '32c', ' = $0+\\n',
             '_NET_WM_ICON')
    values = [int(v) for v in icon.split('=', 1)[-1].split(',') if v.strip().isdigit()]
    sizes, at = [], 0
    while at + 1 < len(values):
        w, h = values[at], values[at + 1]
        sizes.append((w, h, any(v >> 24 for v in values[at + 2:at + 2 + w * h])))
        at += 2 + w * h
    check('window icon: our 16 and 256 px pictures, not blank',
          {(16, 16, True), (256, 256, True)} <= set(sizes), sizes)

    start = put()
    sx, sy = notch_spot()
    drag(sx, sy, -160, 120)
    now = geo(MAIN)
    check('dragging the notch moves the window',
          now[2:] == start[2:] and -170 < now[0] - start[0] < -120 and 90 < now[1] - start[1] < 130, (start, now))
    check('the page moved with it', follows(), (geo(MAIN), geo(page())))

    # name: press at (window-relative; negative counts from the far side), move, expected size change
    edges = {
        'left': ((1, 400), (-80, 0), (1, 0)), 'right': ((-2, 400), (80, 0), (1, 0)),
        'top, over the rail': ((30, 1), (0, -80), (0, 1)), 'top, over the page': ((640, 1), (0, -80), (0, 1)),
        'bottom, over the rail': ((30, -2), (0, 80), (0, 1)), 'bottom, over the page': ((426, -2), (0, 80), (0, 1)),
        'top left corner': ((1, 1), (-80, -80), (1, 1)), 'top right corner': ((-2, 1), (80, -80), (1, 1)),
        'bottom left corner': ((1, -2), (-80, 80), (1, 1)), 'bottom right corner': ((-2, -2), (80, 80), (1, 1)),
    }
    for name, ((ex, ey), (dx, dy), (wider, taller)) in edges.items():
        mx, my, mw, mh = put()
        drag(mx + (mw + ex if ex < 0 else ex), my + (mh + ey if ey < 0 else ey), dx, dy)
        g = geo(MAIN)
        grew = (g[2] - mw, g[3] - mh)
        check(f'resize: {name}',
              (40 <= grew[0] <= 90 if wider else grew[0] == 0)
              and (40 <= grew[1] <= 90 if taller else grew[1] == 0) and follows(), (grew, g))

    mx, my, mw, mh = put()
    drag(mx + mw - 2, my + mh - 2, -700, -500)
    check('cannot be made smaller than 800x600', geo(MAIN)[2:] == (800, 600) and follows(), geo(MAIN))

    put()
    check('normal window: the page leaves a 4 px resize border', margins() == (4, 4, 4), margins())
    sx, sy = notch_spot()
    host.pointer_to(sx, sy); time.sleep(0.3)
    host._x('click', '--repeat', '2', '--delay', '80', '1')
    check('double-click on the notch maximises', wait(lambda: maximized() and geo(MAIN) == (0, 0, 1920, 1080), 5),
          geo(MAIN))
    check('maximised: the page fills it', follows(), geo(page()))
    check('maximised: no resize border', wait(lambda: margins() == (0, 0, 0), 5), margins())
    # (The outer 4 px of a page window never reach the page: CEF counts them as its own border.)
    host.click_at(1914, 500)
    check('maximised: a click 6 px from the screen edge reaches the page',
          wait(lambda: ev(page_ws('one.html'), 'document.title') == 'clicked 6', 5),
          ev(page_ws('one.html'), 'document.title'))
    time.sleep(1)
    sx, sy = notch_spot()
    host.pointer_to(sx, sy); time.sleep(0.3)
    host._x('click', '--repeat', '2', '--delay', '80', '1')
    check('double-click again restores', wait(lambda: not maximized() and geo(MAIN)[2:] == (1280, 800), 5),
          geo(MAIN))
    check('restored: the resize border is back', wait(lambda: follows() and margins() == (4, 4, 4), 5), margins())

    put()
    notch_button(1)
    check('maximise button', wait(maximized, 5) and follows(), geo(MAIN))
    time.sleep(1)
    notch_button(1)
    check('the same button restores', wait(lambda: not maximized(), 5) and follows(), geo(MAIN))

    put()
    notch_button(1)
    wait(maximized, 5); time.sleep(1.5)
    sx, sy = notch_spot()
    drag(sx, sy, -500, 200)
    check('dragging a maximised window by the notch restores it',
          wait(lambda: not maximized() and geo(MAIN)[2:] == (1280, 800), 5) and follows()
          and margins() == (4, 4, 4), (geo(MAIN), maximized()))

    put()
    notch_button(0)
    check('minimise button hides the window and its page', wait(lambda: not host.windows(), 8), host.windows())
    x('xdotool', 'windowactivate', MAIN)
    check('it comes back with its page', wait(lambda: len(host.windows()) == 2, 8) and follows(), host.windows())
    time.sleep(1)

    notch_button(2)
    check('close button ends the app', wait(lambda: p.poll() is not None, 20), p.poll())
    check('with a clean exit', p.poll() == 0, p.poll())
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
