"""L-08: bringing the hidden notch and Helm back by position on Linux, where the pointer is read
through XWayland. Real pointer. Also: leaving a guide line straight onto the page (Chromium reports
nothing then), and another program's window lying over ours. Linux only."""
import os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

COVER = '''import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk
w = Gtk.Window(title='cover'); w.fullscreen(); w.show_all(); print('up', flush=True); Gtk.main()
'''

open(os.path.join(site, 'one.html'), 'w').write('<!doctype html><title>one</title><body style="background:#a00">')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/one.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
cover = None


def bars():
    return ui("JSON.stringify([document.getElementById('app').dataset.notch,"
              "document.getElementById('app').dataset.helm])")


def to(x, y, wait_s=0.6):
    """Pointer to a point of the main window; negative counts from the far side."""
    _w, wx, wy, ww, wh = host.main_window()
    host.pointer_to(wx + (ww + x if x < 0 else x), wy + (wh + y if y < 0 else y))
    time.sleep(wait_s)


def centre(selector):
    r = json.loads(ui(f"JSON.stringify(document.querySelector('{selector}').getBoundingClientRect())"))
    return round(r['x'] + r['width'] / 2), round(r['y'] + r['height'] / 2)


def both_hidden():
    return wait(lambda: bars() == '["hidden","hidden"]', 9, 0.2)


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) == 2, 30)
    W, H = host.main_window()[3:]
    host.focus()
    to(W // 2, H // 2)
    check('both bars slide away over a page', both_hidden(), bars())

    to(W // 2, -1)
    check('the bottom edge brings the Helm back, not the notch', bars() == '["hidden","shown"]', bars())
    to(W // 2, H // 2, 1.8)
    check('and it goes again when the pointer leaves', bars() == '["hidden","hidden"]', bars())
    to(-2, 1)
    check('the top right corner brings the notch back, not the Helm', bars() == '["shown","hidden"]', bars())
    to(W // 2, H // 2, 1.4)
    check('and it goes again', bars() == '["hidden","hidden"]', bars())
    for name, at in (('top left', (100, 1)), ('bottom left', (100, -1)), ('right side', (-2, H // 2))):
        to(*at)
        check(f'the {name} edge brings nothing', bars() == '["hidden","hidden"]', bars())

    # The Helm slides down to hide: under a pointer resting just below it, that must not count
    # as hovering it, or it comes back up and goes down again for ever.
    to(W // 2, -1)
    to(W // 2, -18, 0)
    seen = []
    for _ in range(60):
        seen.append(json.loads(bars())[1])
        time.sleep(0.1)
    changes = sum(1 for a, b in zip(seen, seen[1:]) if a != b)
    check('a pointer resting just below the Helm does not make it bounce',
          changes <= 1 and seen[-1] == 'hidden', (changes, seen[-1]))

    # The guide lines are 2 px lines; jumping off one onto the page sends the UI no `pointerout`.
    for name, selector, index, settle in (('Helm', '.helm-grip', 1, 2.0), ('notch', '.notch-grip', 0, 1.6)):
        for i in range(3):
            to(W // 2, H // 2)
            both_hidden()
            gx, gy = centre(selector)
            to(gx, gy)
            shown = json.loads(bars())[index]
            to(W // 2, H // 2, settle)
            check(f'the {name} goes after jumping from its guide line onto the page, try {i + 1}',
                  shown == 'shown' and json.loads(bars())[index] == 'hidden', (shown, bars()))

    # Another program's window over ours: touching where our edge was must do nothing.
    to(W // 2, H // 2)
    both_hidden()
    cover = subprocess.Popen([sys.executable, '-c', COVER], env=dict(os.environ, GDK_BACKEND='wayland'),
                             stdout=subprocess.PIPE, text=True)
    check('another program is on top', cover.stdout.readline().strip() == 'up')
    time.sleep(2)
    for name, at in (('top right corner', (W - 2, 1)), ('bottom edge', (W // 2, H - 1))):
        host.pointer_to(*at); time.sleep(0.8)
        check(f'under another window, the {name} brings nothing', bars() == '["hidden","hidden"]', bars())
    cover.kill(); cover.wait(); cover = None
    time.sleep(1.5)
    to(W // 2, -1)
    check('with that window gone the edge works again', bars() == '["hidden","shown"]', bars())
finally:
    if cover:
        cover.kill()
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
