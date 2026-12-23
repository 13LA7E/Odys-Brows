"""Settings > Privacy (Q-01): clean links, https only, third-party cookies, the local address in
calls and website look-ups. Each one is switched while the browser runs, and must still hold after
a restart. A private window follows the same choices."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

open(os.path.join(site, 'top.html'), 'w').write('<!doctype html><title>Top</title><iframe src="http://localhost:%d/in.html"></iframe>' % SRV)
open(os.path.join(site, 'in.html'), 'w').write('''<!doctype html><title>In</title><script>
document.cookie = 'third=1; SameSite=None; Secure';
parent.postMessage({ seen: document.cookie }, '*');</script>''')
open(os.path.join(site, 'top.html'), 'a').write('<script>addEventListener("message", (e) => { if (e.data && "seen" in e.data) window.seen = e.data.seen; });</script>')
open(os.path.join(site, 'link.html'), 'w').write('<!doctype html><title>Link</title><a id=own href="/b.html?utm_source=x&k=1">own</a>')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)
ARGS = ['--urls-file=' + os.path.join(prof, 'urls.txt'),
        '--host-resolver-rules=MAP plain.test:80 127.0.0.1:%d, MAP plain.test:443 127.0.0.1:1' % SRV]
BASE = 'http://127.0.0.1:%d' % SRV


def save(**changes):
    settings = json.loads(ui('JSON.stringify(window.__uiState.settings)'))
    settings.update(changes)
    ui('Object.assign(window.__uiState.settings, %s); 1' % json.dumps(changes))
    bridge({'type': 'save-settings', 'settings': settings}); time.sleep(0.8)


def go(url, sub, t=10):
    bridge({'type': 'navigate', 'url': url})
    return wait(lambda: page_ws(sub), t)


def cookie_in_frame():
    w = go(BASE + '/top.html?' + str(time.time()), '/top.html')
    time.sleep(1.5)
    return ev(page_ws('/top.html'), 'window.seen === undefined ? "no answer" : window.seen')


def plain_site():
    go('http://plain.test/a.html?' + str(time.time()), 'plain.test'); time.sleep(2.5)
    w = page_ws('plain.test')
    return ev(w, 'document.title') if w else 'no page'


def start(extra=()):
    p = launch(ARGS + list(extra), prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object' and ui('!!window.__uiState.settings'), 30); time.sleep(3)
    return p


p = start()
try:
    # As installed
    # (Addresses of this computer itself are left as they are, so another name for it.)
    go('http://plain.test/b.html?id=7&utm_source=x&fbclid=abc#part', '/b.html'); time.sleep(1)
    check('a link loses its tracking parts and nothing else', ev(page_ws('/b.html'), 'location.href') == 'http://plain.test/b.html?id=7#part', ev(page_ws('/b.html'), 'location.href'))
    go('http://plain.test/link.html', '/link.html'); time.sleep(0.8)
    ev(page_ws('/link.html'), 'document.getElementById("own").click()', True); time.sleep(1.5)
    check("a site's own link is left alone", ev(page_ws('/b.html'), 'location.search') == '?utm_source=x&k=1', ev(page_ws('/b.html'), 'location.href'))
    check('other websites in a page may keep cookies', cookie_in_frame() == 'third=1', cookie_in_frame())
    check('a page without https opens', plain_site() == 'Page A', plain_site())
    # Switched on while it runs
    save(cleanLinks=False)
    go('http://plain.test/c.html?utm_source=x', '/c.html'); time.sleep(1)
    check('switched off, a link stays as it was', ev(page_ws('/c.html'), 'location.search') == '?utm_source=x', ev(page_ws('/c.html'), 'location.href'))
    save(blockThirdPartyCookies=True)
    ev(page_ws('/c.html'), '1')
    check('blocked: a website in another gets no cookie', cookie_in_frame() == '', cookie_in_frame())
    save(httpsOnly=True)
    check('https only: a page without it is not opened without asking', plain_site() != 'Page A', plain_site())
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'], 1)
    check('...this computer itself is no exception to complain about', bool(go(BASE + '/a.html', BASE + '/a.html')) and bool(wait(lambda: page_ws(BASE + '/a.html') and ev(page_ws(BASE + '/a.html'), 'document.title') == 'Page A', 8)), [t.get('url') for t in targets()])
    save(hideLocalAddress=True, secureDns='Quad9')
finally:
    kill(p)
log = open(os.path.join(prof, 'stderr.txt'), errors='replace').read()
check('Chromium accepted every option', 'Privacy option refused' not in log, [l for l in log.splitlines() if 'refused' in l][:5])

p = start()
try:
    check('after a restart: still no cookie', cookie_in_frame() == '', cookie_in_frame())
    check('after a restart: still https only', plain_site() != 'Page A', plain_site())
    ui('document.title')
    time.sleep(8)   # Chromium writes its own settings a little later
    found = {}
    for dp, _d, fn in os.walk(prof):
        for f in fn:
            if f in ('Local State', 'Preferences'):
                try: found[f] = json.load(open(os.path.join(dp, f)))
                except Exception: pass
    dns = found.get('Local State', {}).get('dns_over_https', {})
    check('look-ups go only through the chosen service', dns.get('mode') == 'secure' and 'dns.quad9.net' in dns.get('templates', ''), dns)
    rtc = found.get('Preferences', {}).get('webrtc', {})
    check('calls only use the public address', rtc.get('ip_handling_policy') == 'default_public_interface_only', rtc)
finally:
    kill(p)

p = start(['--private'])
try:
    check('a private window blocks them too', cookie_in_frame() == '', cookie_in_frame())
    check('...and is https only too', plain_site() != 'Page A', plain_site())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
