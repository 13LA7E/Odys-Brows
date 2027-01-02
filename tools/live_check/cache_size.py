"""Both OSes (Q-40): the browser keeps more than 256 MB of site files on disk: files saved first are still
there after 400 MB more, and after a restart. Local, no internet."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ASKED = {}
BLOCK = os.urandom(4_000_000)


class Files(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *a): pass
    def do_GET(self):
        ASKED[self.path] = ASKED.get(self.path, 0) + 1
        body = b'<title>Files</title>files' if self.path == '/' else self.path.encode() + BLOCK
        self.send_response(200); self.send_header('Content-Type', 'text/html' if self.path == '/' else 'text/plain')
        self.send_header('Cache-Control', 'no-store' if self.path == '/' else 'max-age=86400')
        self.send_header('Content-Length', str(len(body))); self.end_headers()
        try: self.wfile.write(body)
        except OSError: pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Files); server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}/'
prof = tempfile.mkdtemp(prefix='cons-prof-')
GET = "(async()=>{let n=0;for(let i=%d;i<%d;i++)n+=(await(await fetch('/f'+i)).arrayBuffer()).byteLength;return n})()"


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'open', 'url': BASE})
    ws = wait(lambda: page_ws(BASE), 10)
    # Its address is there before its document is: a question asked in between is lost with the document it was asked in.
    early = ev(ws, '[document.title, document.readyState, location.href]'); print('   the page at first:', early)
    wait(lambda: ev(ws, "document.readyState + document.title") == 'completeFiles', 10, .1)
    return p, ws


p, ws = start()
try:
    got = ev(ws, GET % (0, 100)); check('400 MB of files are loaded', isinstance(got, int) and got > 400_000_000, got)
    time.sleep(2)
    ev(ws, GET % (0, 5))
    check('the first ones are still kept', all(ASKED[f'/f{i}'] == 1 for i in range(5)), [ASKED[f'/f{i}'] for i in range(5)])
    bridge({'type': 'close-window'}); p.wait(20)
finally:
    kill(p)
p, ws = start()
try:
    ev(ws, GET % (0, 100))
    again = sum(n - 1 for f, n in ASKED.items() if f.startswith('/f') and f != '/favicon.ico')
    check('... also after a restart: nothing is loaded again', again == 0, f'{again} of 100 again')
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
