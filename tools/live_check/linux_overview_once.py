"""Linux (Q-74): KDE's Overview, Alt+Tab and the taskbar list the browser once, also while a video covers the
whole screen. The page is a window of its own above ours (D-017); it has to be a normal one for KWin to make it
full screen, and KWin lists every normal window. Two windows and two screens: `linux_overview_two.py`."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
from kwin_windows import *
os.environ.update(ALLOW)
host.enter_private_session(desktop_keys=True)
from scenario import *

out = os.environ.get('SHOTS') or os.path.join(ROOT, 'out', 'live', 'overview-once')
os.makedirs(out, exist_ok=True)
shot = lambda name: os.path.join(out, name + '.png')
subprocess.run(['ffmpeg', '-loglevel', 'error', '-f', 'lavfi', '-i', 'color=c=0xd00000:s=640x360:r=25:d=20', '-c:v', 'libvpx', '-b:v', '300k', os.path.join(site, 'v.webm')], check=True)
open(os.path.join(site, 'video.html'), 'w').write('<!doctype html><title>A video</title><body style="margin:0;background:#046"><video id=v src=v.webm muted loop autoplay controls width=640 style="display:block"></video>'
    '<input id=i><script>keys=[];onkeydown=e=>keys.push(e.key)</script>')
RED = lambda c: c[0] > 150 and c[1] < 60 and c[2] < 60
share = lambda im, box=(0, 0, 1920, 800): (lambda d: sum(RED(c) for c in zip(*[iter(d)] * 3)) / (len(d) / 3))(im.crop(box).resize((192, 108)).tobytes())   # above the video's controls
page = lambda e, gesture=False: ev(page_ws('video.html'), e, gesture)
full = lambda: page('!!document.fullscreenElement')


def once(when, title='Constellations'):
    ws = windows()
    for name, listed in (('Overview', in_overview), ('Alt+Tab', in_switcher)):
        got = [w['caption'] for w in ws if listed(w)]
        check(f'{when}: once in {name}', got == [title], got)
    return ws


def go():
    page("document.getElementById('v').requestFullscreen()", True)
    return wait(lambda: len([w for w in windows() if w['fullScreen']]) == 2, 5, 0.1)


p = launch([], tempfile.mkdtemp(prefix='cons-prof-'))
try:
    wait(lambda: ui_ws() and ui('!!window.__uiState?.settings') is True, 30, 0.2); time.sleep(1)
    load_overview()
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/video.html'}); wait(lambda: page('v.readyState') == 4, 10, 0.2); time.sleep(1.5)
    before = {w['internalId']: w['at'] for w in once('in a window')}
    check('in a window: once in the taskbar', taskbar() == ['Constellations'], taskbar())
    overview(shot('window'))

    check('a video goes full screen', go()); time.sleep(2)
    ws = once('video full screen')
    check('video full screen: once in the taskbar', taskbar() == ['Constellations'], taskbar())
    check('both windows cover the screen', all(w['at'] == [0, 0, 1920, 1080] and w['fullScreen'] for w in ws), [w['at'] for w in ws])
    check('the video fills the screen', share(screen(shot('video'))) > 0.9)
    im = overview(shot('video-overview'))
    # One entry is large and in the middle; two lie side by side, each half as wide.
    check('the Overview shows the video, not the page around it', 0.45 < share(im, (0, 0, 1920, 1080)) < 0.7, round(share(im, (0, 0, 1920, 1080)), 2))
    check('after the Overview: still full screen, on top', full() and share(screen(shot('after'))) > 0.9)
    page('keys.length=0'); host._x('key', 'a'); time.sleep(0.3)
    check('and the page has the keyboard', page('keys.join()') == 'a', page('keys.join()'))

    # Picked in the Overview: Enter takes the only window there is.
    subprocess.run(['busctl', '--user', 'call', 'org.kde.kglobalaccel', '/component/kwin', 'org.kde.kglobalaccel.Component', 'invokeShortcut', 's', 'Overview'], capture_output=True, check=True)
    time.sleep(1.2); host.pointer_to(960, 620); host._x('click', '1'); time.sleep(1.2)
    page('keys.length=0'); host._x('key', 'b'); time.sleep(0.3)
    check('picked in the Overview: the video is there, with the keyboard', full() and page('keys.join()') == 'b' and share(screen(shot('picked'))) > 0.9, (full(), page('keys.join()')))

    # Another desktop and back.
    script("workspace.createDesktop(1, 'Two'); workspace.currentDesktop = workspace.desktops[1]", answer=False); time.sleep(1)
    check('another desktop: nothing of the video on it', share(screen(shot('desktop-two'))) < 0.02)
    script("workspace.currentDesktop = workspace.desktops[0]", answer=False); time.sleep(1)
    check('back again: still full screen', full() and share(screen(shot('desktop-one'))) > 0.9)
    once('back from another desktop')
    page('keys.length=0'); host._x('key', 'c'); time.sleep(0.3)
    check('and the page has the keyboard', page('keys.join()') == 'c', page('keys.join()'))
    script("const w = workspace.stackingOrder.find((w) => w.fullScreen && !w.transientFor); w.desktops = [workspace.desktops[1]]; workspace.currentDesktop = workspace.desktops[1]", answer=False); time.sleep(1)
    check('moved to the other desktop: the video goes along', share(screen(shot('moved'))) > 0.9 and all(w['desktops'] == ['Two'] for w in windows()), [w['desktops'] for w in windows()])

    was = page('v.currentTime'); time.sleep(0.6)
    check('the video plays on', page('v.currentTime') != was and page('v.paused') is False)
    host.pointer_to(960, 500); host._x('key', 'Escape'); time.sleep(1.2)
    check('Esc ends it', not full() and not any(w['fullScreen'] for w in windows()))
    now = {w['internalId']: w['at'] for w in once('after Esc')}
    check('and all is where it was', now == before, (before, now))
    check('nothing of the picture stays', ui("document.documentElement.dataset.fullStill ?? null") is None)

    # The video's own buttons, with the mouse.
    go(); time.sleep(0.8); host.pointer_to(900, 500); host.pointer_to(48, 1022); time.sleep(0.4); host._x('click', '1'); time.sleep(0.5)
    check('the video\'s own pause button works', page('v.paused') is True and full())
    host.pointer_to(1805, 1022); time.sleep(0.3); host._x('click', '1'); time.sleep(1.2)
    check('and its button to leave full screen', not full() and {w['internalId']: w['at'] for w in windows()} == before)
    page('v.play();keys.length=0;1')
    # Ours, straight from full screen: the keyboard has to stay with it.
    go(); time.sleep(0.8); host._x('key', 'ctrl+f'); time.sleep(1)
    # (The bar itself: `linux_page_basics.py`. It closes again at once now and then, and typing goes to the page: Q-76.)
    check('Ctrl+F leaves full screen', not full())
    if ui("!!document.querySelector('.find-bar')"): host._x('key', 'ctrl+f'); time.sleep(0.5)
    go(); time.sleep(0.8); host._x('key', 'ctrl+l'); time.sleep(1); host._x('type', '--delay', '40', 'helm words'); time.sleep(0.4)
    got = ui("[...document.querySelectorAll('input,textarea')].map((i) => i.value).filter((v) => v.includes('helm words')).length")
    check('Ctrl+L leaves it too, and what you type is in the Helm', got == 1 and not full(), got)
    host._x('key', 'Escape'); time.sleep(0.3); host._x('key', 'Escape'); time.sleep(0.3)
    host.click_at(700, 600); time.sleep(0.4)

    # On and off faster than the desktop follows.
    for n in range(6):
        page("document.getElementById('v').requestFullscreen().then(()=>document.exitFullscreen())", True)
        if n % 2: time.sleep(0.15)
    time.sleep(1.5)
    once('on and off quickly')
    check('on and off quickly: all is where it was', {w['internalId']: w['at'] for w in windows()} == before and not any(w['fullScreen'] for w in windows()), [(w['at'], w['fullScreen']) for w in windows()])

    # The desktop's own full screen for a window (what F11 does elsewhere; the browser has no such key).
    toggle = "const w = workspace.stackingOrder.find((w) => w.resourceClass.toLowerCase().includes('constellations') && !w.transientFor); w.fullScreen = %s"
    script(toggle % 'true', answer=False); time.sleep(1.5)
    ws = once('window full screen')
    check('window full screen: the page goes along, beside the rail', any(w['at'] == [56, 0, 1864, 1080] for w in ws), [w['at'] for w in ws])
    overview(shot('window-full-overview'))
    check('a video from there goes full screen', go()); time.sleep(0.5); once('video from a full screen window')
    host._x('key', 'Escape'); time.sleep(1.2)
    check('and Esc goes back to the full screen window', [w['fullScreen'] for w in windows() if not w['owner']] == [True])
    script(toggle % 'false', answer=False); time.sleep(1.5)
    check('window as before', {w['internalId']: w['at'] for w in once('window again')} == before)
    # The desktop has ended it, not the browser: the next video has to fill the screen all the same.
    check('and the next video goes full screen', go() and all(w['at'] == [0, 0, 1920, 1080] for w in windows()), [(w['at'], w['fullScreen']) for w in windows()])
    host._x('key', 'Escape'); time.sleep(1.2)
    check('and back again', {w['internalId']: w['at'] for w in windows()} == before, [w['at'] for w in windows()])

    # From one half of a split view.
    video = json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))
    open(os.path.join(site, 'green.html'), 'w').write('<!doctype html><title>Green</title><body style="background:#080">')
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/green.html'}); time.sleep(1)
    bridge({'type': 'show', 'view': video}); time.sleep(0.5)
    other = json.loads(ui("JSON.stringify(window.__uiState.tabs.find((t) => (t.url || '').includes('green')).id)"))
    bridge({'type': 'split', 'view': other}); time.sleep(1.5)
    halves = sorted(w['at'] for w in windows() if w['owner'])
    check('split view: once in the Overview', len(halves) == 2 and [w['caption'] for w in windows() if in_overview(w)] == ['Constellations'], halves)
    check('a video from one half goes full screen', bool(go())); time.sleep(2); once('video from a split view')
    im = overview(shot('split-overview'))
    check('and the Overview shows the video', 0.38 < share(im, (0, 0, 1920, 1080)) < 0.7, round(share(im, (0, 0, 1920, 1080)), 2))
    host._x('key', 'Escape'); time.sleep(1.2)
    check('Esc brings both halves back', sorted(w['at'] for w in windows() if w['owner']) == halves, [w['at'] for w in windows()])
finally: kill(p)
print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
