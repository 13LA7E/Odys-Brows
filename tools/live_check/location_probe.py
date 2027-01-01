"""Inside the test machine of tools/location_vm.sh, as the person at the screen: asks for the location
three ways and says what came back and how long it took. The place is a made-up one from a file.

    location_probe.py portal|direct|browser     (browser: our build and a page of ours)"""
import json, os, subprocess, sys, tempfile, threading, time, urllib.request

started = time.time()


def say(*what):
    print(f'{sys.argv[1]}: ', *what, f'after {time.time() - started:.1f} s', flush=True); os._exit(0)


if sys.argv[1] in ('portal', 'direct'):
    from gi.repository import Gio, GLib
    loop = GLib.MainLoop()
    GLib.timeout_add_seconds(30, lambda: say('nothing'))
    call = lambda bus, name, path, iface, method, args=None: bus.call_sync(name, path, iface, method, args, None, 0, 30000, None)
    try:
        if sys.argv[1] == 'portal':
            bus = Gio.bus_get_sync(Gio.BusType.SESSION); P = 'org.freedesktop.portal'; O = '/org/freedesktop/portal/desktop'
            bus.signal_subscribe(P + '.Desktop', P + '.Location', 'LocationUpdated', None, None, 0, lambda *a: say('PLACE', {k: v for k, v in a[5].unpack()[1].items() if k in ('Latitude', 'Longitude', 'Accuracy')}))
            bus.signal_subscribe(P + '.Desktop', P + '.Request', 'Response', None, None, 0, lambda *a: a[5].unpack()[0] and say('refused', a[5].unpack()))
            s = call(bus, P + '.Desktop', O, P + '.Location', 'CreateSession', GLib.Variant('(a{sv})', ({'session_handle_token': GLib.Variant('s', 'x'), 'accuracy': GLib.Variant('u', 5)},))).unpack()[0]
            call(bus, P + '.Desktop', O, P + '.Location', 'Start', GLib.Variant('(osa{sv})', (s, '', {'handle_token': GLib.Variant('s', 'x')})))
        else:
            bus = Gio.bus_get_sync(Gio.BusType.SYSTEM); G = 'org.freedesktop.GeoClue2'
            c = call(bus, G, '/org/freedesktop/GeoClue2/Manager', G + '.Manager', 'GetClient').unpack()[0]
            for k, v in (('DesktopId', GLib.Variant('s', 'constellations')), ('RequestedAccuracyLevel', GLib.Variant('u', 8))):
                call(bus, G, c, 'org.freedesktop.DBus.Properties', 'Set', GLib.Variant('(ssv)', (G + '.Client', k, v)))
            def there(*a):
                p = call(bus, G, a[5].unpack()[1], 'org.freedesktop.DBus.Properties', 'GetAll', GLib.Variant('(s)', (G + '.Location',))).unpack()[0]
                say('PLACE', {k: p[k] for k in ('Latitude', 'Longitude', 'Accuracy')})
            bus.signal_subscribe(G, G + '.Client', 'LocationUpdated', None, None, 0, there)
            call(bus, G, c, G + '.Client', 'Start')
    except GLib.Error as e:
        say('error', e.message)
    loop.run()

here = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, here)
root = os.path.dirname(os.path.dirname(here))
import cdp
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
site = tempfile.mkdtemp(); open(site + '/a.html', 'w').write('<!doctype html><title>a</title>')
class H(SimpleHTTPRequestHandler):
    def __init__(self, *a, **k): super().__init__(*a, directory=site, **k)
    def log_message(self, *a): pass
ThreadingHTTPServer.allow_reuse_address = True
threading.Thread(target=ThreadingHTTPServer(('127.0.0.1', 8765), H).serve_forever, daemon=True).start()
prof = tempfile.mkdtemp(); d = prof + '/Constellations'; os.makedirs(d + '/Default')
json.dump({'profile': {'content_settings': {'exceptions': {'geolocation': {'http://localhost:8765,*': {'setting': 1}}}}}}, open(d + '/Default/Preferences', 'w'))
json.dump({'locationSource': 'Automatic'}, open(d + '/settings.json', 'w'))
app = root + '/out/vm-app'
env = {**os.environ, 'XDG_CONFIG_HOME': prof, 'XDG_DATA_HOME': prof, 'XDG_CACHE_HOME': prof + '/cache', 'LD_LIBRARY_PATH': app}
log = open(prof + '/log', 'w')
p = subprocess.Popen([app + '/constellations', '--remote-debugging-port=9333', 'http://localhost:8765/a.html'], env=env, stdout=log, stderr=log)
def ev(expr):
    for t in json.load(urllib.request.urlopen('http://127.0.0.1:9333/json', timeout=5)):
        if t['url'].endswith('/a.html'):
            s = cdp.ws_connect(t['webSocketDebuggerUrl']); s.settimeout(40)
            cdp.send(s, {'id': 1, 'method': 'Runtime.evaluate', 'params': {'expression': expr, 'awaitPromise': True, 'returnByValue': True}})
            while True:
                m = cdp.recv(s)
                if m.get('id') == 1: return m['result']['result'].get('value')
last = None
while time.time() - started < 45:
    try:
        if ev('document.readyState') == 'complete': break
    except Exception as e: last = e
    if p.poll() is not None: print(open(prof + '/log').read()[-1500:]); say('the browser ended', p.poll())
    time.sleep(0.5)
else: print(repr(last), os.popen('ps -eo pid,stat,wchan:20,args | grep vm-app | cut -c1-150').read(), open(prof + '/log').read()[-2500:]); p.kill(); say('the page never opened')
def stop_late():
    time.sleep(60); print('browser:  no answer;', 'hidden' if 'hidden' in str(states) else 'shown', states, p.poll(), open(prof + '/log').read()[-1500:], flush=True); p.kill(); os._exit(1)
states = []; threading.Thread(target=stop_late, daemon=True).start()
states.append((round(time.time() - started, 1), ev('document.visibilityState'), ev("navigator.permissions.query({name:'geolocation'}).then((r) => r.state)")))
time.sleep(2); started = time.time()
got = ev("new Promise((d) => navigator.geolocation.getCurrentPosition((p) => d('PLACE ' + [p.coords.latitude, p.coords.longitude, p.coords.accuracy]), (e) => d('error ' + e.code + ' ' + e.message), {enableHighAccuracy: true, timeout: 35000}))")
end = time.time() - started; alive = p.poll() is None
p.terminate()
print(''.join(l for l in open(prof + '/log') if l.startswith('Location')), end='')
print(f'browser:  {got} after {end:.1f} s, still running: {alive}', flush=True); os._exit(0)
