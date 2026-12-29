"""S-02: files of this computer in the Helm. What begins with a colon reaches our own file search and
nothing else: a search engine and an AI server stand ready here and must never hear of it."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
import base64, socket
host.fake_keyring()
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
SHOTS = os.path.join(ROOT, 'out', 'live')

# ---- everything the browser asks of the web or of the AI ----
heard = []
get = H.do_GET
def do_GET(self):
    heard.append(self.path)
    if self.path.startswith('/search'): self.path = '/b.html'
    get(self)
H.do_GET = do_GET

class AI(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def answer(self, kind, body):
        self.send_response(200); self.send_header('Content-Type', kind); self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self): self.answer('application/json', json.dumps({'models': [{'name': 'llama3:latest'}], 'data': [{'id': 'llama3'}]}).encode())
    def do_POST(self):
        heard.append(self.rfile.read(int(self.headers.get('Content-Length', 0))).decode())
        self.answer('text/event-stream', b'data: {"choices": [{"delta": {"content": "hello"}}]}\n\ndata: [DONE]\n\n')
asrv = TS(('127.0.0.1', 8766), AI); threading.Thread(target=asrv.serve_forever, daemon=True).start()

# ---- the files, and a file search that knows them ----
work = tempfile.mkdtemp(prefix='cons-files-'); home = os.path.join(work, 'home')
os.makedirs(os.path.join(home, 'Documents', 'secretword folder'))
def make(name, content='x'):
    path = os.path.join(os.fsencode(home), b'Documents', name if isinstance(name, bytes) else name.encode())
    with open(path, 'w') as f: f.write(content)
    return path
FILES = [make('secretword.pdf'), make('secretword.sh', '#!/bin/sh\ntouch %s/ran' % work), make(b'secretword caf\xe9.txt'),
         make('secretword gpj\u202egnp.txt'), os.path.join(os.fsencode(home), b'Documents', b'secretword folder'), make('secretword gone.txt')]
asked = []; mode = {'state': 'ready', 'wait': 0}
def serve(client):
    rest = b''
    with client:
        while True:
            data = client.recv(65536)
            if not data: return
            rest += data
            while b'\0' in rest:
                message, rest = rest.split(b'\0', 1); call = json.loads(message)
                if call['method'].endswith('Status'): answer = {'state': mode['state'], 'version': 'x'}
                else:
                    text = call['parameters']['text']; asked.append(text); time.sleep(mode['wait'])
                    files = [f for f in FILES if text.lower() in os.path.basename(f).decode('utf-8', 'replace').lower()]
                    answer = {'files': [{'name': os.path.basename(f).decode('utf-8', 'replace'), 'path': f.decode('utf-8', 'replace'),
                                         'pathBytes': base64.b64encode(f).decode(), 'kind': 'folder' if os.path.isdir(f) else 'file', 'size': 1, 'modified': 1} for f in files]}
                try: client.sendall(json.dumps({'parameters': answer}).encode() + b'\0')
                except OSError: return   # given up: something newer was typed
SOCKET = os.path.join(work, 'socket')
def start_service():
    l = socket.socket(socket.AF_UNIX); l.bind(SOCKET); l.listen()
    def loop():
        while True:
            try: c = l.accept()[0]
            except OSError: return
            threading.Thread(target=serve, args=(c,), daemon=True).start()
    threading.Thread(target=loop, daemon=True).start()
os.environ['CONSTELLATIONS_STAR_INDEX'] = SOCKET

# ---- a system that notes what it is asked to open ----
os.makedirs(os.path.join(work, 'bin')); note = os.path.join(work, 'opened')
for name in ('xdg-open', 'dbus-send'):
    path = os.path.join(work, 'bin', name)
    # The file manager does not answer, so a file is shown by opening its folder.
    open(path, 'w').write('#!/bin/sh\n%s' % ('exit 1\n' if name == 'dbus-send' else 'printf "%%s\\n" "$1" >> %s\n' % note))
    os.chmod(path, 0o755)
os.environ['PATH'] = os.path.join(work, 'bin') + os.pathsep + os.environ['PATH']
os.environ['HOME'] = home
opened = lambda: open(note, 'rb').read().splitlines() if os.path.exists(note) else []

rows = lambda: V("[...document.querySelectorAll('.helm-suggest-row')].map(r => [...(r.children.length ? r.children : [r])].map(c => c.textContent))")
field = lambda: V("(i => i && i.style.display !== 'none' ? i.value : null)(document.querySelector('.helm-input'))")
cards = lambda: V("[...document.querySelectorAll('.permission-card')].map(c => c.innerText)")
def type_in(text, pause=0.5):
    ui("(() => { window._focusHelm(); const i = document.querySelector('.helm-input'); i.value = %s;"
       "i.setSelectionRange(i.value.length, i.value.length);"
       "i.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertText'})); return 1 })()" % json.dumps(text))
    time.sleep(pause)
def key(name, ctrl=False, pause=0.6):
    ui("document.querySelector('.helm-input').dispatchEvent(new KeyboardEvent('keydown', {key: '%s', ctrlKey: %s, bubbles: true, cancelable: true})); 1" % (name, json.dumps(ctrl)))
    time.sleep(pause)
def press(label):
    ui("[...document.querySelectorAll('.permission-card button')].find(b => b.textContent === %s).click(); 1" % json.dumps(label)); time.sleep(0.6)
def start(args):
    prof = tempfile.mkdtemp(prefix='cons-prof-'); os.makedirs(os.path.join(prof, 'Constellations'))
    json.dump({'searchEngine': 'Custom', 'customEngine': {'name': 'Here', 'url': 'http://127.0.0.1:%d/search?q=%%s' % SRV}},
              open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
    p = launch(args, prof); wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    return p, prof
def ask(text):
    ui("(() => { const i = document.querySelector('.helm input[placeholder^=Ask]'); i.value = %s; i.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', bubbles: true, cancelable: true})); return 1 })()" % json.dumps(text)); time.sleep(1)
leaked = lambda: [h for h in heard if 'secret' in h.lower() or 'folder' in h.lower()]

p, prof = start([])
try:
    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/a.html' % SRV}); wait(lambda: page_ws('/a.html'), 12); time.sleep(1.5)
    bridge({'type': 'ai-save-config', 'config': {'provider': 'local', 'endpoint': 'http://127.0.0.1:8766', 'model': 'llama3'}}); time.sleep(1)

    type_in(':secretword')
    check('without the service: a short line, no rows', rows() == [["File search isn't running on this computer."]], rows())
    key('Enter'); check('Enter then does nothing', field() == ':secretword' and leaked() == [], [field(), leaked()])
    start_service()

    type_in(':')
    check('a colon alone says what it is for', len(rows()) == 1 and rows()[0][0].startswith('Files on this computer') and asked == [], rows())
    type_in(': SecretWord ')
    r = rows()
    check('name, folder and kind', len(r) == 6 and r[0] == ['secretword.pdf', '~/Documents', 'Show in folder'] and r[4] == ['secretword folder', 'Folder  ·  ~/Documents'], r)
    check('a name that turns the writing direction shows it', r[3][0] == 'secretword gpj\ufffdgnp.txt', r[3][0])
    key('ArrowDown'); check('the arrows leave the text as it is', field() == ': SecretWord ' and 'Show in folder' in rows()[1], [field(), rows()[1]])
    key('Escape')

    kept = []
    for pause in (0.4, 0, 0.05, 0.1):   # right after Ctrl+L too: a lost colon would send the rest to the web
        host.press('ctrl+l'); time.sleep(pause); host.type_text(':secretword'); time.sleep(0.8); kept.append(field())
        if pause != 0.1: host.press('Escape'); time.sleep(0.3)
    check('real keys, also right after Ctrl+L: every letter arrives', kept == [':secretword'] * 4 and len(rows()) == 6, [kept, rows()])
    host.capture(os.path.join(SHOTS, 'files'), 1)
    ui("(()=>{const s=window.__uiState;s.helm={...s.helm,bookmarked:!s.helm.bookmarked,again:1};window.dispatchEvent(new Event('resize'));return import('./shell.js').then(m=>m.renderShell(document.getElementById('app'),s))})()"); time.sleep(0.5)
    gone = rows(); host.press('Return'); time.sleep(0.6)
    check('a redraw keeps the text, and Enter brings the list back', gone == [] and field() == ':secretword' and len(rows()) == 6 and opened() == [], [gone, field(), len(rows()), opened()])
    host.press('Escape'); time.sleep(0.4)

    type_in(':secretword.pdf'); key('Enter')
    check('Enter opens the first one', opened() == [FILES[0]] and field() is None, [opened(), field()])
    type_in(':secretword.pdf'); key('Enter', ctrl=True)
    check('Ctrl+Enter shows it in its folder', opened()[1:] == [os.path.dirname(FILES[0])], opened())
    type_in(':secretword caf'); key('Enter')
    check('a name that is not UTF-8 opens the right file', opened()[2:] == [FILES[2]], opened())
    type_in(':secretword folder'); key('Enter')
    check('a folder opens', opened()[3:] == [FILES[4]], opened())

    type_in(':secretword.sh'); key('Enter')
    check('a script asks first', len(opened()) == 4 and len(cards()) == 1 and 'can run code' in cards()[0] and '~/Documents' in cards()[0], cards())
    check('and the text is gone from the Helm', field() is None, field())
    host.capture(os.path.join(SHOTS, 'files-ask'), 1)
    press('Don’t open'); check('no means no', len(opened()) == 4 and cards() == [], [opened(), cards()])
    type_in(':secretword.sh'); key('Enter'); press('Open it')
    check('yes opens it, once', opened()[4:] == [FILES[1]] and cards() == [], opened())
    type_in(':secretword gone'); os.remove(FILES[5]); key('Enter')
    check('a file that is gone by now says so', len(opened()) == 5 and any('there any more' in c for c in cards()), cards())
    press('OK')

    # Typing fast: only the newest text is answered.
    asked.clear(); mode['wait'] = 0.3
    for n in range(3, 11): type_in(':' + 'secretword'[:n], 0.02)
    begun = time.time(); wait(lambda: any('.sh' in x[0] for x in rows()) and 'secretword' in asked, 5, 0.05); took = time.time() - begun; mode['wait'] = 0
    check('fast typing: the newest text does not wait for the older ones', took < 1 and asked[-1] == 'secretword', [round(took, 2), asked])
    mode['wait'] = 0.5; type_in(':secretword folder', 0.05); before = len(opened()); key('Enter', pause=0.1)
    check('Enter does not open rows of older text', len(opened()) == before and field() == ':secretword folder', opened()[before:])
    type_in('secre', 1); mode['wait'] = 0
    check('the colon deleted: no files come after it', not any('~/Documents' in ' '.join(x) for x in rows()), rows())
    key('Escape')

    # The assistant's box, which would send everything to the AI.
    check('(nothing heard so far)', leaked() == [], leaked())
    ui("import('./shell.js').then(m => m.toggleAsk(document.getElementById('app'), window.__uiState)); 1"); time.sleep(0.8)
    ask(':secretword.pdf')
    check('a colon in the box for the AI: files, not the AI', field() == ':secretword.pdf' and len(rows()) == 1 and leaked() == [], [field(), rows(), leaked()])
    key('Escape')
    ui("import('./shell.js').then(m => m.toggleAsk(document.getElementById('app'), window.__uiState)); 1"); time.sleep(0.8)
    ask('plainword to the ai'); check('(what has no colon does reach the AI)', any('plainword to the ai' in h for h in heard), heard[-2:])
    ui("import('./shell.js').then(m => m.toggleAsk(document.getElementById('app'), window.__uiState)); 1"); time.sleep(0.8)
    type_in('plainword'); key('Enter', pause=1.5)
    check('(and a search does reach the search engine)', any(h.startswith('/search?q=plainword') for h in heard), heard[-3:])
    type_in('2*21'); check('sums still work', rows() and '42' in rows()[0][0], rows()); key('Escape')
    urls = V('window.__uiState.tabs.map(t => t.url)')
    for text in (':8080', '::secretword', '\uff1asecretword', '  :secret\nword', ':https://127.0.0.1/secretword'):
        type_in(text, 0.2); n = len(opened()); key('Enter'); key('Escape', pause=0.1)
    time.sleep(1)
    check('nothing with a colon went anywhere', leaked() == [] and not any('8080' in h for h in heard) and V('window.__uiState.tabs.map(t => t.url)') == urls, [leaked(), urls])
finally:
    kill(p)
told = [f for dp, _, fn in os.walk(prof) for f in (os.path.join(dp, x) for x in fn) if os.path.isfile(f) and b'secretword' in open(f, 'rb').read()]
check('nothing about it is kept in the profile', told == [], told)

asked.clear(); heard.clear()
p, prof = start(['--private'])
try:
    type_in(':secretword')
    check('a private window: off, and the service is not asked', rows() == [['File search is off in private windows.']] and asked == [], [rows(), asked])
    key('Enter'); time.sleep(1); check('nor does it go to the search engine', leaked() == [], leaked())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
