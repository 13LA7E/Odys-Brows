"""S-03, S-04: other programs ask the browser through its socket. Everything is off as installed, real
switches turn it on, private windows are never in it, and pages and extensions do not get there."""
import os, sys, stat
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
import signal, socket, sqlite3
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
OURS = 'io.github.13LA7E.Firmament.Browser1'
run = tempfile.mkdtemp(prefix='run-'); os.environ['XDG_RUNTIME_DIR'] = run   # mkdtemp makes it for us alone
SOCKET = os.path.join(run, OURS)
base = 'http://127.0.0.1:%d/' % SRV
open(os.path.join(site, 'small.pdf'), 'w').write('x' * 1234)
open(os.path.join(site, 'long.html'), 'w').write('<!doctype html><p>no title</p>')


class Caller:
    def __init__(self): self.s = socket.socket(socket.AF_UNIX); self.s.settimeout(8); self.s.connect(SOCKET)
    def __call__(self, method, **parameters):
        time.sleep(0.11)
        name = method if '.' in method else OURS + '.' + method
        self.s.sendall(json.dumps({'method': name, 'parameters': parameters}).encode() + b'\0')
        got = b''
        while not got.endswith(b'\0'):
            more = self.s.recv(65536)
            if not more: return 'closed'
            got += more
        got = json.loads(got[:-1])
        return got['error'].split('.')[-1] if 'error' in got else got['parameters']


def can_call():
    try: return Caller()('GetInfo')
    except OSError: return None


def ready():
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1.5)
tabs = lambda: V('window.__uiState.tabs.map(t => t.url || "")')
active = lambda: V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url || ""')
SWITCH = "[...document.querySelectorAll('[role=switch]')].find(s => s.getAttribute('aria-label') === %s)"
def switch(label):
    ui("(%s).click(); 1" % (SWITCH % json.dumps(label))); time.sleep(0.6)

prof = tempfile.mkdtemp(prefix='cons-prof-')
# As after an update: settings from before this version.
os.makedirs(os.path.join(prof, 'Constellations')); json.dump({'accent': 'Rose'}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
p = launch([], prof)
try:
    ready(); wait(lambda: os.path.exists(SOCKET), 5)
    check('the socket is there, for this user only', stat.S_IMODE(os.stat(SOCKET).st_mode) == 0o600 and stat.S_ISSOCK(os.stat(SOCKET).st_mode))
    call = Caller(); info = call('GetInfo')
    check('all three are off, also after an update', info and [info[k] for k in ('searchTabs', 'searchHistory', 'listDownloads')] == [False] * 3 and info['version'][0].isdigit(), info)
    r = subprocess.run(['varlinkctl', 'call', SOCKET, OURS + '.GetInfo', '{}'], capture_output=True, text=True)
    check("systemd's own tool can ask", r.returncode == 0 and 'searchTabs' in r.stdout, r.stdout[:80] + r.stderr[:200])

    got = call('OpenUrl', url=base + 'long.html?token=hidden'); wait(lambda: page_ws('/long.html'), 10); time.sleep(1.5)
    check('OpenUrl opens a tab', got == {} and active() == base + 'long.html?token=hidden', [got, tabs()])
    before = tabs()
    bad = {u: call('OpenUrl', url=u) for u in ('file:///etc/passwd', 'constellations://settings', 'javascript:1', 'chrome://version', 'http://a:b@127.0.0.1/', '--private')}
    time.sleep(1); check('nothing else opens', set(bad.values()) == {'InvalidParameter'} and tabs() == before, [bad, tabs()])
    bridge({'type': 'minimize-window'}); time.sleep(1.5); hidden = host.windows()
    call('OpenUrl', url=base + 'b.html'); shown = wait(lambda: host.windows(), 8); time.sleep(1)
    check('a minimised window comes back', hidden == [] and bool(shown) and active() == base + 'b.html', [hidden, shown])

    off = [call('SearchTabs', text='page'), call('SearchHistory', text='nothing at all'), call('ListDownloads')]
    check('off: the same answer, whatever there is', off == ['SwitchedOff'] * 3, off)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5)
    ui("[...document.querySelectorAll('button, [role=tab], a')].find(b => b.textContent.trim() === 'Privacy').click(); 1"); time.sleep(1)
    ui("document.querySelector('.other-programs').scrollIntoView({block: 'start'}); 1"); time.sleep(0.8)
    words = ui("document.querySelector('.other-programs').nextSibling.textContent")
    check('Settings says who can ask and what it does not protect from', 'Any program you run' in words and 'harmful programs' in words and 'Private windows' in words, words)
    host.capture(os.path.join(ROOT, 'out', 'live', 'programs'), 1)
    switch('Search open tabs'); info = call('GetInfo')
    check('a switch works at once, and only its own', [info[k] for k in ('searchTabs', 'searchHistory', 'listDownloads')] == [True, False, False] and call('SearchHistory', text='page') == 'SwitchedOff', info)

    found = call('SearchTabs', text='LONG')['tabs']
    check('a tab without a title: its address stays shortened everywhere', len(found) == 1 and found[0]['address'] == base + 'long.html' and found[0]['shortened'] and 'hidden' not in json.dumps(found), found)
    check('what was left out can not be searched for', call('SearchTabs', text='hidden') == {'tabs': []} and call('SearchTabs', text='settings') == {'tabs': []})
    got = call('Show', id=found[0]['id']); time.sleep(1.2)
    check('Show goes to that tab', got == {} and active() == base + 'long.html?token=hidden', [got, active()])
    view = V("window.__uiState.tabs.find(t => t.url.includes('long.html')).id"); bridge({'type': 'close', 'view': view}); time.sleep(1.5)
    check('a closed tab is not there any more', call('Show', id=found[0]['id']) == 'NotThere' and not any('long' in t for t in tabs()), tabs())

    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5)
    switch('Search browsing history'); switch('List downloads')
    visits = call('SearchHistory', text='long')['visits']
    check('history: shortened, with a sensible time', len(visits) == 1 and visits[0]['page']['address'] == base + 'long.html' and abs(visits[0]['visited'] / 1e6 - time.time()) < 120, visits)
    call('Show', id=visits[0]['page']['id']); time.sleep(1.5)
    check('Show opens it with its whole address', active() == base + 'long.html?token=hidden', active())
    ev(page_ws('/long.html'), "(() => { const a = document.createElement('a'); a.href = '/small.pdf?key=hidden'; a.download = 'small.pdf'; document.body.append(a); a.click(); return 1 })()", gesture=True)
    done = wait(lambda: [d for d in call('ListDownloads')['downloads'] if d['state'] == 'done'], 15)
    check('downloads: name, path, site, state', bool(done) and done[0]['name'] == 'small.pdf' and os.path.isfile(done[0]['path']) and done[0]['site'] == '127.0.0.1' and done[0]['size'] == 1234 and 'hidden' not in json.dumps(done), done)

    # Pages and extensions.
    tries = "(async () => { const out = []; for (const u of ['file://%s', 'http://localhost%s', 'unix:%s', 'http://unix:%s:/']) { try { out.push('read ' + (await (await fetch(u)).text()).length); } catch (e) { out.push('no'); } } try { new WebSocket('ws+unix:%s'); out.push('open'); } catch (e) { out.push('no'); } return out.join() })()" % ((SOCKET,) * 5)
    page = ev(page_ws('/long.html'), tries)
    ext = os.path.join(run, 'ext'); os.makedirs(ext)
    json.dump({'manifest_version': 3, 'name': 'Curious', 'version': '1', 'background': {'service_worker': 'bg.js'}, 'permissions': ['tabs', 'nativeMessaging'], 'host_permissions': ['<all_urls>', 'file:///*']}, open(os.path.join(ext, 'manifest.json'), 'w'))
    open(os.path.join(ext, 'bg.js'), 'w').write("%s.then((r) => fetch('%sext?' + r));" % (tries, base))
    said = []; get = H.do_GET
    def do_GET(self):
        if self.path.startswith('/ext?'): said.append(self.path[5:])
        get(self)
    H.do_GET = do_GET
    bridge({'type': 'load-unpacked-extension', 'path': ext}); wait(lambda: said, 12)
    check('a page and an extension do not get to it', page == 'no,no,no,no,no' and bool(said) and said[0] == 'no,no,no,no,no', [page, said])

    # A second start, a private window beside this one.
    second = host.launch([base + 'c.html'], prof); second.wait(timeout=20); time.sleep(2)
    check('a second start leaves the socket to the first', call('GetInfo') != 'closed' and base + 'c.html' in tabs() and can_call() is not None, tabs())
    os.environ['CONSTELLATIONS_TEST'] = '1'; private = tempfile.mkdtemp(prefix='cons-priv-')
    q = host.launch(['--private', base + 'spam.html'], private); time.sleep(6)
    told = json.dumps([call('SearchTabs', text='spam'), call('SearchHistory', text='spam'), call('GetInfo'), call('SearchTabs', text='private')])
    check('a private window beside it is in nothing', q.poll() is None and 'spam' not in told.replace('"spam"', '') and told.count('[]') == 3, told)
    q.kill(); time.sleep(1)

    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5); switch('Search open tabs')
    check('switched off again: at the next call of the same connection', call('SearchTabs', text='page') == 'SwitchedOff')

    # A crash, and an ordinary end.
    kill(p); check('after a crash the socket is left behind, and nobody answers', os.path.exists(SOCKET) and can_call() is None)
    p = launch([], prof); ready()
    info = wait(can_call, 8); check('the next start replaces it, and the switches are kept', bool(info) and [info[k] for k in ('searchTabs', 'searchHistory', 'listDownloads')] == [False, True, True], info)
    bridge({'type': 'close-window'}); wait(lambda: p.poll() is not None, 20)
    check('an ordinary end takes it away', p.poll() is not None and not os.path.exists(SOCKET), [p.poll(), os.listdir(run)])
finally:
    kill(p)
p = launch(['--private'], tempfile.mkdtemp(prefix='cons-priv-'))
try:
    ready(); time.sleep(2)
    check('with only a private window there is no socket', not os.path.exists(SOCKET), os.listdir(run))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
