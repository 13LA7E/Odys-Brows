"""The assistant with a cloud provider: any form of its address works, a model name that doesn't exist is
said in words with the right one to pick, a refused key is told, and the answer can be closed."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring()

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
text = lambda s: ui('(document.querySelector(%s)||{}).innerText||""' % json.dumps(s))
RIGHT = 'maker/nemotron-3-nano-omni-30b-a3b-reasoning'
SHOWN = 'Nemotron 3 Nano Omni 30B A3B'
asked = []


class M(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def say(self, code, body, kind='application/json'):
        self.send_response(code); self.send_header('Content-Type', kind); self.end_headers(); self.wfile.write(body.encode())

    def do_GET(self):
        # like the real one: the list is open to everybody
        if self.path != '/v1/models': return self.say(404, '404 page not found', 'text/plain')
        self.say(200, json.dumps({'data': [{'id': i} for i in ('maker/llama-3-8b', RIGHT, 'other/embed-1b')]}))

    def do_POST(self):
        if self.path.startswith('/api/'): self.rfile.read(int(self.headers.get('Content-Length', 0))); self.send_error(404); return  # asked what it can do: it doesn't say
        body = json.loads(self.rfile.read(int(self.headers.get('Content-Length', 0))) or b'{}')
        asked.append((self.path, body.get('model')))
        if self.path != '/v1/chat/completions': return self.say(404, '404 page not found', 'text/plain')
        if 'bad' in self.headers.get('Authorization', ''): return self.say(401, '{"detail":"no"}')
        if body['model'] != RIGHT: return self.say(404, '404 page not found', 'text/plain')
        self.say(200, 'data: ' + json.dumps({'choices': [{'delta': {'content': 'Hello there.'}}]}) + '\n\ndata: [DONE]\n\n', 'text/event-stream')


msrv = TS(('127.0.0.1', 8772), M); threading.Thread(target=msrv.serve_forever, daemon=True).start()
HOST = 'http://127.0.0.1:8772'
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)


def test(address, model, key='good'):
    ui('window.__uiState.aiTestResult=null;1')
    bridge({'type': 'ai-test-connection', 'config': {'provider': 'cloud', 'endpoint': address, 'model': model, 'api_key': key}})
    return wait(lambda: V('window.__uiState.aiTestResult||null'), 15, 0.1) or {}


def ask(words):
    ui("(()=>{const i=document.querySelector('.helm input'); i.value=%s; i.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true})); return 1})()" % json.dumps(words))
    return wait(lambda: V('!!(window.__uiState.answer&&window.__uiState.answer.done)') and text('.ans-text'), 15, 0.1) or ''


open_ = lambda: V('!!document.querySelector(".answer-card:not(.leaving)")')
asking = lambda: V('window.__uiState.helm.kind') == 'asking'
gone = lambda: bool(wait(lambda: not open_() and not asking() and not V('!!document.querySelector(".page-dim:not(.leaving)")'), 3, 0.1))
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1)
    for address in (HOST + '/v1/chat/completions', HOST, HOST + '/v1/'):
        r = test(address, RIGHT)
        check('the address works as ' + address[len(HOST):], r.get('ok') is True, r)
    r = test(HOST + '/v1/chat/completions', SHOWN)
    check('a wrong model name is said, with the right one', r.get('ok') is False and 'no model called' in r['message'] and r['models'][:1] == [RIGHT], r)
    r = test(HOST, RIGHT, 'bad')
    check('a refused key is told, although the list is open to everybody', r.get('ok') is False and 'refused the API key' in r['message'], r)

    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    ui("window.__uiState.settingsSection='Odysseus';1"); time.sleep(0.3)
    bridge({'type': 'ai-save-config', 'config': {'provider': 'cloud', 'endpoint': HOST + '/v1/chat/completions', 'model': SHOWN, 'api_key': 'good'}}); time.sleep(0.8)
    ui('window.__uiState.aiEditConfig={provider:"cloud",endpoint:%s,model:%s,vision_model:%s,api_key:"good"};1' % (json.dumps(HOST), json.dumps(SHOWN), json.dumps(SHOWN)))
    test(HOST, SHOWN)
    pick = wait(lambda: text('.ai-model-pick'), 5, 0.1)
    check('Settings offers the right name', pick == RIGHT, pick)
    ui('document.querySelector(".ai-model-pick").click()')
    ok = wait(lambda: (V('window.__uiState.aiTestResult||{}') or {}).get('ok'), 10, 0.1)
    check('a press takes it, for pictures too, and tests it', bool(ok) and V('[window.__uiState.aiEditConfig.model,window.__uiState.aiEditConfig.vision_model]') == [RIGHT, RIGHT] and asked[-1][1] == RIGHT)

    bridge({'type': 'run-command', 'id': 'ask'}); time.sleep(0.5)
    said = ask('hello')
    check('the answer says what is wrong and where to change it', 'no model called' in said and RIGHT in said and 'Settings' in said, said)
    folder = os.environ.get('AI_SHOT')
    if folder:
        s = cdp.ws_connect(ui_ws()); cdp.send(s, {'id': 1, 'method': 'Page.captureScreenshot', 'params': {'format': 'png'}})
        while True:
            m = cdp.recv(s)
            if m.get('id') == 1: break
        s.close(); import base64; open(os.path.join(folder, 'answer.png'), 'wb').write(base64.b64decode(m['result']['data']))
    ui('document.querySelector(".ans-close").click()')
    check('the cross closes the answer and gives the address bar back', gone())
    for way, how in (('Esc, wherever the keyboard is', 'document.activeElement.blur();document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true,cancelable:true}))'),
                     ('a click beside it', 'document.querySelector(".page-dim").click()'), ('the word Ask', 'document.querySelector(".mode-chip").click()')):
        bridge({'type': 'run-command', 'id': 'ask'}); time.sleep(0.4); ask('hello')
        was = open_(); ui('(()=>{%s;return 1})()' % how)
        check('so does ' + way, was and gone())
    bridge({'type': 'ai-save-config', 'config': {'provider': 'cloud', 'endpoint': HOST + '/v1/chat/completions', 'model': RIGHT}}); time.sleep(0.8)
    bridge({'type': 'run-command', 'id': 'ask'}); time.sleep(0.4)
    said = ask('hello')
    check('with the right name it answers', 'Hello there.' in said, said)
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
