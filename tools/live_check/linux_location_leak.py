"""Linux: nothing about the Wi-Fi networks around the computer, and no question for its place, goes to
Google (G-01). Chromium would ask `www.googleapis.com/geolocation` as soon as a site may know the
location. Here that address is a stand-in on this computer, and the networks are made up.

A site that was allowed before, one that asks now, a page inside another, an extension, and a private
window. The first line proves that the stand-in would hear it."""
import os, ssl, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS: sys.exit('Linux only: Windows asks its own location service')
tmp = tempfile.mkdtemp(prefix='cons-place-')
heard = []


class Google(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode(errors='replace')
        heard.append((self.headers.get('Host'), self.path.split('?')[0], body))
        answer = b'{"location":{"lat":1.5,"lng":2.5},"accuracy":50}'
        self.send_response(200); self.send_header('Access-Control-Allow-Origin', '*')
        self.send_header('Content-Type', 'application/json'); self.send_header('Content-Length', str(len(answer)))
        self.end_headers(); self.wfile.write(answer)
    do_GET = do_POST
    def log_message(self, *a): pass


cert, key = os.path.join(tmp, 'cert'), os.path.join(tmp, 'key')
subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', key, '-out', cert, '-days', '2',
                '-subj', '/CN=stand-in'], check=True, capture_output=True)
google = TS(('127.0.0.1', 0), Google)
tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); tls.load_cert_chain(cert, key)
google.socket = tls.wrap_socket(google.socket, server_side=True)
threading.Thread(target=google.serve_forever, daemon=True).start()

# A system bus of its own, so the real NetworkManager is never asked.
system = 'unix:path=' + os.path.join(tmp, 'system')
bus = subprocess.Popen(['dbus-daemon', '--session', '--nofork', '--nopidfile', '--address=' + system], stderr=subprocess.DEVNULL)
wait(lambda: os.path.exists(os.path.join(tmp, 'system')), 5, 0.05)
os.environ['DBUS_SYSTEM_BUS_ADDRESS'] = system
session = os.environ['DBUS_SESSION_BUS_ADDRESS']
desktop = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'fake_location.py'), tmp],
                           stdout=subprocess.PIPE, text=True)
if desktop.stdout.readline().strip() != 'ready': sys.exit('the stand-ins did not start')
real_env = host.app_env
host.app_env = lambda profile: {**real_env(profile), 'DBUS_SYSTEM_BUS_ADDRESS': system, 'DBUS_SESSION_BUS_ADDRESS': session}
asked = lambda: open(os.path.join(tmp, 'calls')).read().split('\n')[:-1] if os.path.exists(os.path.join(tmp, 'calls')) else []

SITE = f'http://localhost:{SRV}'
open(os.path.join(site, 'inner.html'), 'w').write('<!doctype html><title>inner</title><p>inner</p>')
open(os.path.join(site, 'outer.html'), 'w').write(f'<!doctype html><title>outer</title><p>outer</p><iframe allow=geolocation src="http://127.0.0.1:{SRV}/inner.html"></iframe>')
ext = tempfile.mkdtemp(prefix='cons-ext-')
open(os.path.join(ext, 'manifest.json'), 'w').write(json.dumps({'manifest_version': 3, 'name': 'Place', 'version': '1.0', 'permissions': ['geolocation'], 'background': {'service_worker': 'w.js'}}))
open(os.path.join(ext, 'w.js'), 'w').write('')
open(os.path.join(ext, 'p.html'), 'w').write('<!doctype html><title>place</title><p>p</p>')

ASK = """new Promise((done) => { const out = [];
  navigator.geolocation.getCurrentPosition((p) => out.push(['place', p.coords.latitude, p.coords.accuracy]), (e) => out.push(['error', e.code]), {enableHighAccuracy: true, timeout: 6000});
  const w = navigator.geolocation.watchPosition(() => {}, () => {}, {timeout: 6000});
  const t = setInterval(() => { if (out.length) { clearInterval(t); setTimeout(() => { navigator.geolocation.clearWatch(w); done(JSON.stringify(out[0])); }, 1200); } }, 50); })"""
card = lambda: ui("(document.querySelector('.permission-card div')||{}).textContent||''")
flags = [f'--host-resolver-rules=MAP *.googleapis.com 127.0.0.1:{google.server_port}', '--ignore-certificate-errors']


turn = 0


def ask(where, ws):
    """Asks as a page does and says yes if the browser asks back."""
    global turn
    turn += 1; open(os.path.join(tmp, 'round'), 'w').write(str(turn))
    heard.clear(); before = len(asked()); answer = []
    t = threading.Thread(target=lambda: answer.append(ev(ws, ASK, True))); t.start()
    for _ in range(40):
        if answer: break
        if 'location' in card():
            print('      the browser asks:', card())
            ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent.startsWith('Allow')).click();1"); break
        time.sleep(0.2)
    t.join(20)
    place = [h for h in heard if 'geolocation' in h[1] or '02-00-5e' in h[2].lower() or '02:00:5e' in h[2].lower()]
    check(f'{where}: Google hears nothing', not place, place[:1])
    check(f'{where}: the Wi-Fi networks are not even looked at', not [c for c in asked()[before:] if 'networkmanager' in c], sorted(set(asked()[before:])))
    check(f'{where}: no other service is asked either', not [c for c in asked()[before:] if 'portal' in c])
    check(f'{where}: the page gets a clear error', '"error"' in str(answer), answer)


def frame(url):
    return next(t['webSocketDebuggerUrl'] for t in targets() if t.get('type') == 'iframe' and t['url'].endswith(url))


def start(*more, url=None, allowed=None):
    """A browser of its own for each case: Chromium keeps the list of networks and the answer in memory."""
    prof = tempfile.mkdtemp(prefix='cons-prof-')
    if allowed:   # as an earlier version left it
        kept = os.path.join(prof, 'Constellations', 'Default'); os.makedirs(kept)
        json.dump({'profile': {'content_settings': {'exceptions': {'geolocation': {f'{allowed},*': {'setting': 1}}}}}},
                  open(os.path.join(kept, 'Preferences'), 'w'))
    if url:
        open(os.path.join(prof, 'urls.txt'), 'w').write(url + '\n'); more += (f'--urls-file={os.path.join(prof, "urls.txt")}',)
    p = launch(flags + list(more), prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2); time.sleep(1)
    return p, prof


try:
    p, prof = start(url=f'{SITE}/b.html', allowed=SITE)
    page = wait(lambda: page_ws('/b.html'), 20)
    time.sleep(2)
    check('from the start, without a site that asks: Google is not asked for a place', not [h for h in heard if 'geolocation' in h[1]], sorted({h[0] + h[1] for h in heard}))
    ev(page, "fetch('https://www.googleapis.com/hello', {method: 'POST', body: 'x'}).then(r => r.status)")
    check('the stand-in for Google would hear it', any(h[1] == '/hello' for h in heard))
    ask('a site that was allowed before', page)
    kill(p)
    check('...its permission is still kept', SITE in open(os.path.join(prof, 'Constellations', 'Default', 'Preferences')).read())

    p, _ = start(url=f'{SITE}/c.html')
    ask('a site that asks now', wait(lambda: page_ws('/c.html'), 10)); kill(p)

    p, _ = start(url=f'{SITE}/outer.html', allowed=SITE)
    ask('a page inside another', wait(lambda: frame('/inner.html'), 10)); kill(p)

    p, _ = start()
    bridge({'type': 'load-unpacked-extension', 'path': ext})
    name = wait(lambda: next((t['url'].split('/')[2] for t in targets() if t['url'].endswith('/w.js')), None), 15, 0.2)
    bridge({'type': 'open', 'url': f'chrome-extension://{name}/p.html'})
    ws = wait(lambda: page_ws('/p.html'), 15, 0.2)
    wait(lambda: ev(ws, 'document.title') == 'place', 5, 0.2)
    ask('an extension with the permission', ws); kill(p)

    p, _ = start('--private')
    bridge({'type': 'open', 'url': f'{SITE}/b.html'})
    ws = wait(lambda: page_ws('/b.html'), 20, 0.2)
    wait(lambda: ev(ws, 'document.title') == 'Page B', 5, 0.2)
    ask('a private window', ws)
finally:
    kill(p)
    desktop.kill(); bus.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
