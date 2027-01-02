"""Both OSes (review of D): a large file on its way into the private folder. Nothing on the disk names it, a second start leaves it
alone, closing in the middle leaves nothing of it, and a link that works a single time is asked for once."""
import os, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring(); os.environ['CONSTELLATIONS_TEST_AUTH'] = 'allow'
SIZE, ASKED = 24_000_000, []

class Files(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        name = self.path.strip('/'); ASKED.append((name, self.headers.get('Range'), self.headers.get('Origin'), self.headers.get('Authorization')))
        if name == 'once' and sum(a[0] == 'once' for a in ASKED) > 1 or name == 'locked' and not self.headers.get('Authorization'):
            self.send_response(410 if name == 'once' else 403); self.send_header('Content-Length', '0'); self.end_headers(); return
        small = name in ('once', 'locked'); whole = 2000 if small else SIZE; a, b = 0, whole - 1
        r = None if small else self.headers.get('Range')
        if r: x, _, y = r.split('=')[1].partition('-'); a, b = int(x), int(y or whole - 1)
        self.send_response(206 if r else 200); self.send_header('Content-Type', 'application/octet-stream'); self.send_header('Content-Disposition', 'attachment; filename=zq82-%s.zip' % name)
        if not small: self.send_header('Accept-Ranges', 'bytes'); self.send_header('ETag', '"one"')
        if r: self.send_header('Content-Range', 'bytes %d-%d/%d' % (a, b, whole))
        self.send_header('Content-Length', str(b - a + 1)); self.end_headers()
        try:
            for at in range(a, b + 1, 100_000): self.wfile.write(b'z' * min(100_000, b + 1 - at)); self.wfile.flush(); time.sleep(0 if small else .12)
        except OSError: pass

srv = ThreadingHTTPServer(('127.0.0.1', 0), Files); threading.Thread(target=srv.serve_forever, daemon=True).start(); base = 'http://127.0.0.1:%d/' % srv.server_port
open(os.path.join(site, 'none.html'), 'w').write('<title>None</title><p>Nothing'); open(os.path.join(site, 'second.html'), 'w').write('<title>Second</title><p>Nothing')
prof = tempfile.mkdtemp(prefix='cons-prof-'); dl = downloads_dir(prof)
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/none.html\n')
files = lambda what: [os.path.join(d, n) for d, _, names in os.walk(prof) for n in names if what in os.path.join(d, n)]
def named():
    out = []
    for x in files(''):
        try: b = open(x, 'rb').read()
        except OSError: continue
        if b'zq82-' in b or 'zq82-'.encode('utf-16le') in b or b'/zbig' in b: out.append(os.path.relpath(x, prof))
    return out
keep = lambda n: bridge({'type': 'download-address', 'url': base + n, 'private': True})
kept = lambda: [x for x in files('private-folder') if x.endswith('.private')]
coming = lambda: files(os.path.join('private-folder', 'coming'))
start = lambda: launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
up = lambda: (wait(lambda: page_ws('none.html'), 20), time.sleep(2))

p = start()
try:
    up(); at = time.time(); keep('once'); check('a link that works once: the file is there', wait(lambda: len(kept()) == 1, 40, .2), (ASKED, round(time.time() - at, 1))); check('... and was asked for once, as a link asks', [a for a in ASKED if a[0] == 'once'] == [('once', None, None, None)], ASKED)
    keep('locked'); wait(lambda: sum(a[0] == 'locked' for a in ASKED) >= 2, 10); check('what we are not given the engine tries', sum(a[0] == 'locked' for a in ASKED) >= 2, ASKED)
    keep('zbig'); check('a large one comes in parts', wait(lambda: sum(1 for a in ASKED if a[0] == 'zbig' and a[1]) >= 2 and coming(), 15), ASKED[-3:])
    time.sleep(1); check('no note names it', named() == [] and files('unfinished-downloads') == [], (named(), files('unfinished-downloads')))
    q = launch([f'http://127.0.0.1:{SRV}/second.html'], prof); check('a second start hands over', wait(lambda: page_ws('second.html'), 15)); time.sleep(1)
    check('... and leaves it alone', len(coming()) >= 1 or len(kept()) == 2, (coming(), kept())); check('... so that it arrives whole', wait(lambda: len(kept()) == 2, 60), (kept(), coming())); kill(q) if q.poll() is None else None
    check('... with all of its size', any(os.path.getsize(x) >= SIZE for x in kept()), [os.path.getsize(x) for x in kept()])
    keep('zbig'); wait(coming, 15); time.sleep(1.5); there = coming(); bridge({'type': 'close-window'}); time.sleep(1)
    bridge_ok = wait(lambda: p.poll() is not None, 20)
    if not bridge_ok: print('     the window asked first'); kill(p)
    check('closed in the middle: nothing of it is left', there and coming() == [] and files('unfinished-downloads') == [], (there, coming(), files('unfinished-downloads'))); check('... nor a name', named() == [], named())
    # A crash in the middle: the next start tidies up.
    p = start(); up(); keep('zbig'); wait(coming, 15); time.sleep(1.5); there = coming(); kill(p); time.sleep(1); left = coming(); p = start(); up()
    check('after a crash the next start takes the rest away', there and left and coming() == [] and named() == [], (len(there), len(left), coming(), named()))
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
