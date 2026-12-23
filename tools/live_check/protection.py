"""Both OSes (Q-15): trackers in disguise, links through a tracker, the parts of a link that follow
you, cookie notices, and downloads: from a dangerous address, and scanned. The lists are small ones
of our own, written fresh into the profile's cache, so nothing depends on the internet. On Windows
the scanner is the real Microsoft Defender, given the EICAR test file (harmless; every scanner
knows it)."""
import http.server, os, sys, threading
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

prof = tempfile.mkdtemp(prefix='cons-prof-')
lists = os.path.join(prof, 'Constellations' if WINDOWS else os.path.join('cache', 'Constellations'), 'shields')
os.makedirs(lists)
own = {
    'disguised-trackers.txt': '! names\n||metrics.shop.test^\n',
    'detours.json': json.dumps([{'include': ['*://*.track.test/r?*'], 'exclude': [], 'action': 'redirect', 'param': 'url'}]),
    'clean-urls.json': json.dumps([{'include': ['*://*/*'], 'exclude': [], 'params': ['zz_follow']}]),
    'cookie-notices.txt': '##.zz-cookie-box\n',
    'urlhaus.txt': '||files.test^\n',
}
for name, text in own.items(): open(os.path.join(lists, name), 'w').write(text)

at = lambda host, path: 'http://%s:%d/%s' % (host, SRV, path)
asked = []


class Site(http.server.BaseHTTPRequestHandler):
    """The tracker, and a page that sends a download on to another address."""
    def do_GET(self):
        asked.append((self.headers.get('Host', '').split(':')[0], self.path))
        self.send_response(302 if self.path.startswith('/get') else 200)
        if self.path.startswith('/get'): self.send_header('Location', at('files.test', 'tool.bin'))
        self.send_header('Content-Type', 'text/javascript' if self.path.endswith('.js') else 'text/html')
        self.end_headers()
        if not self.path.startswith('/get'): self.wfile.write(b'window.followed = 1' if self.path.endswith('.js') else b'<title>Tracker</title>')
    def log_message(self, *a): pass


other = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
threading.Thread(target=other.serve_forever, daemon=True).start()
OTHER = other.server_address[1]
from urllib.parse import quote
open(os.path.join(site, 'shop.html'), 'w').write('<!doctype html><title>Shop</title><div class="zz-cookie-box">Cookies?</div><p>goods</p>'
    '<script src="http://metrics.shop.test:%d/m.js"></script><script src="http://static.shop.test:%d/s.js"></script>'
    '<a id=go href="http://go.track.test:%d/r?url=%s">deal</a><a id=out href="%s">out</a><a id=get href="http://ok.test:%d/get">get</a>'
    % (OTHER, OTHER, OTHER, quote(at('deal.test', 'b.html?id=5'), safe=''), at('deal.test', 'c.html?id=7&zz_follow=9'), OTHER))
open(os.path.join(site, 'tool.bin'), 'wb').write(b'plain bytes')
open(os.path.join(site, 'fine.bin'), 'wb').write(b'nothing to see')
# In two halves, so that this script is not itself taken for the test file.
open(os.path.join(site, 'test.bin'), 'w').write('X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR' + '-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)
tab = lambda: V('window.__uiState.activeTab')
rows = lambda: V('(window.__uiState.downloads||[]).map(d=>[d.name,d.detail])')


def go(url, wait_for):
    bridge({'type': 'navigate', 'view': tab(), 'url': url})
    w = wait(lambda: page_ws(wait_for), 15); time.sleep(2)
    return page_ws(wait_for) or w


def note(name, words, seconds):
    """The line on the download's row, once it says one of `words`."""
    wait(lambda: any(n.startswith(name) and any(x in d for x in words) for n, d in rows()), seconds, 1)
    return next((d for n, d in rows() if n.startswith(name)), None)


p = launch(['--host-resolver-rules=MAP *.test 127.0.0.1', '--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('a.html'), 15)
    time.sleep(6)   # the lists are read on their own thread; a debug build needs a moment
    shop = at('shop.test', 'shop.html')
    w = go(shop, 'shop.html')
    hosts = [h for h, _ in asked]
    check('a tracker under a name of the site itself is stopped', 'metrics.shop.test' not in hosts, asked)
    check('...and another server of that site is not', 'static.shop.test' in hosts and ev(w, 'window.followed') == 1, asked)
    box = "getComputedStyle(document.querySelector('.zz-cookie-box')).display"
    check('the cookie notice is hidden', ev(w, box) == 'none', ev(w, box))
    ev(w, "document.getElementById('go').click(); 1", gesture=True); time.sleep(2.5)
    landed = V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url')
    check('a link through a tracker goes straight to where it leads', landed == at('deal.test', 'b.html?id=5') and 'go.track.test' not in [h for h, _ in asked], [landed, asked])
    w = go(shop, 'shop.html')
    ev(w, "document.getElementById('out').click(); 1", gesture=True); time.sleep(2.5)
    landed = V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url')
    check('the part that only follows you is gone, the rest stays', landed == at('deal.test', 'c.html?id=7'), landed)

    s = V('window.__uiState.settings'); s['hideCookieNotices'] = False
    bridge({'type': 'save-settings', 'settings': s}); time.sleep(6)
    w = go(at('shop.test', 'a.html'), 'a.html'); w = go(shop, 'shop.html')
    check('with the setting off the notice is there', ev(w, box) == 'block', ev(w, box))

    ev(w, "document.getElementById('get').click(); 1", gesture=True); time.sleep(4)
    warned = page_ws('tool.bin') is not None and 'danger list' in str(ev(page_ws('tool.bin'), "(document.querySelector('h1')||{}).textContent"))
    line = next((d for n, d in rows() if n.startswith('tool')), None)
    check('a file from a dangerous address, reached over a harmless one, does not come through unmarked', warned or (line and 'harmful software' in line), [warned, line])

    names = V('window.__uiState.scanners')
    check('the settings can say what scans downloads', isinstance(names, list), names)
    print('scanners:', names)
    if WINDOWS and names and 'Microsoft Defender' in names:
        w = go(at('shop.test', 'b.html'), 'b.html')
        ev(w, "location.href=%s" % json.dumps(at('shop.test', 'fine.bin')), gesture=True)
        line = note('fine', ['found nothing', 'could not', 'found '], 120)
        check('Microsoft Defender looks at a download', line and 'Microsoft Defender found nothing harmful' in line, line)
        w = go(at('shop.test', 'c.html'), 'c.html')
        ev(w, "location.href=%s" % json.dumps(at('shop.test', 'test.bin')), gesture=True)
        line = note('test', ["Don't open", 'could not', 'nothing'], 120)
        check('...and names what it finds', line and 'EICAR' in line and "Don't open" in line, [line, rows()])
finally:
    kill(p)
    for f in ('tool.bin', 'fine.bin', 'test.bin'):
        try: os.remove(os.path.join(downloads_dir(prof), f))
        except OSError: pass
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
