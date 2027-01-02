"""Linux, G-04: a location service in trouble: slow, without Wi-Fi or internet (it never finds a place), refusing,
crashing while it is asked, several tabs meanwhile, the permission taken away while a page waits or watches, and a
form like that of GitHub's Education pages (our own copy of the idea; nothing is ever sent). A made-up place."""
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

page('ask.html', '<p>ask</p>')
page('form.html', """<form id=f action="/sent" method=post onsubmit="window.sent = (window.sent || 0) + 1; return false">
<input name=school value="Example School"><input type=hidden name=latitude><input type=hidden name=longitude><p id=say></p>
<button type=button id=share>Share location</button><button id=go disabled>Submit</button></form><script>
share.onclick = () => navigator.geolocation.getCurrentPosition((p) => { f.latitude.value = p.coords.latitude; f.longitude.value = p.coords.longitude; go.disabled = false; say.textContent = 'shared'; },
  (e) => { say.textContent = 'error ' + e.code; }, { enableHighAccuracy: true, timeout: 20000, maximumAge: 0 })</script>""")
prof = tempfile.mkdtemp(prefix='cons-prof-')
os.makedirs(os.path.join(prof, 'Constellations', 'Default'))
json.dump({'profile': {'content_settings': {'exceptions': {'geolocation': {f'{SITE},*': {'setting': 1}}}}}}, open(os.path.join(prof, 'Constellations', 'Default', 'Preferences'), 'w'))
json.dump({'locationSource': 'Automatic'}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
open(os.path.join(prof, 'urls.txt'), 'w').write(f'{SITE}/ask.html\n')
mood = lambda m: open(os.path.join(tmp, 'mood'), 'w').write(m)
def timed(ws, o='{}'): t = time.time(); return one(ws, o), round(time.time() - t, 1)
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2); s = wait(lambda: page_ws('/ask.html'), 20); time.sleep(1)
    mood('slow'); got = timed(s); check('a slow service: the page waits and gets the place', got[0] == json.dumps(PLACE, separators=(',', ':')) and got[1] >= 4, got)
    got = timed(s, '{timeout: 1500, maximumAge: 0}'); check('...or its own time runs out', got[0] == '3' and got[1] < 4, got)
    check('...and nothing keeps running', wait(lambda: running() == 0, 8, 0.2) is not None, calls()[-6:])
    mood('refuse'); got = timed(s, '{maximumAge: 0}'); check('the desktop says no: a clear error, quickly', got[0] in ('1', '2') and got[1] < 5, got)

    # Two at once: one tab waits with a time of its own, the other until the browser gives up.
    mood('lost'); ev(s, "window.r = ''; navigator.geolocation.getCurrentPosition(() => r = 'place', (e) => r = 'error ' + e.code, {maximumAge: 0}); window.t0 = performance.now(); 1", True)
    time.sleep(1); ui('1'); t = time.time(); answers = ui('1 + 1') == 2 and time.time() - t < 1
    check('no Wi-Fi or no internet, so no place comes: the browser answers meanwhile', answers and alive())
    got = wait(lambda: ev(s, 'r'), 32, 0.3); check('...and the page hears "unavailable" within half a minute', got in ('error 2', 'error 3'), got)
    check('...and nothing keeps running', wait(lambda: running() == 0, 8, 0.2) is not None, calls()[-6:])

    mood('crash'); got = timed(s, '{maximumAge: 0}'); check('the service crashes while it is asked: an error, and the browser lives', got[0] == '2' and got[1] < 12 and alive(), got)
    mood(''); d.wait(); lost = running(); d = desktop();  # a crashed one never says Close
    got = wait(lambda: (lambda g: g if g and g.startswith('[') else None)(one(s, '{maximumAge: 0}')), 25, 1); check('...and once it is back there is a place again', bool(got), got)

    ev(s, "window.w = []; navigator.geolocation.watchPosition((p) => w.push(p.coords.latitude), (e) => w.push('error ' + e.code)); 1", True); wait(lambda: ev(s, 'w.length') == 1, 8, 0.1)
    bridge({'type': 'list-permissions'}); time.sleep(0.5); item = next((i for i in V('window.__uiState.permissions || window.__uiState.sitePermissions || []') if 'localhost' in i['site']), None)
    check('the site stands in the list of those with an answer', bool(item), V('Object.keys(window.__uiState).filter((k) => /erm/.test(k))'))
    if item: bridge({'type': 'forget-permission', 'site': item['site'], 'kind': item['kind']})
    check('the permission is taken away while a page watches: the page is told and the desktop let go', wait(lambda: running() == lost and ev(s, 'w.at(-1)') == 'error 1', 12, 0.2) is not None, (ev(s, 'w.join()'), calls()[-4:]))
    open(os.path.join(tmp, 'place'), 'w').write(json.dumps({'Latitude': 11.5})); time.sleep(1.5); check('...and no new place reaches it', ev(s, 'w.join()').count('11.5') == 0, ev(s, 'w.join()')); os.remove(os.path.join(tmp, 'place'))

    ev(s, "location.href = '/form.html'; 1"); s = wait(lambda: page_ws('/form.html'), 8, 0.1); time.sleep(.8); ev(s, 'share.click(); 1', True)
    card = wait(lambda: 'location' in (ui("(document.querySelector('.permission-card div') || {}).textContent || ''") or ''), 8, 0.1); check('the school form: you are asked anew', bool(card))
    ui("[...document.querySelectorAll('.permission-card button')].find((b) => b.textContent.startsWith('Allow')).click(); 1")
    check('...the place goes into the form and its button wakes', wait(lambda: ev(s, "say.textContent === 'shared' && f.latitude.value === '10.5' && !go.disabled"), 10, 0.2) is True, ev(s, 'say.textContent'))
    check('...and nothing was sent', ev(s, 'window.sent || 0') == 0)
    check('the browser never ended', alive(), p.poll())
finally:
    kill(p); d.kill(); bus.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
