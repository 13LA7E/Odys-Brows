"""Linux: a desktop with a panel at the top (a KDE or GNOME top bar). A page that goes full screen
must still cover the whole screen, panel strip included. The other checks have no panel, so this
one puts up its own: a dock window that reserves the top 44 pixels."""
import atexit, json, os, shutil, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

if WINDOWS:
    sys.exit('This check is for Linux.')

PANEL = 44
RED = (192, 0, 0)
open(os.path.join(site, 'full.html'), 'w').write(
    '<!doctype html><meta name=color-scheme content=light><title>Full</title>'
    '<style>html{background:#c00000}button{position:fixed;left:40px;top:40px;width:260px;height:40px}</style>'
    '<button id=full onclick="document.documentElement.requestFullscreen()">full</button>')
out = os.path.join(ROOT, 'out', 'live', 'panel')
os.makedirs(out, exist_ok=True)


def panel():
    """A layer-shell panel that reserves the top strip, which is what Plasma's panel is. (KWin on
    Wayland ignores the older X11 way of reserving screen space.) Returns its process."""
    if not shutil.which('qml6'):
        raise SystemExit('This check needs `qml6` (Qt declarative) and layer-shell-qt.')
    path = os.path.join(out, 'panel.qml')
    with open(path, 'w') as f:
        f.write("""import QtQuick
import QtQuick.Window
import org.kde.layershell 1.0 as LayerShell
Window {
    visible: true; width: 1920; height: %d; color: "#202020"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: %d
}
""" % (PANEL, PANEL))
    p = subprocess.Popen(['qml6', path], env=dict(os.environ, QT_QPA_PLATFORM='wayland'),
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(p.kill)
    return p


def screen(name):
    path = os.path.join(out, name + '.png')
    subprocess.run(['spectacle', '-b', '-n', '-f', '-o', path], timeout=40, capture_output=True)
    for _ in range(80):
        try:
            with Image.open(path) as im:
                return im.convert('RGB')
        except (OSError, SyntaxError):
            time.sleep(0.25)


def page(expr):
    return ev(page_ws('full.html'), expr)


def page_window():
    main = host.main_window()
    return [w for w in host.windows() if w[0] != main[0]][0]


def go_full():
    r = json.loads(page("JSON.stringify(document.getElementById('full').getBoundingClientRect())"))
    _wid, x, y, _w, _h = page_window()
    host.focus()
    host.pointer_to(x + r['x'] + 40, y + r['y'] + 15)
    time.sleep(0.2)
    host._x('click', '1')
    time.sleep(3)


def covers(label):
    shot = screen(label)
    w, h = shot.size
    full = page_window()
    check(f'{label}: the page window is the whole screen', full[1:] == (0, 0, w, h), full)
    # (not the middle: Chromium's "press Esc" bubble is there)
    at = [(w // 4, 5), (w // 4, PANEL + 5), (w // 2, h - 5), (5, 5)]
    seen = [shot.getpixel(p) for p in at]
    check(f'{label}: the page is what is seen, panel strip and bottom edge included',
          all(c == RED for c in seen), seen)


panel()
time.sleep(3)
top = screen('panel').getpixel((900, 5))
check('the test panel is at the top of the screen', top == (32, 32, 32), top)
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    bridge({'type': 'navigate', 'url': f'http://127.0.0.1:{SRV}/full.html'})
    wait(lambda: page_ws('full.html'), 10)
    time.sleep(2)
    for label, before in (('window', None), ('maximized', 'maximize-window')):
        if before:
            bridge({'type': before})
            time.sleep(2)
        main, usual = host.main_window(), page_window()
        if before:
            check('the maximized window is below the panel', main[2] == PANEL, main[1:])
        go_full()
        covers(f'full screen from a {label} window')
        host._x('key', '--clearmodifiers', 'Escape')
        time.sleep(3)
        check(f'{label}: Esc puts the window and the page back',
              host.main_window()[1:] == main[1:] and page_window()[1:] == usual[1:],
              (host.main_window()[1:], main[1:], page_window()[1:], usual[1:]))
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
