"""Both OSes (N-08): a site on a danger list gets a warning instead of the page; "Go back" leaves,
"Continue anyway" loads it, no other page can use that link, and the setting turns warnings off.
The list is one written into the profile's cache before the start (fresh, so not fetched again)."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

open(os.path.join(site, 'evil.html'), 'w').write('<!doctype html><title>Really evil</title><p id=loaded>evil content</p>')
open(os.path.join(site, 'forge.html'), 'w').write('<!doctype html><title>Forge</title><a id=go href="https://proceed.constellations.invalid/0000000000000000">x</a>')

prof = tempfile.mkdtemp(prefix='cons-prof-')
lists = os.path.join(prof, 'Constellations' if WINDOWS else os.path.join('cache', 'Constellations'), 'shields')
os.makedirs(lists)
open(os.path.join(lists, 'urlhaus.txt'), 'w').write('||bad.test^\n')
open(os.path.join(lists, 'phishing.txt'), 'w').write('||phish.test^\n')
urls = os.path.join(prof, 'urls.txt')
open(urls, 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')


def tab():
    return json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))


def go(url):
    bridge({'type': 'navigate', 'view': tab(), 'url': url})
    time.sleep(2.5)


def page(sub):
    ws = page_ws(sub)
    return ev(ws, "({title: document.title, h1: (document.querySelector('h1')||{}).textContent||'', text: document.body.innerText, url: location.href})") if ws else None


p = launch(['--host-resolver-rules=MAP bad.test 127.0.0.1,MAP phish.test 127.0.0.1', '--urls-file=' + urls], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    go(f'http://bad.test:{SRV}/evil.html')
    got = page('evil.html')
    check('a listed site shows the warning instead of the page', got and 'danger list' in got['h1'] and 'evil content' not in got['text'], got)
    check('...saying what it was reported for, at the address asked for', got and 'harmful software' in got['text'] and 'bad.test' in got['url'], got)
    if not WINDOWS:
        os.makedirs(os.path.join(ROOT, 'out', 'live', 'danger'), exist_ok=True)
        host.capture(os.path.join(ROOT, 'out', 'live', 'danger', 'warning'), 1)

    ev(page_ws('evil.html'), "document.getElementById('back').click()", True)
    time.sleep(2)
    check('"Go back" returns to the page before', page('a.html') is not None and page('evil.html') is None)

    go(f'http://127.0.0.1:{SRV}/forge.html')
    ev(page_ws('forge.html'), "document.getElementById('go').click()", True)
    time.sleep(2)
    check('another page using the "continue" link goes nowhere', page('forge.html') is not None)
    go(f'http://bad.test:{SRV}/evil.html')
    check('...and the warning is still there afterwards', 'danger list' in (page('evil.html') or {}).get('h1', ''))

    ev(page_ws('evil.html'), "document.querySelector('a').click()", True)
    time.sleep(3)
    got = page('evil.html')
    check('"Continue anyway" loads the page', got and got['title'] == 'Really evil', got)

    go(f'http://phish.test:{SRV}/b.html')
    got = page('phish.test')
    check('a phishing site is warned about too', got and 'phishing' in got['text'], got)

    bridge({'type': 'open', 'url': 'constellations://settings'})
    time.sleep(1.0)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Shields')[0].click(); 1")
    time.sleep(0.6)
    ui("document.querySelector('.settings-content button[aria-label=\"Warn about dangerous sites\"]').click(); 1")
    time.sleep(1.0)
    bridge({'type': 'open', 'url': f'http://phish.test:{SRV}/c.html'})
    time.sleep(2.5)
    got = page('phish.test:%d/c.html' % SRV)
    check('with the setting off there is no warning', got and got['title'] == 'Page C', got)
finally:
    kill(p)

print(f'{sum(bool(ok) for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
