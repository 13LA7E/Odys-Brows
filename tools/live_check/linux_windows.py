"""L-05: page windows under KWin. Each tab is its own window on top of the main one (D-017, D-030);
this checks that it stays in the right place and order through move, resize, maximise, minimise,
tab switching and another program's window, that typing reaches it, and that the desktop does not
animate it. Linux only."""
import os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
# Desktop animations 20 times slower, in this test session only, so a picture can catch one.
host.enter_private_session({'kdeglobals': '[KDE]\nAnimationDurationFactor=20\n'})
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

for n, colour in (('one', '#a00'), ('two', '#00a'), ('three', '#070')):
    open(os.path.join(site, n + '.html'), 'w').write(
        f'<!doctype html><title>{n}</title><body style="background:{colour}">'
        '<input id=f style="position:fixed;left:40px;top:40px;width:300px;height:40px">')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(
    f'http://127.0.0.1:{SRV}/one.html\nhttp://127.0.0.1:{SRV}/two.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
other = None


def x(*a):
    return subprocess.run(a, capture_output=True, text=True, timeout=30).stdout.strip()


def geo(wid):
    g = dict(l.split('=') for l in x('xdotool', 'getwindowgeometry', '--shell', wid).splitlines() if '=' in l)
    return tuple(int(g[k]) for k in ('X', 'Y', 'WIDTH', 'HEIGHT'))


def visible():
    return [w[0] for w in host.windows()]


def stacking():
    """Window ids from bottom to top, as decimal strings (xdotool's form)."""
    line = x('xprop', '-root', '_NET_CLIENT_LIST_STACKING').split('#', 1)[-1]
    return [str(int(i.strip(), 16)) for i in line.split(',') if i.strip().startswith('0x')]


def pages():
    return [w for w in visible() if w != MAIN]


def follows(what):
    """Exactly one page window, covering the main window except the rail."""
    def ok():
        ps = pages()
        if len(ps) != 1:
            return None
        mx, my, mw, mh = geo(MAIN)
        got = geo(ps[0])
        return got if got == (mx + RAIL, my, mw - RAIL, mh) else None
    got = wait(ok, 6, 0.2)
    check(what, got, got or {'main': geo(MAIN), 'pages': [geo(w) for w in pages()]})


def tab_ids():
    return json.loads(ui('JSON.stringify(window.__uiState.tabs.map(t=>t.id))'))


def type_into(sub, text):
    ps = pages()
    px, py, _w, _h = geo(ps[0])
    host.click_at(px + 190, py + 60); time.sleep(0.4)
    host.type_text(text); time.sleep(0.6)
    return ev(page_ws(sub), 'document.getElementById("f").value')


def window_type(wid):
    return x('xprop', '-id', wid, '_NET_WM_WINDOW_TYPE').split('= ', 1)[-1]


def middle(name):
    """The page's colour half a second or so after `what` happened, and once it has settled."""
    from PIL import Image
    prefix = os.path.join(ROOT, 'out', 'live', name)
    host.capture(prefix + '-moving', 1, 10)
    time.sleep(6)
    host.capture(prefix + '-still', 1, 10)
    spots = [(RAIL + 4, 4), (640, 400), (1270, 790)]   # a zoom or fade changes at least one
    pictures = [Image.open(f'{prefix}-{k}-00.png').convert('RGB') for k in ('moving', 'still')]
    return [[im.getpixel(s) for s in spots] for im in pictures]


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40)
    wait(lambda: page_ws('/one.html') and len(host.windows()) >= 2, 20)
    time.sleep(3)
    host.load_desktop_effects()
    MAIN = host.main_window()[0]
    mx, my, mw, mh = geo(MAIN)
    RAIL = geo(pages()[0])[0] - mx
    check('the page starts beside the rail', 40 <= RAIL <= 320, RAIL)
    follows('page fills the window beside the rail at start')
    check('page windows are utility windows, the main window a normal one',
          window_type(pages()[0]).endswith('_UTILITY') and window_type(MAIN).endswith('_NORMAL'),
          [window_type(pages()[0]), window_type(MAIN)])

    ids = tab_ids()
    bridge({'type': 'show', 'view': ids[1]}); time.sleep(0.3)
    moving, still = middle('switch')
    check('a tab switch is not animated', moving == still and still[1] == (0, 0, 170), [moving, still])
    bridge({'type': 'show', 'view': ids[0]}); time.sleep(8)
    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/three.html' % SRV}); time.sleep(1.5)
    moving, still = middle('new-tab')
    check('opening a tab is not animated', moving == still and still[1] == (0, 119, 0), [moving, still])
    check('the new tab is a utility window too', window_type(pages()[0]).endswith('_UTILITY'), window_type(pages()[0]))
    bridge({'type': 'close', 'view': tab_ids()[-1]}); time.sleep(1.5)
    bridge({'type': 'show', 'view': ids[0]}); time.sleep(1.5)
    errors = open(os.path.join(prof, 'stderr.txt')).read()
    check('no page window failed to be marked', 'could not be marked' not in errors)

    x('xdotool', 'windowmove', '--sync', MAIN, '300', '150')
    follows('page follows a move')
    x('xdotool', 'windowsize', '--sync', MAIN, '1500', '900')
    follows('page follows a bigger size')
    x('xdotool', 'windowsize', MAIN, '900', '650'); time.sleep(1)
    follows('page follows a smaller size')
    x('xdotool', 'windowsize', MAIN, '400', '300'); time.sleep(1)
    check('the window cannot shrink below 800x600', geo(MAIN)[2:] == (800, 600), geo(MAIN))
    follows('page fits the smallest window')
    x('xdotool', 'windowsize', MAIN, '1280', '800'); time.sleep(1)

    bridge({'type': 'maximize-window'}); time.sleep(1.5)
    check('maximise fills the screen', geo(MAIN)[2:] == (1920, 1080), geo(MAIN))
    follows('page follows maximise')
    bridge({'type': 'maximize-window'}); time.sleep(1.5)
    check('restore goes back', geo(MAIN)[2:] == (1280, 800), geo(MAIN))
    follows('page follows restore')

    bridge({'type': 'minimize-window'}); time.sleep(1.5)
    check('minimise hides the window and its page', visible() == [], visible())
    x('xdotool', 'windowactivate', '--sync', MAIN); time.sleep(1.5)
    check('bringing it back shows both', MAIN in visible() and len(pages()) == 1, visible())
    follows('page is in place after minimise')

    first, second = tab_ids()[:2]
    one = pages()[0]
    bridge({'type': 'show', 'view': second}); time.sleep(1.2)
    check('switching tabs shows only the other page', len(pages()) == 1 and pages()[0] != one, pages())
    follows('the second page is in place')
    two = pages()[0]
    check('typing reaches the second tab', type_into('/two.html', 'beta') == 'beta')
    bridge({'type': 'show', 'view': first}); time.sleep(1.2)
    check('switching back shows the first page again', pages() == [one], pages())
    check('typing reaches the first tab', type_into('/one.html', 'alpha') == 'alpha')

    host.click_at(geo(MAIN)[0] + RAIL // 2, geo(MAIN)[1] + 420); time.sleep(0.8)   # empty rail
    order = stacking()
    check('a click on the rail keeps the page above the main window',
          order.index(pages()[0]) > order.index(MAIN), order)

    env = dict(os.environ, QT_QPA_PLATFORM='xcb')
    other = subprocess.Popen(['kdialog', '--title', 'another program', '--msgbox', 'on top'], env=env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    dlg = x('timeout', '20', 'xdotool', 'search', '--sync', '--onlyvisible', '--name', 'another program').split()[0]
    x('xdotool', 'windowactivate', '--sync', dlg); time.sleep(1)
    order = stacking()
    check("another program's window goes above the page", order.index(dlg) > order.index(pages()[0]), order)
    x('xdotool', 'windowactivate', '--sync', MAIN); time.sleep(1)
    order = stacking()
    check('activating the browser brings the window and its page up',
          order.index(pages()[0]) > order.index(MAIN) > order.index(dlg), order)
    other.kill(); other.wait(); other = None

    bridge({'type': 'open', 'url': ''}); time.sleep(1.5)
    check('a new-tab page has no page window over it', pages() == [], pages())
    bridge({'type': 'show', 'view': second}); time.sleep(1.2)
    check('back to a web tab', pages() == [two], pages())
    bridge({'type': 'close', 'view': second}); time.sleep(1.5)
    check('closing a tab removes its window', two not in visible(), visible())

finally:
    if other:
        other.kill()
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
