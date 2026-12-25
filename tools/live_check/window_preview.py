"""Both OSes (Q-49): the desktop's window previews draw our window without the page's own window on top.
A still picture of the page lies behind it, so the preview is not black, and is never seen in the browser
itself. Linux: looks at KDE's Overview."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session(desktop_keys=True)
from scenario import *

out = os.path.join(ROOT, 'out', 'live', 'window-preview')
os.makedirs(out, exist_ok=True)
PAGE = '<!doctype html><title>Page %s</title><body style="margin:0;height:300vh;background:%s"><input autofocus>'
for name, colour in (('green', '#0c0'), ('red', '#d00')):
    open(os.path.join(site, name + '.html'), 'w').write(PAGE % (name, colour))
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
STILL = ("(async()=>{const a=document.querySelector('#app')||document.querySelector('[data-still]');"
         "const on=document.querySelector('[data-still]')?.dataset.still==='1';"
         "const u=getComputedStyle(document.documentElement).getPropertyValue('--page-still').slice(5,-2);"
         "if(!on||!u)return null;const i=new Image();i.src=u;await i.decode();const c=document.createElement('canvas');"
         "c.width=c.height=1;c.getContext('2d').drawImage(i,i.width/2,i.height/2,1,1,0,0,1,1);"
         "return [...c.getContext('2d').getImageData(0,0,1,1).data].slice(0,3).concat(i.width)})()")
GREEN = lambda c: bool(c) and c[1] > 150 and c[0] < 60 and c[2] < 60
RED = lambda c: bool(c) and c[0] > 170 and c[1] < 60 and c[2] < 60


def share(picture, like):
    """How much of a picture is of that colour (0 to 1)."""
    from PIL import Image
    data = Image.open(picture).convert('RGB').resize((160, 100)).tobytes()
    return sum(like(c) for c in zip(*[iter(data)] * 3)) / (160 * 100)


def screen(name):
    host.capture(os.path.join(out, name), 1)
    return os.path.join(out, name + '-00.png')


def overview():
    """Opens KDE's Overview, or closes it."""
    subprocess.run(['busctl', '--user', 'call', 'org.kde.kglobalaccel', '/component/kwin',
                    'org.kde.kglobalaccel.Component', 'invokeShortcut', 's', 'Overview'], capture_output=True, check=True)
    time.sleep(1.5)


p = launch([], tempfile.mkdtemp(prefix='cons-prof-'))
try:
    wait(lambda: ui_ws() and ui('!!window.__uiState?.settings') is True, 30); time.sleep(2)
    check('no picture without a web page', ui(STILL) is None)
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/green.html'})
    check('a page has its picture soon after loading', bool(wait(lambda: GREEN(ui(STILL)), 10)), ui(STILL))
    green = V('window.__uiState.activeTab')
    if not WINDOWS:
        host.load_desktop_effects()
        subprocess.run(['busctl', '--user', 'call', 'org.kde.KWin', '/Effects', 'org.kde.kwin.Effects',
                        'loadEffect', 's', 'overview'], capture_output=True, check=True); time.sleep(0.5)
        overview()
        got = share(screen('overview'), GREEN)
        check('KDE\'s Overview shows the page, not black', got > 0.3, round(got, 2))
        overview()
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/red.html'})
    check('another page: its own picture', bool(wait(lambda: RED(ui(STILL)), 10)), ui(STILL))
    bridge({'type': 'show', 'view': green}); time.sleep(0.15)
    now = ui(STILL)
    check('switching never shows the other page\'s picture', now is None or GREEN(now), now)
    check('and the right one follows', bool(wait(lambda: GREEN(ui(STILL)), 10)), ui(STILL))
    # Leaving the page's window takes a fresh one, long before the next round.
    time.sleep(5)
    bridge({'type': 'show', 'view': green}); time.sleep(0.5)
    ev(page_ws('green.html'), "document.body.style.background='#d00';1"); time.sleep(0.5)
    stale = ui(STILL)
    bridge({'type': 'focus-window'})
    check('leaving the page refreshes it', GREEN(stale) and bool(wait(lambda: RED(ui(STILL)), 6, 0.3)), (stale, ui(STILL)))
    if not WINDOWS:
        # Nothing of it may show in the browser itself: paint it magenta and look at the screen.
        ui("(()=>{const c=document.createElement('canvas');c.width=c.height=8;const x=c.getContext('2d');x.fillStyle='#f0f';x.fillRect(0,0,8,8);"
           "document.documentElement.style.setProperty('--page-still','url('+c.toDataURL()+')');return 1})()")
        magenta = lambda c: c[0] > 200 and c[1] < 90 and c[2] > 200
        from PIL import Image
        for name, at in (('hidden bars', (400, 300)), ('address bar out', (640, -2)), ('trail', (2, 300))):
            real_cursor(*at); time.sleep(0.8)
            data = Image.open(screen(name.replace(' ', '-'))).convert('RGB').tobytes()
            n = sum(magenta(c) for c in zip(*[iter(data)] * 3))
            # 8: the soft corners of the two guide lines, two pixels each, blend with the page.
            check(f'nothing of it shows in the browser: {name}', n <= 8, n)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    check('our own pages have none', ui(STILL) is None)
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
