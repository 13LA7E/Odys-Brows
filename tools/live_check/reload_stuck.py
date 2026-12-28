"""Both OSes (Q-39): reloading a page that is stuck loading takes new connections; an ordinary reload, and
one while a download runs, leaves the other tabs' connections alone. Local pages, no internet."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ASKED = {}                     # path -> the ports it was asked from, in order
STUCK = [True]


class Slow(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *a): pass
    def reply(self, body, kind='text/html', length=None):
        self.send_response(200); self.send_header('Content-Type', kind); self.send_header('Cache-Control', 'no-store')
        self.send_header('Content-Length', str(length or len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        name = self.path.split('?')[0]
        ASKED.setdefault(name, []).append(self.client_address[1])
        try:
            if name == '/stuck.html':
                self.reply(b'<title>Stuck</title><p>page<img src=/pic?1><img src=/pic?2><script src=/part.js></script>')
            elif name == '/part.js':
                end = time.time() + 60
                while STUCK[0] and time.time() < end: time.sleep(0.1)
                self.reply(b'window.partHere = 1', 'text/javascript')
            elif name == '/pic':
                time.sleep(0.4)   # so that each needs a connection of its own, and those are free at the reload
                self.reply(b'x')
            elif name == '/other.html':
                self.reply(b"<title>Other</title><script>window.cut='no';fetch('/stream').then(async r=>{const d=r.body.getReader();"
                           b"while(!(await d.read()).done);window.cut='ended'}).catch(e=>{window.cut='cut'})</script>")
            elif name in ('/stream', '/file.bin'):
                self.send_response(200); self.send_header('Content-Type', 'application/octet-stream')
                size = 60 if name == '/file.bin' else 100000
                if name == '/file.bin': self.send_header('Content-Disposition', 'attachment; filename="file.bin"')
                self.send_header('Content-Length', str(size * 1000)); self.end_headers()
                for _ in range(size): self.wfile.write(b'x' * 1000); self.wfile.flush(); time.sleep(0.2)
            else:
                self.reply(b'x')
        except OSError: pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Slow); server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'
prof = tempfile.mkdtemp(prefix='cons-prof-')
os.makedirs(os.path.join(prof, 'Constellations'))
# One connection: Chromium does the download itself, which is the case that must be left alone.
json.dump({'connections': 1}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
active = lambda: ui('window.__uiState.activeTab')
cut = lambda: ev(page_ws('other.html'), 'window.cut')
parts = lambda: len(ASKED.get('/part.js', []))
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'open', 'url': BASE + '/other.html'})
    check('another tab has an open connection', wait(lambda: ASKED.get('/stream') and cut() == 'no', 10, 0.2))
    bridge({'type': 'open', 'url': BASE + '/stuck.html'})
    wait(lambda: parts() == 1, 10, 0.1); view = active()
    time.sleep(1)
    first = sum(ASKED.values(), [])
    bridge({'type': 'reload', 'view': view})
    check('a reload soon after asks again', wait(lambda: parts() == 2, 10, 0.1), ASKED.get('/part.js'))
    time.sleep(0.5)
    check('... over a connection it has', ASKED['/stuck.html'][-1] in first, (first, ASKED['/stuck.html']))
    check('... and leaves the other tab alone', cut() == 'no', cut())

    ev(page_ws('other.html'), "(()=>{const a=document.createElement('a');a.href='/file.bin';a.download='';document.body.append(a);a.click()})()", True)
    check('a download of the engine runs', wait(lambda: '/file.bin' in ASKED, 10, 0.1))
    time.sleep(5.5)
    bridge({'type': 'reload', 'view': view})
    wait(lambda: parts() == 3, 10, 0.1); time.sleep(0.5)
    check('stuck, but a download runs: only asked again', parts() == 3 and cut() == 'no', (parts(), cut()))
    done = lambda: [f for f in os.listdir(downloads_dir(prof)) if f == 'file.bin' and os.path.getsize(os.path.join(downloads_dir(prof), f)) == 60000]
    check('the download is whole', wait(done, 20, 0.3), os.listdir(downloads_dir(prof)))
    time.sleep(1.5)

    before = set(sum(ASKED.values(), []))
    count = {name: len(ports) for name, ports in ASKED.items()}
    good = parts()
    bridge({'type': 'reload', 'view': view})
    check('stuck: it is asked again', wait(lambda: parts() > good, 10, 0.1), ASKED['/part.js'])
    after = {name: ports[count.get(name, 0):] for name, ports in ASKED.items()}
    check('... over new connections only', not before & set(sum(after.values(), [])), (sorted(before), after))
    STUCK[0] = False
    check('the page gets there', wait(lambda: ev(page_ws('stuck.html'), 'window.partHere') == 1, 10, 0.2))
    n = len(ASKED['/stuck.html'])
    time.sleep(6)
    bridge({'type': 'open', 'url': BASE + '/other.html?2'}); time.sleep(1.5)
    bridge({'type': 'reload', 'view': view})
    wait(lambda: len(ASKED['/stuck.html']) > n, 10, 0.1); time.sleep(0.5)
    check('a page that is there reloads as ever', ev(page_ws('other.html?2'), 'window.cut') == 'no')
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
