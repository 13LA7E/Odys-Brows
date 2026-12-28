"""Sign-in forms as sites really build them: no form at all, name and password on two pages, a
password that is wrong, a changed password, "show password", a frame of another site."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring()

PAGES = {
    'plain': '<form method=post action=/in><input id=u name=user><input id=p type=password name=p><button id=go>Go</button></form>',
    # Nothing is submitted: a script asks the server and draws the next page itself.
    'app': '''<div id=box><input id=u name=user><input id=p type=password><button id=eye type=button onclick="p.type='text'">Show</button>
      <button id=go type=button onclick="setTimeout(()=>{if(p.value==='wrong')p.value='';else box.textContent='Welcome'},300)">Go</button></div>''',
    'name': '<form action=/word><input id=u name=user autocomplete=username><button id=go>Next</button></form>',
    'word': '<form method=post action=/in><input id=p type=password name=p autocomplete=current-password><button id=go>Go</button></form>',
    'change': '''<form method=post action=/in><input id=u name=username autocomplete=username value=alice><input id=o type=password name=o>
      <input id=n type=password name=n><input id=c type=password name=c><button id=go>Change</button></form>''',
    'framed': '<p>A page around it</p><iframe id=f src="http://localhost:%d/plain" width=500 height=200></iframe>' % SRV,
    'news': '<form><input id=u type=email name=email placeholder="Our newsletter"><button id=go type=button>Subscribe</button></form>',
}

def page(self, name, code=200):
    body = ('<!doctype html><title>%s</title>%s<div style="height:600px"></div>' % (name, PAGES.get(name, '<p>ok</p>'))).encode()
    self.send_response(code); self.send_header('Content-Type', 'text/html'); self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body)

def do_GET(self): page(self, self.path.strip('/').split('?')[0])
def do_POST(self):
    sent = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode()
    page(self, 'plain' if 'p=wrong' in sent else 'done')   # a wrong password: the form again
H.do_GET, H.do_POST = do_GET, do_POST

prof = tempfile.mkdtemp(prefix='cons-prof-')
os.makedirs(os.path.join(prof, 'Constellations'), exist_ok=True)
S = lambda e: json.loads(ui(f'JSON.stringify({e})'))
prompt = lambda kind: S('(window.__uiState.prompts||[]).find(p=>p.kind=="%s")||null' % kind)
offered = lambda t=5: wait(lambda: prompt('save-login'), t, .2)
asked = lambda t=5: wait(lambda: prompt('fill-choice'), t, .2)
vault = lambda: S('window.__uiState.vaultEntries||[]')

def answer(label):
    ok = wait(lambda: ui("(()=>{const b=[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent===%s);b&&b.click();return !!b})()" % json.dumps(label)), 4, .2)
    time.sleep(.7); return ok

def go(name, host='127.0.0.1'):
    bridge({'type': 'navigate', 'view': S('window.__uiState.activeTab'), 'url': 'http://%s:%d/%s' % (host, SRV, name)})
    wait(lambda: ev(page_ws('/' + name), "document.readyState==='complete'"), 8, .2); time.sleep(.3)
    return page_ws('/' + name)

def type_in(pw, **what):
    ev(pw, "(()=>{for(const [k,v] of Object.entries(%s)){const e=document.getElementById(k);e.value=v;e.dispatchEvent(new Event('input',{bubbles:true}))}})()" % json.dumps(what), gesture=True)
press = lambda pw, what='go': ev(pw, "document.getElementById('%s').click()" % what, gesture=True)
value = lambda pw, what: ev(pw, "document.getElementById('%s').value" % what)

def click(pw, x, y):
    s = cdp.ws_connect(pw)
    for i, t in enumerate(('mousePressed', 'mouseReleased')):
        cdp.send(s, {"id": i + 1, "method": "Input.dispatchMouseEvent", "params": {"type": t, "x": x, "y": y, "button": "left", "clickCount": 1}})
        while cdp.recv(s).get('id') != i + 1: pass
    s.close()
def click_on(pw, what):
    r = json.loads(ev(pw, "(()=>{const r=document.getElementById('%s').getBoundingClientRect();return JSON.stringify([r.left+r.width/2,r.top+r.height/2])})()" % what)); click(pw, *r)

urls = os.path.join(prof, 'urls.txt'); open(urls, 'w').write('http://127.0.0.1:%d/start\n' % SRV)
p = launch(['--urls-file=' + urls], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'vault-list'})

    pw = go('plain'); type_in(pw, u='alice', p='wrong'); press(pw)
    check('a wrong password is not offered for saving', offered(4) is None, prompt('save-login'))
    pw = page_ws('/in'); type_in(pw, u='alice', p='right-1'); press(pw)
    o = offered(); check('... the right one after it is', o and o['username'] == 'alice', o)
    answer('Save'); check('... and saved', [e['username'] for e in vault()] == ['alice'], vault())

    pw = go('plain'); a = asked()
    check('a page with a form offers the saved login by itself', a and [l['username'] for l in a['logins']] == ['alice'], a)
    check('... fills nothing before the answer', value(pw, 'u') == '' and value(pw, 'p') == '')
    check('... shows no password to our interface', 'right-1' not in ui('JSON.stringify(window.__uiState)'))
    answer('Fill it in'); check('... and then both fields', (value(pw, 'u'), value(pw, 'p')) == ('alice', 'right-1'), (value(pw, 'u'), value(pw, 'p')))
    pw = go('plain'); asked(); go('start'); time.sleep(.5)
    check('the question goes when you leave the page', prompt('fill-choice') is None)
    pw = go('plain'); asked(); answer('Not now'); pw = go('plain')
    check('after "Not now" it does not come back by itself', asked(2.5) is None)
    type_in(pw, u='somebody'); click_on(pw, 'p'); time.sleep(1)
    check('a name you typed yourself is left alone', (value(pw, 'u'), value(pw, 'p')) == ('somebody', ''))
    type_in(pw, u=''); click_on(pw, 'p'); time.sleep(1)
    check('a click into the empty form still fills it', value(pw, 'p') == 'right-1')

    pw = go('app', 'localhost'); type_in(pw, u='bob', p='wrong'); press(pw)
    check('a form without a submit: a wrong password is not offered', offered(4) is None)
    type_in(pw, p='right-2'); press(pw, 'eye'); press(pw)
    o = offered(); check('... the right one is, also when it was shown', o and o['username'] == 'bob' and o['host'].startswith('localhost'), o)
    answer('Save')

    pw = go('framed'); time.sleep(1)
    check('a frame of another site is not offered anything by itself', asked(2) is None)
    r = json.loads(ev(pw, "(()=>{const r=document.getElementById('f').getBoundingClientRect();return JSON.stringify([r.left,r.top])})()"))
    click(pw, r[0] + 60, r[1] + 20); a = asked()
    check('... a click in it asks, with the site of the frame', a and a['host'].startswith('localhost') and [l['username'] for l in a['logins']] == ['bob'], a)
    answer('Fill it in')
    f = next(t['webSocketDebuggerUrl'] for t in targets() if t.get('url', '').startswith('http://localhost') and t['type'] == 'iframe')
    check('... and fills the frame', (value(f, 'u'), value(f, 'p')) == ('bob', 'right-2'), value(f, 'u'))

    pw = go('change'); type_in(pw, o='right-1', n='right-3', c='right-3'); press(pw)
    o = offered(); check('a changed password: the new one is offered', o and o['update'] is True and o['username'] == 'alice', o)
    answer('Update'); pw = go('plain'); click_on(pw, 'u'); time.sleep(1)
    check('... and used from then on', value(pw, 'p') == 'right-3', value(pw, 'p'))

    pw = go('name'); click_on(pw, 'u'); time.sleep(1)
    check('name first: the name is filled in', value(pw, 'u') == 'alice', value(pw, 'u'))
    press(pw); time.sleep(2.5); pw = page_ws('/word')
    check('... and the password on the next page', value(pw, 'p') == 'right-3', value(pw, 'p'))
    pw = go('name'); type_in(pw, u='carol'); press(pw); time.sleep(1.5); pw = page_ws('/word')
    check('another name typed first: the password page offers nobody else', asked(1) is None)
    type_in(pw, p='right-4'); press(pw)
    o = offered(); check('a new login over two pages is offered with its name', o and o['username'] == 'carol', o); answer('Not now')

    pw = go('news'); click_on(pw, 'u'); time.sleep(1.2)
    check('the e-mail field of a newsletter gets nothing', value(pw, 'u') == '' and prompt('fill-choice') is None)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
