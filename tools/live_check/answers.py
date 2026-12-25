"""Both OSes (Q-53): sums, units and currencies typed in the address bar are answered above it. Rates come
from a server of ours; what is typed is never sent. The sums themselves: tools/test_calc.js."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import threading
ASKED, UP = [], [True]


class Rates(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        ASKED.append(self.path)
        body = {'/ecb.xml': b"<Cube><Cube time='2026-12-24'><Cube currency='USD' rate='1.25'/><Cube currency='GBP' rate='0.8'/></Cube></Cube>",
                '/eur.json': b'{"date":"2026-12-25","eur":{"eur":1,"usd":2,"aed":7.345}}'}.get(self.path)
        if not UP[0] or body is None: self.send_error(503); return
        self.send_response(200); self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body)


server = ThreadingHTTPServer(('127.0.0.1', 0), Rates); server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ['CONSTELLATIONS_TEST_RATES'] = f'http://127.0.0.1:{server.server_address[1]}/'
from scenario import *

V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
VALUE = "document.querySelector('.helm-answer-value')?.textContent??null"


def call(method, params):
    s = cdp.ws_connect(ui_ws()); cdp.send(s, {"id": 1, "method": method, "params": params})
    while cdp.recv(s).get('id') != 1: pass
    s.close()


def key(k, code):
    call('Input.dispatchKeyEvent', {'type': 'rawKeyDown', 'key': k, 'code': k, 'windowsVirtualKeyCode': code, **({'text': '\r'} if k == 'Enter' else {})})
    call('Input.dispatchKeyEvent', {'type': 'keyUp', 'key': k, 'code': k, 'windowsVirtualKeyCode': code})


def typed(text):
    ui('window._focusHelm(); 1'); call('Input.insertText', {'text': text}); time.sleep(0.4)


prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    ui("window.copied=[];navigator.clipboard.writeText=async(t)=>{copied.push(t)}; 1")
    typed('20% of 150 + 5')
    check('a sum is answered as you type', V(VALUE) == '= 35', V(VALUE))
    check('over a page the answer is in the bar\'s hole', bool(wait(lambda: sum(r['width'] > 500 for r in V('window.__overlayRects()')) == 2, 3)))
    key('ArrowDown', 40); key('Enter', 13); time.sleep(0.4)
    check('Down and Enter copy it', V('copied') == ['35'], V('copied'))
    check('and say so', V("document.querySelector('.helm-answer-copy')?.textContent") == 'Copied')
    time.sleep(1)
    check('then the list goes away', V("document.querySelector('.helm-suggest')") is None and V('window.__uiState.page') == 'web')
    typed('5 ft 11 in to cm')
    check('a length', V(VALUE) == '= 180.34 cm', V(VALUE))
    check('no rates were fetched for that', ASKED == [], ASKED)
    x, y = V("(r=>[r.x+60,r.y+r.height/2])(document.querySelector('.helm-answer').getBoundingClientRect())")
    for kind in ('mousePressed', 'mouseReleased'):
        call('Input.dispatchMouseEvent', {'type': kind, 'x': x, 'y': y, 'button': 'left', 'clickCount': 1})
    time.sleep(0.3)
    check('a click copies it', V('copied') == ['35', '180.34'], V('copied'))
    time.sleep(1.2)
    typed('Page')
    check('words get no answer', V(VALUE) is None and V("!!document.querySelector('.helm-suggest-row')") is True, V(VALUE))
    ui('document.activeElement.blur(); 1')

    UP[0] = False
    typed('100 usd to gbp')
    check('without rates it says so', bool(wait(lambda: 'No exchange rates' in (V(VALUE) or ''), 5, 0.2)), V(VALUE))
    ui('document.activeElement.blur(); 1'); UP[0] = True; time.sleep(5.2)
    typed('100 usd to gbp')
    check('and tries again later', bool(wait(lambda: V(VALUE) == '= 64 GBP', 5, 0.2)), V(VALUE))
    check('which bank and which day', V("document.querySelector('.helm-answer-detail').textContent") == 'European Central Bank, 24 Dec', V("document.querySelector('.helm-answer-detail').textContent"))
    ui('document.activeElement.blur(); 1'); before = len(ASKED)
    typed('$100 in aed')
    check('others from the second list, both from the same day', V(VALUE) == '= 367.25 AED', V(VALUE))
    check('without fetching again', len(ASKED) == before, ASKED)
    check('nothing typed was sent', set(ASKED) <= {'/ecb.xml', '/eur.json'}, ASKED)
    if not WINDOWS:
        host.capture(os.path.join(ROOT, 'out', 'live', 'answers'), 1)
    ui('document.activeElement.blur(); 1')
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
