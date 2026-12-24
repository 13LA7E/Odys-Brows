"""A desktop panel whose window reaches further down than the room it reserves (KDE's floating panels: 16
pixels, for the mouse) lies over the browser's top edge. The pointer is never seen there, and the pill must
come all the same, also for a slow hand (owner report, 24 Dec 2026). Linux only, needs kdialog."""
import os, random, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')
if not shutil.which('kdialog'):
    raise SystemExit('kdialog is not installed.')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
open(os.path.join(prof, 'panel.js'), 'w').write('''
function place(w) { if (("" + w.resourceClass).indexOf("kdialog") < 0) return;
  w.noBorder = true; w.keepAbove = true; w.frameGeometry = {x: 0, y: 0, width: 1920, height: 60}; }
workspace.windowList().forEach(place); workspace.windowAdded.connect(place);''')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
pill = lambda: ui("document.getElementById('app').dataset.notch")
panel = None
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) == 2, 30)
    window = host.main_window()[0]
    host._x('windowsize', '--sync', str(window), '1920', '1036')
    host._x('windowmove', '--sync', str(window), '0', '44')
    n = subprocess.run(['busctl', '--user', '--json=short', 'call', 'org.kde.KWin', '/Scripting', 'org.kde.kwin.Scripting', 'loadScript', 'ss',
                        os.path.join(prof, 'panel.js'), 'panel'], capture_output=True, text=True).stdout
    n = json.loads(n)['data'][0]
    subprocess.run(['busctl', '--user', 'call', 'org.kde.KWin', f'/Scripting/Script{n}', 'org.kde.kwin.Script', 'run'], capture_output=True)
    panel = subprocess.Popen(['kdialog', '--msgbox', 'panel'], env={**os.environ, 'QT_QPA_PLATFORM': 'wayland'}, stderr=subprocess.DEVNULL)
    time.sleep(3)
    host.focus()
    # The browser last hears of the pointer just below the panel.
    host.pointer_to(1700, 300); time.sleep(0.3)
    host._x(*[a for y in range(300, 20, -2) for a in ('mousemove', '1700', str(y), 'sleep', '0.002')])
    time.sleep(0.3)
    seen = ui('1') and host._x('getmouselocation')
    print('pointer as the X programs see it, really at y 22:', seen)
    check('the panel covers the top edge of the browser', 'y:22 ' not in seen + ' ', seen)

    lost, chance = [], random.Random(7)
    for i in range(24):
        host.pointer_to(700, 500)
        ok = wait(lambda: pill() == 'hidden', 9, 0.1)
        time.sleep(0.2)
        ms, end = (150, 400, 900, 1800)[i % 4], chance.choice((56, 50, 40, 20))
        start, goal = (1920 - chance.randint(40, 500), chance.choice((120, 200, 320))), (1920 - chance.randint(40, 190), end)
        args, steps = [], ms // 8
        for k in range(steps + 1):
            u = k / steps
            u = u * u * (3 - 2 * u)
            args += ['mousemove', *(str(int(a + (b - a) * u)) for a, b in zip(start, goal)), 'sleep', '0.008']
        host._x(*args)
        if not (ok and wait(lambda: pill() == 'shown', 0.8, 0.05)):
            lost.append((ms, end))
    check('24 movements up into the panel, fast and slow (one may be late on a busy computer)', len(lost) < 2, lost)
    # Back down on to the part of the pill that can be seen and reached.
    host._x('mousemove', '1800', '74'); time.sleep(1.5)
    check('it stays for the pointer to come down on to it', pill() == 'shown', pill())
    # A hand that stops on something in the page's own corner does not bring it.
    host.pointer_to(700, 500); wait(lambda: pill() == 'hidden', 9, 0.1)
    host._x(*[a for y in range(300, 78, -3) for a in ('mousemove', '1800', str(y), 'sleep', '0.008')])
    time.sleep(0.6)
    check('stopping on a button of the page near the corner brings nothing', pill() == 'hidden', pill())
finally:
    if panel:
        panel.kill()
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
