"""Linux, G-02: a website gets a location from the source the user has chosen, and only then.

Off, Automatic (the desktop's location portal; a stand-in here, with a made-up place) and a fixed place,
changed while the browser runs. One answer and many, high and low accuracy, timeouts and errors, pages
inside others, blocked sites, private windows, an extension, and that nothing keeps running."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS: sys.exit('Linux only: Windows asks its own location service')
tmp = tempfile.mkdtemp(prefix='cons-place-')
system = 'unix:path=' + os.path.join(tmp, 'system')
bus = subprocess.Popen(['dbus-daemon', '--session', '--nofork', '--nopidfile', '--address=' + system], stderr=subprocess.DEVNULL)
wait(lambda: os.path.exists(os.path.join(tmp, 'system')), 5, 0.05)
session = os.environ['DBUS_SESSION_BUS_ADDRESS']
desktop = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'fake_location.py'), tmp],
                           stdout=subprocess.PIPE, text=True, env={**os.environ, 'DBUS_SYSTEM_BUS_ADDRESS': system})
if desktop.stdout.readline().strip() != 'ready': sys.exit('the stand-ins did not start')
real_env = host.app_env
host.app_env = lambda profile: {**real_env(profile), 'DBUS_SYSTEM_BUS_ADDRESS': system, 'DBUS_SESSION_BUS_ADDRESS': session}
calls = lambda: open(os.path.join(tmp, 'calls')).read().split('\n')[:-1] if os.path.exists(os.path.join(tmp, 'calls')) else []
portal = lambda since=0: [c for c in calls()[since:] if c.startswith('portal')]
tell = lambda name, value: open(os.path.join(tmp, name), 'w').write(value)
running = lambda: sum(c.startswith('portal CreateSession') for c in calls()) - sum(c == 'portal Close' for c in calls())

SITE = f'http://localhost:{SRV}'
OTHER = f'http://127.0.0.1:{SRV}'
open(os.path.join(site, 'inner.html'), 'w').write('<!doctype html><title>inner</title><p>inner</p>')
open(os.path.join(site, 'outer.html'), 'w').write(f'<!doctype html><title>outer</title><iframe allow=geolocation src="{OTHER}/inner.html"></iframe>')
open(os.path.join(site, 'plain.html'), 'w').write(f'<!doctype html><title>plain</title><iframe src="{OTHER}/inner.html"></iframe>')
FIXED = {'name': 'Harbour', 'latitude': 1.25, 'longitude': -2.5, 'accuracy': 5000}
card = lambda: ui("(document.querySelector('.permission-card div')||{}).textContent||''")
press = lambda word: ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent.startsWith('%s')).click();1" % word)


def once(ws, options='{}', answer=None):
    """What getCurrentPosition gives: [latitude, longitude, accuracy] or the number of the error."""
    out = []
    ask = """new Promise((d) => navigator.geolocation.getCurrentPosition((p) => d(JSON.stringify([p.coords.latitude, p.coords.longitude, p.coords.accuracy])), (e) => d(String(e.code)), %s))""" % options
    t = threading.Thread(target=lambda: out.append(ev(ws, ask, True))); t.start()
    asked = ''
    for _ in range(60):
        if out: break
        if 'location' in card():
            asked = card()
            if answer: press(answer); break
        time.sleep(0.1)
    t.join(15)
    return (json.loads(out[0]) if out and isinstance(out[0], str) else out, asked)


def source(value, place=None):
    s = json.loads(ui('JSON.stringify(window.__uiState.settings)'))
    s['locationSource'] = value
    if place is not None: s['locationPlace'] = place
    ui(f"Object.assign(window.__uiState.settings, {json.dumps({'locationSource': value, **({'locationPlace': place} if place is not None else {})})});1")
    bridge({'type': 'save-settings', 'settings': s}); time.sleep(0.5)


def start(value, *more, url=None, allowed=(), blocked=(), place=None):
    prof = tempfile.mkdtemp(prefix='cons-prof-')
    os.makedirs(os.path.join(prof, 'Constellations', 'Default'))
    json.dump({'profile': {'content_settings': {'exceptions': {'geolocation': {**{f'{o},*': {'setting': 1} for o in allowed}, **{f'{o},*': {'setting': 2} for o in blocked}}}}}},
              open(os.path.join(prof, 'Constellations', 'Default', 'Preferences'), 'w'))
    json.dump({'locationSource': value, 'locationPlace': place or {}}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
    if url:
        open(os.path.join(prof, 'urls.txt'), 'w').write(url + '\n'); more += (f'--urls-file={os.path.join(prof, "urls.txt")}',)
    p = launch(list(more), prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2)
    return p


PORTAL = [10.5, 20.25, 37]
FIX = [1.25, -2.5, 5000]
p = None
try:
    # A page that asks in its first moment, at a site that was allowed before.
    open(os.path.join(site, 'eager.html'), 'w').write("<!doctype html><title>eager</title><script>navigator.geolocation.getCurrentPosition((p) => window.got = 'place', (e) => window.got = 'error ' + e.code)</script>")
    p = start('Off', url=f'{SITE}/eager.html', allowed=[SITE])
    page = wait(lambda: page_ws('/eager.html'), 20)
    check('Off: a page that asks at once at the start gets a clear no', wait(lambda: ev(page, "window.got || ''") == 'error 1', 10, 0.1) is not None, ev(page, 'window.got'))
    check('Off: the desktop is not asked', not portal(), portal())

    source('Automatic')
    got = once(page)
    check('switched on while the page is open: it gets the place, with its real accuracy', got[0] == PORTAL, got)
    check('...without a new question, the site was allowed before', got[1] == '', got)
    check('...and afterwards nothing keeps running', wait(lambda: running() == 0, 10, 0.2) is not None, portal())

    n = len(calls()); once(page, '{enableHighAccuracy: true}'); time.sleep(0.5); high = portal(n)
    n = len(calls()); once(page, '{maximumAge: 0}'); time.sleep(0.5); low = portal(n)
    check('high accuracy asks for the exact place, otherwise only the town', 'accuracy=5' in str(high) and 'accuracy=2' in str(low) and 'accuracy=5' not in str(low), (high, low))

    ev(page, "window.seen = []; window.w = navigator.geolocation.watchPosition((p) => seen.push(p.coords.latitude), (e) => seen.push('error ' + e.code)); 1", True)
    wait(lambda: ev(page, 'seen.length') >= 1, 10, 0.1)
    tell('place', '{"Latitude": 11.5, "Longitude": 21.0, "Accuracy": 80}')
    check('live: the page hears of a new place', wait(lambda: ev(page, 'seen.join()') == '10.5,11.5', 10, 0.1), ev(page, 'seen.join()'))
    check('live: the desktop is asked for as long as the page wants it', running() == 1, portal())
    source('Off')
    check('switched off meanwhile: the page is told, the desktop is left alone', wait(lambda: ev(page, 'seen.join()').endswith('error 1') and running() == 0, 10, 0.1), (ev(page, 'seen.join()'), running()))
    tell('place', '{}')

    source('Fixed place', FIXED); n = len(calls())
    check('a fixed place, with how far off it may be', once(page)[0] == FIX, once(page)[0])
    check('...and no service is asked', not portal(n), portal(n))
    source('Automatic')
    check('back to Automatic', once(page, '{maximumAge: 0}')[0] == PORTAL)

    # What the desktop can do wrong.
    for how, options, want in (('silent', '{timeout: 1500, maximumAge: 0}', 3), ('refuse', '{timeout: 8000, maximumAge: 0}', 2)):
        tell('mood', how); time.sleep(1.2); t = time.time()
        got = once(page, options)
        check(f'the desktop is {how}: a clear error in time', got[0] == want and time.time() - t < 8, (got, round(time.time() - t, 1)))
    tell('mood', '')
    check('and afterwards it works again', once(page, '{maximumAge: 0}')[0] == PORTAL)
    kill(p)

    # Who may.
    p = start('Automatic', url=f'{SITE}/b.html', blocked=[OTHER])
    page = wait(lambda: page_ws('/b.html'), 20); time.sleep(1); n = len(calls())
    got = once(page, answer='Block')
    check('a new site is asked about; Block is a clear no', got[0] == 1 and 'location' in got[1], got)
    check('...and the desktop is not asked', not portal(n), portal(n))
    bridge({'type': 'open', 'url': f'{OTHER}/c.html'}); ws = wait(lambda: page_ws('/c.html'), 15); time.sleep(1)
    got = once(ws)
    check('a blocked site gets nothing, without a question', got == (1, ''), got)
    kill(p)

    frame = lambda: next((t['webSocketDebuggerUrl'] for t in targets() if t.get('type') == 'iframe' and t['url'].endswith('/inner.html')), None)
    p = start('Automatic', url=f'{SITE}/plain.html', allowed=[SITE, OTHER]); n = len(calls())
    ws = wait(frame, 15, 0.2); time.sleep(0.5)
    check('a page inside another, not let in by it: nothing', once(ws) == (1, '') and not portal(n), portal(n))
    kill(p)
    p = start('Automatic', url=f'{SITE}/outer.html'); n = len(calls())
    ws = wait(frame, 15, 0.2); time.sleep(0.5)
    got = once(ws, answer='Block')
    check('let in by it: it is asked about first', got[0] == 1 and 'location' in got[1] and not portal(n), got)
    kill(p)

    # Private windows ask each time and keep nothing.
    p = start('Automatic', '--private', allowed=[SITE])
    for turn in (1, 2):
        bridge({'type': 'open', 'url': f'{SITE}/{"bc"[turn - 1]}.html'}); ws = wait(lambda: page_ws(f'/{"bc"[turn - 1]}.html'), 20, 0.2); time.sleep(1.5)
        got = once(ws, answer='Allow')
        check(('a private window asks, although the site was allowed before', '...and again at the next page of that site')[turn - 1], got[0] == PORTAL and 'location' in got[1], got)
    kill(p)
    p = start('Fixed place', '--private', place=FIXED); n = len(calls())
    bridge({'type': 'open', 'url': f'{SITE}/b.html'}); ws = wait(lambda: page_ws('/b.html'), 20, 0.2); time.sleep(1.5)
    got = once(ws, answer='Allow')
    check('a private window has the fixed place too', got[0] == FIX and not portal(n), (got, portal(n)))
    kill(p)
    check('nothing is left running at the end', wait(lambda: running() <= 0, 5, 0.2), portal()[-4:])
finally:
    if p: kill(p)
    desktop.kill(); bus.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
