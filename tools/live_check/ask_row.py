"""Both OSes: with an AI set up, "Ask" is among the suggestions for whatever is typed, at any length, also in a
narrow window and right after a start; not for an address, and not without an AI. By mouse and by keyboard."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

asked = []


class M(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def do_POST(self):
        if self.path.startswith('/api/'): self.rfile.read(int(self.headers.get('Content-Length', 0))); self.send_error(404); return  # asked what it can do: it doesn't say
        asked.append(json.loads(self.rfile.read(int(self.headers.get('Content-Length', 0))) or b'{}')['messages'][-1]['content'])
        self.send_response(200); self.send_header('Content-Type', 'text/event-stream'); self.end_headers()
        self.wfile.write(b'data: {"choices":[{"delta":{"content":"So."}}]}\n\ndata: [DONE]\n\n')


threading.Thread(target=TS(('127.0.0.1', 8772), M).serve_forever, daemon=True).start()
LONG = 'what is the difference between a solar eclipse and a lunar eclipse and when will the next one be seen from northern europe'
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
start = lambda: launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
key = lambda k: ui(f"document.querySelector('.helm input').dispatchEvent(new KeyboardEvent('keydown',{{key:{json.dumps(k)},bubbles:true,cancelable:true}})); 1")


def typed(words):
    ui('window._focusHelm(); 1'); time.sleep(0.3)
    ui(f"(()=>{{const i=document.querySelector('.helm input');i.value={json.dumps(words)};i.dispatchEvent(new InputEvent('input',{{bubbles:true}}));return 1}})()")
    time.sleep(0.7)


def row():
    """The word, if it is really to be seen: inside the list and the window."""
    return ui("""(()=>{const r=document.querySelector('.helm-ask');if(!r)return null;const w=r.lastElementChild.getBoundingClientRect(),b=r.parentElement.getBoundingClientRect();
      return w.width>10&&w.left>=b.left&&w.right<=b.right+1&&w.top>=b.top-1&&w.bottom<=b.bottom+1&&w.right<=innerWidth&&w.top>=0?r.lastElementChild.textContent:'cut off '+[w.left,w.right,b.right,w.top,b.top]})()""")


def leave():
    key('Escape'); time.sleep(0.2); key('Escape'); time.sleep(0.3)


p = start()
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    typed('how far is the moon'); check('no AI: nothing to ask', row() is None, row()); leave()
    bridge({'type': 'ai-save-config', 'config': {'provider': 'local', 'endpoint': 'http://127.0.0.1:8772', 'model': 'mock'}}); time.sleep(1)
    kill(p); p = start()
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    for name, words in (('one word', 'moon'), ('a question', 'how far is the moon'), ('a long one', LONG), ('a very long one', ' '.join([LONG] * 5)), ('one with an address in it', 'is example.com down or is it only me')):
        typed(words); check(f'right after a start, "Ask" is there for {name}', row() == 'Ask', row())
        if name == 'a long one': host.screenshot(os.path.join(ROOT, 'out', 'ask-row.png')) if hasattr(host, 'screenshot') else None
        leave()
    for words in ('example.com', 'https://example.com/a?b=c', 'localhost:3000'):
        typed(words); check(f'not for {words}', row() is None, row()); leave()
    typed(LONG)
    n = ui("[...document.querySelector('.helm-ask').parentElement.children].findIndex(e=>e.matches('.helm-ask'))")
    for _ in range(n + 1): key('ArrowDown')
    time.sleep(0.2)
    check('the arrow keys leave what is typed as it is', ui("document.querySelector('.helm input').value") == LONG, ui("document.querySelector('.helm input').value"))
    key('Enter'); check('Enter on it asks with all the words', wait(lambda: asked and LONG in asked[-1], 8, 0.2), asked[-1:])
    bridge({'type': 'run-command', 'id': 'ask'}); time.sleep(0.6); leave()
    asked.clear(); typed(LONG + ' again')
    ui("document.querySelector('.helm-ask').dispatchEvent(new MouseEvent('mousedown',{bubbles:true,cancelable:true})); 1")
    check('a click on it does too', wait(lambda: asked and 'again' in asked[-1], 8, 0.2), asked[-1:])
    leave(); host.main_window()
    if not WINDOWS:
        bridge({'type': 'run-command', 'id': 'ask'}); time.sleep(0.4); leave()
        host._x('windowsize', '--sync', str(host.main_window()[0]), '720', '560'); time.sleep(1.5)
        typed(LONG); check('there in a small window', row() == 'Ask', row()); leave()
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
