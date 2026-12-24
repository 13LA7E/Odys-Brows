"""Q-07: the top pill (notch) comes back every time you reach for it: a quick flick to the edge,
overshooting the window's top, the left end of a wide pill, after Settings, after moving the window.
Real pointer. Linux only (on Windows notch_autohide.py covers the edge itself)."""
import os, random, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
pill = lambda: ui("document.getElementById('app').dataset.notch")


def at(x, y):
    """A point of the main window; negative x counts from the right, y may be above the window."""
    _w, wx, wy, ww, _h = host.main_window()
    host.pointer_to(wx + (ww + x if x < 0 else x), max(0, wy + y))


def path(a, b, steps, back=False):
    """A moving hand: a point every 8 ms from `a` to `b` (and back), as a mouse sends them."""
    _w, wx, wy, ww, _h = host.main_window()
    points = [(a[0] + (b[0] - a[0]) * i / steps, a[1] + (b[1] - a[1]) * i / steps) for i in range(steps + 1)]
    if back:
        points += points[::-1]
    args = []
    for x, y in points:
        args += ['mousemove', str(int(wx + ww + x)), str(max(0, int(wy + y))), 'sleep', '0.008']
    host._x(*args)


def away():
    at(400, 300)
    return wait(lambda: pill() == 'hidden', 9, 0.1)


def returns(name, move):
    ok = away()
    time.sleep(0.3)
    move()
    check(name, ok and wait(lambda: pill() == 'shown', 1.2, 0.05), (ok, pill()))


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) == 2, 30)
    window = host.main_window()[0]
    host.focus()
    print('window', host.main_window()[1:])

    returns('resting on the corner', lambda: at(-60, 1))
    returns('the left end of the pill', lambda: at(-int(ui("document.querySelector('.notch').offsetWidth")) + 8, 2))

    def flick():
        path((-60, 200), (-60, 0), 8, back=True)
    for i in range(4):
        returns(f'a quick flick to the edge and back, try {i + 1}', flick)

    # A panel above the browser: the hand goes on into it, and the browser hears nothing from there.
    # Several speeds, from mice that report often and seldom (3 to 4 in 100 were lost, 24 Dec 2026).
    host._x('windowsize', '--sync', str(window), '1920', '1036')
    host._x('windowmove', '--sync', str(window), '0', '44')
    time.sleep(1.5)
    lost, moves, chance = [], 24, random.Random(24)
    for _ in range(moves):
        ms, hz, end = chance.choice((110, 180, 260, 550)), chance.choice((60, 125)), chance.choice((3, 12, 22, 40))
        ok = away()
        time.sleep(0.12)
        start, goal = (1920 - chance.randint(40, 700), chance.choice((150, 260, 420))), (1920 - chance.randint(30, 200), end)
        args, n = [], max(3, ms * hz // 1000)
        for i in range(n + 1):
            u = i / n
            u = u * u * u * (10 - 15 * u + 6 * u * u)
            args += ['mousemove', *(str(int(p0 + (p1 - p0) * u)) for p0, p1 in zip(start, goal)), 'sleep', str(1 / hz)]
        host._x(*args)
        if not (ok and wait(lambda: pill() == 'shown', 0.6, 0.05)):
            lost.append((ms, hz, start, goal))
    check(f'{moves} movements into a panel above the window', not lost, lost)

    # Smaller, and away from the top of the screen: a fast pointer leaves through the top.
    host._x('windowsize', '--sync', str(window), '900', '600')
    host._x('windowmove', '--sync', str(window), '150', '120')
    time.sleep(1.5)
    print('window', host.main_window()[1:])
    returns('after moving the window, resting on the corner', lambda: at(-60, 1))

    def overshoot():
        path((-160, 330), (-60, -90), steps)
    for steps in (6, 10, 16, 30):
        returns(f'overshooting the top of the window in {steps * 8} ms', overshoot)
    # The browser stops looking for a pointer that rests: the next movement must wake it in time.
    # Looking every 50 ms lost 13 of 120 of these (24 Dec 2026), being woken 0 of 120.
    late = []
    for i in range(20):
        away()
        if not wait(lambda: pill() == 'hidden', 4, 0.05):
            late.append('did not hide')
        time.sleep(1.6)
        path((-160, 330), (-60, -90), 5 + i % 3)
        if not wait(lambda: pill() == 'shown', 0.6, 0.02):
            late.append((5 + i % 3) * 8)
    check('20 quick movements, each after a rest (one may be late on a busy computer)', len(late) < 2, late)
    host.pointer_to(*[v + 40 for v in host.main_window()[1:3]]); time.sleep(0.2)
    check('...and it stays for the pointer to come back', pill() == 'shown', pill())

    # From Settings and back, with the pointer on the edge all the time.
    away()
    at(-60, 1); time.sleep(0.4)
    first = ui('window.__uiState.activeTab')
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.2)
    bridge({'type': 'show', 'view': first}); time.sleep(0.8)
    returns('after Settings and back', lambda: at(-60, 1))
    for i in range(3):
        bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.12)
        bridge({'type': 'show', 'view': first}); time.sleep(0.3)
        returns(f'after switching to Settings and back quickly, try {i + 1}', lambda: at(-60, 1))

    # And it does not come for a pointer that is only passing.
    away()
    at(200, 1); time.sleep(0.5)
    check('the top left brings nothing', pill() == 'hidden', pill())
    at(-60, 90); time.sleep(0.5)
    check('a pointer on the page below brings nothing', pill() == 'hidden', pill())
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
