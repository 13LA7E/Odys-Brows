"""Linux (Q-74): two real windows stay two in KDE's Overview, Alt+Tab and the taskbar while a video covers the
screen, on one screen of two. See `linux_overview_once.py`."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
from kwin_windows import *
os.environ.update(ALLOW)
host.enter_private_session(desktop_keys=True, screens=2)
from scenario import *

out = os.environ.get('SHOTS') or os.path.join(ROOT, 'out', 'live', 'overview-two')
os.makedirs(out, exist_ok=True)
shot = lambda name: os.path.join(out, name + '.png')
subprocess.run(['ffmpeg', '-loglevel', 'error', '-f', 'lavfi', '-i', 'color=c=0xd00000:s=640x360:r=25:d=20', '-c:v', 'libvpx', '-b:v', '300k', os.path.join(site, 'v.webm')], check=True)
open(os.path.join(site, 'video.html'), 'w').write('<!doctype html><title>A video</title><body style="margin:0;background:#046"><video id=v src=v.webm muted loop autoplay controls width=640 style="display:block"></video>'
    '<script>keys=[];onkeydown=e=>keys.push(e.key)</script>')
RED = lambda c: c[0] > 150 and c[1] < 60 and c[2] < 60
share = lambda im, box: (lambda d: sum(RED(c) for c in zip(*[iter(d)] * 3)) / (len(d) / 3))(im.crop(box).resize((192, 108)).tobytes())
LEFT, RIGHT = (0, 0, 1920, 800), (1920, 0, 3840, 800)   # above the video's controls
PORT2 = PORT + 111


def of(port, sub):
    for t in json.load(urllib.request.urlopen(f'http://127.0.0.1:{port}/json')):
        if t.get('type') == 'page' and sub in t.get('url', ''): return t['webSocketDebuggerUrl']


page = lambda e, port=PORT, gesture=False: ev(of(port, 'video.html'), e, gesture)
mains = lambda: [w for w in windows() if not w['owner']]


def listed(when, n):
    ws = windows()
    for name, there in (('Overview', in_overview), ('Alt+Tab', in_switcher)):
        got = [w['caption'] for w in ws if there(w)]
        check(f'{when}: {n} in {name}', len(got) == n and all(got), got)
    got = taskbar()
    check(f'{when}: {n} in the taskbar', len(got) == n and all(got), got)


p = launch([], tempfile.mkdtemp(prefix='cons-prof-'))
try:
    wait(lambda: ui_ws() and ui('!!window.__uiState?.settings') is True, 30, 0.2); time.sleep(1)
    load_overview()
    first = mains()[0]
    host.launch([f'--remote-debugging-port={PORT2}', '--private'], tempfile.mkdtemp(prefix='cons-prof-'))
    wait(lambda: len(mains()) == 2 and of(PORT2, 'odyssey-ui'), 30, 0.2); time.sleep(1.5)
    second = [w for w in mains() if w['internalId'] != first['internalId']][0]
    for port in (PORT, PORT2):
        ev(of(port, 'odyssey-ui'), "window.odysseyBridge(JSON.stringify({type:'open',url:'http://127.0.0.1:%d/video.html'}));1" % SRV)
        wait(lambda: page('v.readyState', port) == 4, 10, 0.2)
    # The private one goes to the second screen.
    script("const w = workspace.stackingOrder.find((w) => String(w.internalId) === '%s'); w.frameGeometry = {x: 2000, y: 60, width: 1280, height: 800}" % second['internalId'], answer=False); time.sleep(1.5)
    check('a window on each screen', sorted(w['screen'] for w in mains()) == ['Virtual-0', 'Virtual-1'], [(w['screen'], w['at']) for w in windows()])
    listed('two windows', 2)
    start = {w['internalId']: w['at'] for w in windows()}

    page("v.requestFullscreen()", PORT2, True); wait(lambda: sum(w['fullScreen'] for w in windows()) == 2, 5, 0.1); time.sleep(2)
    im = screen(shot('second-screen'))
    check('private window on the second screen: its video fills that one only', share(im, RIGHT) > 0.9 and share(im, LEFT) < 0.2, (round(share(im, LEFT), 2), round(share(im, RIGHT), 2)))
    listed('private, full screen', 2)
    im = overview(shot('second-screen-overview'))
    check('the Overview shows it once, on its own screen', 0.38 < share(im, (1920, 0, 3840, 1080)) < 0.7, round(share(im, (1920, 0, 3840, 1080)), 2))

    page("v.requestFullscreen()", PORT, True); wait(lambda: sum(w['fullScreen'] for w in windows()) == 4, 5, 0.1); time.sleep(2)
    im = screen(shot('both-full'))
    check('a video on each screen', share(im, LEFT) > 0.9 and share(im, RIGHT) > 0.9)
    listed('both full screen', 2)

    # Alt+Tab goes from one to the other, not from a page to the window it belongs to. (The first one after a click
    # into a page may stay: KWin goes by the windows it lists, and the click was in one it does not. Q-75, 0.2.1 too.)
    host._x('key', 'alt+Tab'); time.sleep(0.9)
    active = lambda: [w['owner'] or w['internalId'] for w in windows() if w['active']]
    seen = []
    for _ in range(4): seen += active(); host._x('keydown', 'alt'); time.sleep(0.1); host._x('key', 'Tab'); time.sleep(0.3); host._x('keyup', 'alt'); time.sleep(0.8)
    check('Alt+Tab goes to the other window each time', len(seen) == 4 and seen[0] != seen[1] and seen[:2] == seen[2:], seen)
    who = active()
    page('keys.length=0', PORT); page('keys.length=0', PORT2); host._x('key', 'a'); time.sleep(0.3)
    got = [page('keys.join()', PORT), page('keys.join()', PORT2)]
    check('and the keyboard goes along, to the video', got == (['a', ''] if who == [first['internalId']] else ['', 'a']), (got, who == [first['internalId']]))

    for port in (PORT, PORT2): page('document.exitFullscreen()', port)
    time.sleep(1.5)
    check('both back where they were', {w['internalId']: w['at'] for w in windows()} == start, [w['at'] for w in windows()])

    # Both on one screen: two pictures in the Overview, one of them the video.
    script("const w = workspace.stackingOrder.find((w) => String(w.internalId) === '%s'); w.frameGeometry = {x: 300, y: 60, width: 1280, height: 800}" % second['internalId'], answer=False); time.sleep(1)
    page("v.requestFullscreen()", PORT, True); time.sleep(2.2)
    listed('one screen, one of them full', 2); overview(shot('one-screen-overview'))
    page('document.exitFullscreen()', PORT); time.sleep(1)

    # A window that a page opened is a real one as well.
    page("window.open('/video.html?own', 'own', 'width=700,height=500'); 1", PORT, True)
    check('a window opened by a page is there', bool(wait(lambda: of(PORT, '?own'), 8, 0.2))); time.sleep(1.5)
    print('  KWin:', [(w['caption'], w['utility'], w['normalWindow'], w['dialog'], bool(w['owner'])) for w in windows()])
finally: kill(p)
print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
