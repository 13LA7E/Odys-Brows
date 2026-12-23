"""Q-20: extensions that send the browser through another server (VPN and proxy extensions), the way
the real ones do it: chrome.proxy with fixed servers and with a script, a user name and password
answered by the extension, chrome.privacy for calls. Pages, and big downloads (which our own
downloader fetches), must go through it and nothing may go around it."""
import base64, os, re, socket, sys, threading
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

PROXY = 8775
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
direct, through, refused = [], [], []   # what the website saw without the proxy; what the proxy passed on
work = tempfile.mkdtemp(prefix='cons-vpn-')
with open(os.path.join(site, 'file.bin'), 'wb') as f:
    f.write(os.urandom(1 << 20) * 24)

plain_get, plain_head = H.do_GET, H.do_HEAD
def note(self):
    if self.headers.get('X-Through') != 'proxy':
        direct.append(self.path)
def do_GET(self):
    note(self)
    m = re.match(r'bytes=(\d+)-(\d*)', self.headers.get('Range') or '')
    if not self.path.startswith('/file.bin'):
        try: return plain_get(self)
        except OSError: return
    # Ranges, so that our downloader takes the file over.
    data = open(os.path.join(site, 'file.bin'), 'rb').read()
    a, b = (int(m[1]), int(m[2] or len(data) - 1)) if m else (0, len(data) - 1)
    b = min(b, len(data) - 1)
    self.send_response(206 if m else 200)
    for k, v in (('Content-Type', 'application/octet-stream'), ('Accept-Ranges', 'bytes'), ('ETag', '"one"'), ('Content-Length', str(b - a + 1))): self.send_header(k, v)
    if m: self.send_header('Content-Range', f'bytes {a}-{b}/{len(data)}')
    self.end_headers()
    try: self.wfile.write(data[a:b + 1])
    except OSError: pass
H.do_GET = do_GET
H.do_HEAD = lambda self: (note(self), plain_head(self))


def serve(c):
    """One request to the proxy: every host is our website. Wants the password "pass"."""
    try:
        with c:
            c.settimeout(20)
            head = b''
            while b'\r\n\r\n' not in head:
                part = c.recv(65536)
                if not part: return
                head += part
            first, _, rest = head.partition(b'\r\n')
            method, url, _ = first.decode().split(' ')
            if b'proxy-authorization: basic ' + base64.b64encode(b'user:pass').lower() not in head.lower():
                refused.append(url)
                c.sendall(b'HTTP/1.1 407 Who?\r\nProxy-Authenticate: Basic realm="vpn"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
                return
            through.append(url)
            if method == 'CONNECT':
                c.sendall(b'HTTP/1.1 502 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
                return
            path = '/' + url.split('/', 3)[3]
            rest = b'\r\n'.join(l for l in rest.split(b'\r\n') if not l.lower().startswith((b'proxy-', b'connection:')))
            with socket.create_connection(('127.0.0.1', SRV)) as s:
                s.sendall(f'{method} {path} HTTP/1.1\r\nX-Through: proxy\r\nConnection: close\r\n'.encode() + rest)
                while part := s.recv(65536):
                    c.sendall(part)
    except OSError:
        pass


def proxy():
    s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(('127.0.0.1', PROXY)); s.listen(64)
    while True:
        threading.Thread(target=serve, args=(s.accept()[0],), daemon=True).start()
threading.Thread(target=proxy, daemon=True).start()

ext = os.path.join(work, 'vpn'); os.makedirs(ext)
json.dump({'manifest_version': 3, 'name': 'Test VPN', 'version': '1.0',
           'permissions': ['proxy', 'storage', 'privacy', 'webRequest', 'webRequestAuthProvider'],
           'host_permissions': ['<all_urls>'], 'background': {'service_worker': 'w.js'},
           'options_page': 'o.html'}, open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'o.html'), 'w').write('<!doctype html><title>VPN options</title>')
open(os.path.join(ext, 'w.js'), 'w').write('''
chrome.webRequest.onAuthRequired.addListener((d, answer) => {
  answer(d.isProxy ? { authCredentials: { username: 'user', password: 'pass' } } : {});
}, { urls: ['<all_urls>'] }, ['asyncBlocking']);
chrome.proxy.onProxyError.addListener((e) => { self.lastError = e.error; });
''')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://localhost:{SRV}/a.html\n')
ARGS = ['--urls-file=' + os.path.join(prof, 'urls.txt')]
FIXED = {'mode': 'fixed_servers', 'rules': {'singleProxy': {'scheme': 'http', 'host': '127.0.0.1', 'port': PROXY}, 'bypassList': ['<-loopback>']}}
PAC = {'mode': 'pac_script', 'pacScript': {'data': 'function FindProxyForURL(u, h) { return h === "around.test" ? "DIRECT" : "PROXY 127.0.0.1:%d"; }' % PROXY, 'mandatory': True}}
eid = cid = None   # our number for it, Chromium's name for it


def start():
    p = launch(ARGS, prof)
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(2)
    return p


def restart():
    global p
    bridge({'type': 'close-window'})
    wait(lambda: p.poll() is not None, 15, 0.2); host.kill_all(); time.sleep(1)
    direct.clear(); through.clear()
    p = start()


def options():
    """The extension's own page, in a tab: scripts there may use its permissions."""
    if not page_ws('o.html'):
        bridge({'type': 'open', 'url': f'chrome-extension://{cid}/o.html'})
    return wait(lambda: ev(page_ws('o.html'), '!!(window.chrome && chrome.proxy)') is True and page_ws('o.html'), 10, 0.2)


def vpn(value):
    how = f'chrome.proxy.settings.set({{ value: {json.dumps(value)} }})' if value else 'chrome.proxy.settings.clear({})'
    ev(options(), how + '.then(() => 1)'); time.sleep(0.4)


def visit(url):
    bridge({'type': 'open', 'url': url}); time.sleep(0.5)
    w = wait(lambda: page_ws(url.split('//')[1].split('?')[0]), 8, 0.2)
    return wait(lambda: ev(w, 'document.title'), 5, 0.2) if w else None


def download(name, site_name=f'localhost:{SRV}'):
    folder = downloads_dir(prof)
    direct.clear(); through.clear()
    visit(f'http://{site_name}/b.html?{name}')
    ev(page_ws(f'b.html?{name}'), f"const a=document.createElement('a');a.href='/file.bin?{name}';a.download='{name}.bin';a.click();1", True)
    path = os.path.join(folder, name + '.bin')
    done = wait(lambda: os.path.exists(path) and os.path.getsize(path) == 24 << 20, 25, 0.3)
    time.sleep(1)
    if os.path.exists(path): os.remove(path)
    return bool(done), [x for x in direct if 'file.bin' in x], [x for x in through if 'file.bin' in x]


p = start()
try:
    bridge({'type': 'load-unpacked-extension', 'path': ext})
    eid = wait(lambda: V('(window.__uiState.extensions||[]).filter(e=>e.live).map(e=>e.id)'), 15)[0]
    cid = wait(lambda: next(t['url'].split('/')[2] for t in targets() if t['type'] == 'service_worker' and t['url'].endswith('/w.js')), 10, 0.2)
    ok, straight, _ = download('before')
    check('without it a big download is fetched in several parts', ok and len(straight) > 2, len(straight))

    vpn(FIXED)
    check('switched on: a website that only exists behind it opens', visit('http://far.test/c.html') == 'Page C', through[-3:])
    check('the extension answered for the password, nobody was asked', bool(refused) and not ui("!!document.querySelector('.permission-card')"), refused[:2])
    ok, straight, there = download('through')
    check('a big download goes through it as well, nothing around it', ok and there and not straight, (ok, 'around:', straight, 'through:', len(there)))
    check('our own pages work as before', ui('document.title') is not None and V('window.__uiState.tabs.length') > 1)
    calls = ev(options(), "chrome.privacy.network.webRTCIPHandlingPolicy.set({ value: 'disable_non_proxied_udp' }).then(() => chrome.privacy.network.webRTCIPHandlingPolicy.get({})).then((r) => r.value + ' ' + r.levelOfControl)")
    check('it can keep calls from going around it', calls == 'disable_non_proxied_udp controlled_by_this_extension', calls)

    vpn(PAC)
    check('with a script instead of a server', visit('http://script.test/c.html') == 'Page C')
    ok, straight, there = download('script', 'files.test')
    check('a big download too', ok and there and not straight, (ok, straight, len(there)))

    vpn(FIXED); restart()
    check('after a restart it is on from the first page', wait(lambda: [x for x in through if 'a.html' in x], 5, 0.2) and not direct, (direct, through[:3]))
    check('and stays on', visit('http://later.test/c.html') == 'Page C', through[-2:])

    vpn({**FIXED, 'rules': {**FIXED['rules'], 'singleProxy': {'scheme': 'http', 'host': '127.0.0.1', 'port': 9}}})
    direct.clear()
    visit(f'http://localhost:{SRV}/c.html?dead')
    check('its server is gone: nothing goes around it', not direct, direct)

    vpn(None)
    direct.clear(); through.clear()
    check('switched off: straight again', visit(f'http://localhost:{SRV}/c.html?off') == 'Page C' and direct and not through, (direct, through))
    vpn(FIXED)
    bridge({'type': 'remove-extension', 'id': eid}); time.sleep(2)
    direct.clear(); through.clear()
    bridge({'type': 'open', 'url': f'http://localhost:{SRV}/c.html?gone'})
    check('removed while it was on: straight again', wait(lambda: direct, 8, 0.2) and not through, (direct, through))
    restart()
    check('and still gone after a restart', direct and not through and not V('(window.__uiState.extensions||[]).length'), (direct, through))
finally:
    kill(p)
    for d in (prof, work): shutil.rmtree(d, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
