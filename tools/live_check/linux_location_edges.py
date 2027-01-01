"""Linux, G-02: what could make Chromium look for a place itself. Version 156 ends the whole browser then
(its own way to the portal uses another thread's connection), so nothing a page, an extension, a pop-up or
DevTools does may get that far. Also: a page notices no difference to Chromium's own functions, and a
desktop service that is missing, ends or comes back. A stand-in for the desktop, a made-up place."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS: sys.exit('Linux only')
here = os.path.dirname(os.path.abspath(__file__))
tmp = tempfile.mkdtemp(prefix='cons-place-')
system = 'unix:path=' + os.path.join(tmp, 'system')
bus = subprocess.Popen(['dbus-daemon', '--session', '--nofork', '--nopidfile', '--address=' + system], stderr=subprocess.DEVNULL)
wait(lambda: os.path.exists(os.path.join(tmp, 'system')), 5, 0.05)
session = os.environ['DBUS_SESSION_BUS_ADDRESS']


def desktop():
    d = subprocess.Popen([sys.executable, os.path.join(here, 'fake_location.py'), tmp], stdout=subprocess.PIPE, text=True, env={**os.environ, 'DBUS_SYSTEM_BUS_ADDRESS': system})
    if d.stdout.readline().strip() != 'ready': sys.exit('the stand-ins did not start')
    return d


d = desktop()
real_env = host.app_env
host.app_env = lambda profile: {**real_env(profile), 'DBUS_SYSTEM_BUS_ADDRESS': system, 'DBUS_SESSION_BUS_ADDRESS': session}
calls = lambda: open(os.path.join(tmp, 'calls')).read().split('\n')[:-1] if os.path.exists(os.path.join(tmp, 'calls')) else []
running = lambda: sum(c.startswith('portal CreateSession') for c in calls()) - sum(c == 'portal Close' for c in calls())
page = lambda name, text: open(os.path.join(site, name), 'w').write('<!doctype html><title>x</title>' + text)
SITE = f'http://localhost:{SRV}'
PLACE = [10.5, 20.25, 37]
ONE = lambda o='{}': f"new Promise((d) => navigator.geolocation.getCurrentPosition((p) => d([p.coords.latitude, p.coords.longitude, p.coords.accuracy]), (e) => d(e.code), {o}))"
one = lambda ws, o='{}': ev(ws, f'{ONE(o)}.then(JSON.stringify)', True)
text = lambda ws, e: (lambda r: r if isinstance(r, str) else '')(ev(ws, f"String(({e}) ?? '')"))
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
alive = lambda: p.poll() is None

ASK = f"window.got = 0; {ONE()}.then((r) => window.got = JSON.stringify(r))"
page('ask.html', f'<script>{ASK}</script>')
page('frames.html', ''.join(f'<iframe src="/ask.html?{n}"></iframe>' for n in range(6)))
page('srcdoc.html', f'<iframe id=f srcdoc="<script>{ASK.replace(chr(34), chr(39))}</script>"></iframe>')

prof = tempfile.mkdtemp(prefix='cons-prof-')
os.makedirs(os.path.join(prof, 'Constellations', 'Default'))
json.dump({'profile': {'content_settings': {'exceptions': {'geolocation': {f'{SITE},*': {'setting': 1}}}}}}, open(os.path.join(prof, 'Constellations', 'Default', 'Preferences'), 'w'))
json.dump({'locationSource': 'Automatic'}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
ext = tempfile.mkdtemp(prefix='cons-ext-')
json.dump({'manifest_version': 3, 'name': 'Asks', 'version': '1.0', 'description': 'x', 'permissions': ['offscreen', 'geolocation', 'storage', 'sidePanel'], 'side_panel': {'default_path': 'pop.html'}, 'background': {'service_worker': 'bg.js'},
           'action': {'default_popup': 'pop.html'}}, open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'bg.js'), 'w').write("chrome.offscreen.createDocument({url: 'off.html', reasons: ['GEOLOCATION'], justification: 'x'}); chrome.runtime.onMessage.addListener((m) => { chrome.storage.local.set({got: m}); });")
open(os.path.join(ext, 'off.html'), 'w').write('<script src=off.js></script>')
open(os.path.join(ext, 'off.js'), 'w').write("navigator.geolocation.getCurrentPosition((p) => chrome.runtime.sendMessage('place'), (e) => chrome.runtime.sendMessage('error ' + e.code))")
open(os.path.join(ext, 'pop.html'), 'w').write('<p>x</p>')

open(os.path.join(prof, 'urls.txt'), 'w').write(f'{SITE}/ask.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
part = os.environ.get('PART', '')
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2)
    ws = wait(lambda: page_ws('/ask.html'), 20)
    check('a page of the start that asks at once gets the place', wait(lambda: text(ws, 'window.got || ""'), 15, 0.1) == json.dumps(PLACE, separators=(',', ':')), ev(ws, 'window.got'))

    # What a page can see of our part.
    seen = json.loads(ev(ws, """JSON.stringify((() => {
      const g = navigator.geolocation, t = (f) => { try { f(); return 'nothing'; } catch (e) { return e.constructor.name; } };
      return { text: ['getCurrentPosition', 'watchPosition', 'clearWatch'].map((n) => Function.prototype.toString.call(g[n])), names: [g.getCurrentPosition.name, g.watchPosition.length, g.clearWatch.length],
        own: Object.getOwnPropertyNames(g), leaks: Object.keys(window).filter((k) => /place|geo|ody/i.test(k)),
        wrong: [t(() => g.getCurrentPosition()), t(() => g.getCurrentPosition(5)), t(() => g.watchPosition(() => {}, 5)), t(() => g.getCurrentPosition.call({}, () => {})), t(() => g.getCurrentPosition(() => {}, null, 5)), t(() => g.clearWatch())],
        fine: [t(() => g.clearWatch(12345)), t(() => g.clearWatch('x'))] };
    })())"""))
    check('to a page the functions look like Chromium’s own', all('[native code]' in x for x in seen['text']) and seen['names'] == ['getCurrentPosition', 1, 1] and not seen['own'] and not seen['leaks'], seen)
    check('wrong calls get Chromium’s own complaint', seen['wrong'] == ['TypeError'] * 6 and seen['fine'] == ['nothing'] * 2, (seen['wrong'], seen['fine']))
    kinds = ev(ws, "new Promise((d) => navigator.geolocation.getCurrentPosition((p) => navigator.geolocation.getCurrentPosition(() => d('late'), (e) => d([p.constructor.name, p.coords.constructor.name, e.constructor.name, e.code, Math.abs(Date.now() - p.timestamp) < 5000].join()), {timeout: 0}), (e) => d(e.code)))", True)
    check('the objects are real ones, and no time at all is "too late"', kinds == 'GeolocationPosition,GeolocationCoordinates,GeolocationPositionError,3,true', kinds)
    n = len(calls())
    check('a page that is happy with an old place gets it without a new search', one(ws, '{maximumAge: 600000}') == json.dumps(PLACE, separators=(',', ':')) and len(calls()) == n, calls()[n:])
    mixed = ev(ws, """new Promise(async (d) => { const g = navigator.geolocation, out = []; const say = (x) => () => out.push(x);
      const a = g.watchPosition(say('a')), b = g.watchPosition(say('b')); g.getCurrentPosition(say('c')); g.clearWatch(b); g.getCurrentPosition(() => { throw new Error('mine') }); g.getCurrentPosition(say('e'));
      await new Promise((r) => setTimeout(r, 1500)); g.getCurrentPosition(say('f')); await new Promise((r) => setTimeout(r, 500)); g.clearWatch(a); d(out.join('') + (a !== b && a > 0)); })""", True)
    check('several at once: each gets its answer, a cancelled one none, a mistake of the page stops no other', mixed == 'aceftrue', mixed)
    check('nothing runs afterwards', wait(lambda: running() == 0, 5, 0.1) is not None, calls()[-6:])

    # Many at once.
    for n in range(5): bridge({'type': 'open', 'url': f'{SITE}/{"frames" if n % 2 else "ask"}.html?tab{n}'}); time.sleep(0.8)   # a hidden page waits, as in Chromium
    def all_got():
        out = []
        for t in targets():
            if t.get('type') == 'page' and '?tab' in t['url']:
                out.append(ev(t['webSocketDebuggerUrl'], "[window, ...[...document.querySelectorAll('iframe')].map((f) => f.contentWindow)].map((w) => w.got).filter((g) => g !== undefined).join('|')"))
        return out if len(out) == 5 and all(o and '0|' not in o + '|' for o in out) else None
    many = wait(all_got, 15, 0.3)
    check('five tabs, some with six frames that ask at once: all get it', many and sum(o.count('10.5') for o in many) == 3 + 2 * 6, many)
    check('...and nothing runs afterwards', wait(lambda: running() == 0, 5, 0.1) is not None, running())

    # A window opened by a page that asks before it has an address.
    lost = 0
    for n in range(6):
        ev(ws, f"window.w{n} = window.open('about:blank', '', 'width=300,height=200'); window.p{n} = 0; try {{ w{n}.navigator.geolocation.getCurrentPosition((p) => window.p{n} = 1, (e) => window.p{n} = -e.code) }} catch (e) {{ window.p{n} = String(e) }}; 1", True)
        time.sleep(0.7)
        if not alive(): break
    check('pop-ups that ask at once do no harm', alive(), [ev(ws, f'window.p{n}') for n in range(6)] if alive() else p.poll())
    bridge({'type': 'open', 'url': f'{SITE}/srcdoc.html'}); s = wait(lambda: page_ws('/srcdoc.html'), 10)
    check('a frame without an address of its own', wait(lambda: text(s, "document.getElementById('f').contentWindow.got || ''"), 10, 0.1) == json.dumps(PLACE, separators=(',', ':')), (text(s, "document.getElementById('f').contentWindow.got"), text(s, 'document.hidden'), calls()[-4:]))

    # The page goes away while it is watching.
    for how, away in (('goes to another page', lambda: ev(s, "location.href = '/b.html'; 1")), ('is closed', lambda: bridge({'type': 'close', 'view': V('window.__uiState.activeTab')}))):
        ev(s, 'navigator.geolocation.watchPosition(() => window.saw = 1); 1', True); wait(lambda: text(s, "window.saw || ''"), 8, 0.1); before = running(); away()
        check(f'a page that watches {how}: the search ends', before == 1 and wait(lambda: running() == 0, 6, 0.1) is not None, (before, running(), text(s, 'document.hidden') if alive() and 'another' in how else ''))
        if 'another' in how: s = wait(lambda: page_ws('/b.html'), 8, 0.1); time.sleep(0.5)

    # DevTools can give the page a place ("Sensors"). With them goes what the browser had given it.
    # A page that DevTools cover counts as hidden, and waits, as in Chromium.
    bridge({'type': 'open', 'url': f'{SITE}/c.html'}); s = wait(lambda: page_ws('/c.html'), 10); time.sleep(0.5)
    bridge({'type': 'open-dev-tools', 'view': V('window.__uiState.activeTab')})
    tool = wait(lambda: next((t for t in targets() if t['url'].startswith('devtools')), None), 10, 0.3); time.sleep(1)
    ev(tool['webSocketDebuggerUrl'], "import('./core/sdk/sdk.js').then((SDK) => SDK.TargetManager.TargetManager.instance().primaryPageTarget().emulationAgent().invoke_setGeolocationOverride({latitude: 3, longitude: 4, accuracy: 5})).then((r) => window.r = JSON.stringify(r)); 1")
    time.sleep(1); print('      set in DevTools:', ev(tool['webSocketDebuggerUrl'], 'window.r'))
    urllib.request.urlopen(f'http://127.0.0.1:9333/json/close/{tool["id"]}').read()
    wait(lambda: text(s, 'document.hidden') == 'false', 5, 0.1); time.sleep(0.6)
    got = one(s)
    check('after DevTools that had given the page a place were closed', got == json.dumps(PLACE, separators=(',', ':')) and alive(), (got, p.poll()))

    # "No override" under Sensors takes a page's place away: Chromium then looked for one itself, and the browser ended.
    bridge({'type': 'open-dev-tools', 'view': V('window.__uiState.activeTab')})
    tool = wait(lambda: next((t for t in targets() if t['url'].startswith('devtools')), None), 10, 0.3); time.sleep(1)
    ev(tool['webSocketDebuggerUrl'], "import('./core/sdk/sdk.js').then((SDK) => SDK.TargetManager.TargetManager.instance().primaryPageTarget().emulationAgent().invoke_clearGeolocationOverride()).then((r) => window.cleared = JSON.stringify(r)); 1"); time.sleep(1)
    print('      cleared in DevTools:', ev(tool['webSocketDebuggerUrl'], 'window.cleared'))
    ev(s, "navigator.geolocation.getCurrentPosition((p) => window.after = 'a place', (e) => window.after = 'error ' + e.code); 1", True); time.sleep(3)
    check('a page that asks after "No override" does no harm', alive(), p.poll())
    if alive(): urllib.request.urlopen(f'http://127.0.0.1:9333/json/close/{tool["id"]}').read(); time.sleep(1)

    # An extension's page without a tab.
    bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(3)
    w = wait(lambda: next((t['webSocketDebuggerUrl'] for t in targets() if t['url'].endswith('/bg.js')), None), 10, 0.3) if alive() else None
    got = wait(lambda: ev(w, "chrome.storage.local.get('got').then((r) => r.got || '')", True), 8, 0.3) if w else None
    check('an extension’s hidden page gets a clear no', alive() and got == 'error 1', (got, p.poll()))

    # With a side panel in use Chromium holds every window a page opens until we let it go.
    for n in range(6, 9):
        ev(s, f"window.w{n} = window.open('about:blank', '', 'width=300,height=200'); window.p{n} = 0; try {{ w{n}.navigator.geolocation.getCurrentPosition((p) => window.p{n} = 1, (e) => window.p{n} = -e.code) }} catch (e) {{ window.p{n} = String(e) }}; 1", True); time.sleep(0.7)
    check('...pop-ups that ask at once, held at their start, do no harm', alive(), p.poll())
    page('follow.html', '<script>window.seen = []; navigator.geolocation.watchPosition((p) => seen.push(p.coords.latitude), (e) => seen.push("error " + e.code))</script>')
    ev(s, "window.open('/follow.html', '', 'width=300,height=200'); 1", True)
    f = wait(lambda: page_ws('/follow.html'), 10, 0.1); time.sleep(5.5)
    check('...one that follows the place gets it and keeps it', bool(f) and text(f, 'seen.join()') == '10.5', f and text(f, 'seen.join()'))
    bridge({'type': 'close', 'view': V('window.__uiState.activeTab')}); wait(lambda: text(s, 'document.hidden') == 'false', 5, 0.1)

    # The service.
    ev(s, 'window.w = []; navigator.geolocation.watchPosition((p) => w.push(p.coords.latitude), (e) => w.push("error " + e.code)); 1', True)
    wait(lambda: ev(s, 'w.length') == 1, 8, 0.1); d.kill(); d.wait()
    check('the desktop service ends while a page watches: it is told', wait(lambda: ev(s, 'w.join()') == '10.5,error 2', 8, 0.1) is not None, ev(s, 'w.join()'))
    got = one(s)
    check('meanwhile another request: a clear error at once', got == '2', got)
    d = desktop()
    check('and the page gets a place once the service is back', wait(lambda: ev(s, 'w.at(-1)') == 10.5, 20, 0.3) is not None, ev(s, 'w.join()'))
    ev(s, "location.href = '/b.html'; 1"); s = wait(lambda: page_ws('/b.html'), 8, 0.1); time.sleep(1); d.kill(); d.wait(); t = time.time()
    got = one(s)
    check('no service at all: "unavailable", quickly', got == '2' and time.time() - t < 12, (got, round(time.time() - t, 1)))
    check('the browser never ended', alive(), p.poll())
finally:
    kill(p); d.kill(); bus.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
