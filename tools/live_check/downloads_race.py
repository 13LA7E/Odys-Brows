"""A large file from a server so fast that Chromium may finish it just as our own downloader takes it
over: every one must arrive whole, once, and be listed as done. DOWNLOADS=<n> for more of them."""
import os, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

SIZE, COUNT = 9_000_000, int(os.environ.get('DOWNLOADS', '20'))
BODY = (bytes(range(256)) * (SIZE // 256 + 1))[:SIZE]

class Files(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *a): pass
    def do_GET(self):
        if not self.path.endswith('.bin'):
            self.send_response(404); self.send_header('Content-Length', '0'); self.end_headers(); return
        a, b, r = 0, SIZE - 1, self.headers.get('Range')
        if r:
            x, _, y = r.split('=')[1].partition('-'); a = int(x); b = min(int(y or b), b)
            # The question whether it gives parts is answered after 0 to 60 ms: Chromium is then
            # anywhere between its first and its last byte.
            if r == 'bytes=0-0': time.sleep(int(self.path[5:7]) % 13 * 0.005)
        self.send_response(206 if r else 200)
        if r: self.send_header('Content-Range', 'bytes %d-%d/%d' % (a, b, SIZE))
        for h in (('Accept-Ranges', 'bytes'), ('ETag', '"1"'), ('Content-Type', 'application/octet-stream'), ('Content-Length', str(b - a + 1))): self.send_header(*h)
        self.end_headers()
        try: self.wfile.write(memoryview(BODY)[a:b + 1])
        except OSError: self.close_connection = True

class Server(ThreadingHTTPServer):
    daemon_threads = True
    def handle_error(self, *a): pass
srv = Server(('127.0.0.1', 8798), Files)
threading.Thread(target=srv.serve_forever, daemon=True).start()

prof = tempfile.mkdtemp(prefix='cons-prof-')
home = downloads_dir(prof)
names = ['race%02d.bin' % i for i in range(COUNT)]
def listed():
    try: return {e['name']: e['state'] for e in json.load(open(os.path.join(prof, 'Constellations', 'downloads.json')))}
    except (OSError, ValueError): return {}
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1)
    bridge({'type': 'open', 'url': 'about:blank'}); time.sleep(1)
    tab = json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))
    slow = 0
    for n in names:
        t = time.time()
        bridge({'type': 'navigate', 'view': tab, 'url': 'http://127.0.0.1:8798/' + n})
        wait(lambda: listed().get(n) not in (None, 'active'), 12, 0.05)
        slow = max(slow, time.time() - t)
    time.sleep(1)
    def whole(n):
        try: return open(os.path.join(home, n), 'rb').read() == BODY
        except OSError: return False
    bad = {n: (listed().get(n), whole(n)) for n in names if listed().get(n) != 'done' or not whole(n)}
    check('%d of %d arrive whole and are listed as done' % (COUNT - len(bad), COUNT), not bad, bad)
    check('...and none twice or in parts', sorted(f for f in os.listdir(home) if f.startswith('race')) == names, sorted(f for f in os.listdir(home) if f.startswith('race') and f not in names))
    check('...and quickly', slow < 5, round(slow, 1))
finally:
    kill(p); srv.shutdown()
    if WINDOWS:
        for n in os.listdir(home):
            if n.startswith('race'): os.remove(os.path.join(home, n))
    shutil.rmtree(prof, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
