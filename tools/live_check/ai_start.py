"""H9, the start of the AI page: one thing to look at, the tools behind the plus, and the list over the
page where there is no room beside it. With pictures in out/live."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
click = lambda sel: (ui("document.querySelector('%s').click(); 1" % sel), time.sleep(0.5))
BOX = "(() => { const r = document.querySelector('%s').getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top), Math.round(r.right), Math.round(r.bottom)] })()"
box = lambda sel: V(BOX % sel)
shot = lambda name: host.capture(os.path.join(ROOT, 'out', 'live', 'ai-start-' + name), 1)


def key(name, code, text=None):
    s = cdp.ws_connect(ui_ws())
    for i, kind in enumerate(['keyDown', 'keyUp'], 1):
        cdp.send(s, {'id': i, 'method': 'Input.dispatchKeyEvent', 'params': {'type': kind, 'key': name, 'code': name, 'windowsVirtualKeyCode': code, **({'text': text} if text and kind == 'keyDown' else {})}})
        while cdp.recv(s).get('id') != i: pass
    s.close(); time.sleep(0.3)


class M(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self): self.send_response(404); self.end_headers()
    def do_POST(self):
        if self.path.startswith('/api/'): self.rfile.read(int(self.headers.get('Content-Length', 0))); self.send_error(404); return  # asked what it can do: it doesn't say
        self.rfile.read(int(self.headers.get('Content-Length', 0)))
        self.send_response(200); self.send_header('Content-Type', 'text/event-stream'); self.end_headers()
        self.wfile.write(b'data: ' + json.dumps({'choices': [{'delta': {'content': 'Hello there.'}}]}).encode() + b'\n\ndata: [DONE]\n\n')
threading.Thread(target=http.server.ThreadingHTTPServer(('127.0.0.1', 8773), M).serve_forever, daemon=True).start()

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'ai-save-config', 'config': {'provider': 'local', 'endpoint': 'http://127.0.0.1:8773', 'model': 'mock'}}); time.sleep(1)
    bridge({'type': 'navigate', 'url': 'constellations://chat'})
    check('the AI page opens', wait(lambda: V("!!document.querySelector('.chat-empty')"), 8)); time.sleep(0.8)
    page, form, hello, begin = box('.chat-main'), box('.chat-form'), box('.chat-empty h1'), box('.chat-begin')
    check('greeting, field and beginnings stand in this order', hello[3] < form[1] < begin[1], [hello, form, begin])
    mid = (form[1] + form[3]) / 2 / page[3]
    check('the field is in the middle', 0.35 < mid < 0.6 and abs((form[0] + form[2]) - (page[0] + page[2])) <= 2, [mid, page, form])
    check('it has the keyboard', V("document.activeElement.className") == 'chat-input')
    check('nothing else asks for attention', V("[...document.querySelectorAll('.chat-form button:not(.chat-tab-chip)')].filter(b => b.offsetWidth).length") == 4 and V("document.querySelector('.chat-title').textContent") == '')
    shot('wide')
    click('.chat-plus')
    pop = box('.chat-pop')
    check('the plus opens what can go along, and the two switches', V("document.querySelectorAll('.chat-pop-item').length") == 5 and V("document.querySelectorAll('.chat-pop-switch').length") == 2)
    check('... all of it on the page', pop[1] >= 0 and pop[3] <= page[3] and pop[2] <= page[2], [pop, page])
    shot('plus')
    first = V("document.activeElement.textContent"); key('ArrowDown', 40)
    check('the arrows go through it', first.startswith('Pictures') and V("document.activeElement.textContent").startswith('The page'), first)
    key('Escape', 27)
    check('Esc closes it and goes back to the plus', V("getComputedStyle(document.querySelector('.chat-pop')).display") == 'none' and V("document.activeElement.className").find('chat-plus') >= 0)
    click('.chat-plus'); ui("document.querySelectorAll('.chat-pop-item')[1].click(); 1"); time.sleep(0.3)
    check('the page you were on shows as a piece that can be taken away', V("document.querySelector('.chat-page-chip').offsetWidth") > 0)
    click('.chat-page-chip'); check('... and is', V("!document.querySelector('.chat-page-chip')"))
    # the first message: the field goes down
    ui("document.querySelector('.chat-input').value = 'Hello'; document.querySelector('.chat-send').click(); 1"); time.sleep(1.5)
    low = box('.chat-form')
    check('with the first message the field goes down to its place', low[1] > form[1] + 80 and V("document.querySelectorAll('.chat-msg').length") == 2, [form, low])
    check('... and nothing of the start is left', V("document.querySelectorAll('.chat-empty, .chat-suggestion').length") == 0 and V("document.querySelector('.chat-inputbar').style.transform") == '')
    shot('talk')
    # small windows
    host.resize(40, 40, 760, 640); time.sleep(1.5)
    away = box('.chat-side')
    check('in a narrow window the list is away', away[2] <= box('.chat-page')[0] + 1 and V("document.querySelector('.chat-side').inert"), away)
    click('.chat-side-toggle'); time.sleep(0.5)
    side, main = box('.chat-side'), box('.chat-main')
    check('... comes over the page, which stays as wide', side[2] > side[0] + 200 and main[0] < side[2] and V("document.activeElement.className") == 'chat-search', [side, main])
    shot('list')
    key('Escape', 27); time.sleep(0.5)
    check('Esc puts it away', V("document.querySelector('.chat-side').inert") and 'chat-side-toggle' in V("document.activeElement.className"))
    click('.chat-side-toggle'); click('.chat-new'); time.sleep(0.8)
    page, form = box('.chat-main'), box('.chat-form')
    check('New chat starts again, and the list is away', V("!!document.querySelector('.chat-empty')") and V("document.querySelector('.chat-side').inert"))
    check('everything of the start is on the page', form[0] >= page[0] and form[2] <= page[2] and box('.chat-begin')[3] <= page[3], [page, form, box('.chat-begin')])
    shot('narrow')
    host.resize(40, 40, 760, 480); time.sleep(1.5)
    helm = box('.helm')
    check('in a low one the field is there and clear of the Helm', 0 < box('.chat-form')[1] and box('.chat-form')[3] <= helm[1] and box('.chat-empty h1')[1] >= 0, [box('.chat-form'), helm])
    shot('low')
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
