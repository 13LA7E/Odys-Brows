"""Extension side panels (N-12): the panel opens beside the page, the page makes room, "the current
tab" means the one on screen (also after switching), and closing gives the room back."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

ext = tempfile.mkdtemp(prefix='cons-ext-')
json.dump({'manifest_version': 3, 'name': 'Panel Test', 'version': '1.0', 'permissions': ['sidePanel', 'tabs', 'scripting'],
           'host_permissions': ['<all_urls>'], 'side_panel': {'default_path': 'panel.html'}, 'action': {}},
          open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'panel.html'), 'w').write('<!doctype html><meta charset=utf-8><title>Panel</title><body style="background:#234">panel<script src="panel.js"></script>')
# It asks at once, the way an extension does, before anything else could have told it.
open(os.path.join(ext, 'panel.js'), 'w').write('window.first = chrome.tabs.query({active: true, currentWindow: true}).then(t => t.map(x => x.url));')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)
CURRENT = "chrome.tabs.query({active: true, currentWindow: true}).then(t => t.map(x => x.url))"
TITLE = """(async () => { const [t] = await chrome.tabs.query({active: true, currentWindow: true});
  return (await chrome.scripting.executeScript({target: {tabId: t.id}, func: () => document.title}))[0].result; })()"""

p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(3)
    bridge({'type': 'get-extensions'}); time.sleep(0.8)
    info = V('window.__uiState.extensions[0]')
    check('the extension is known to have a side panel', info.get('side_panel') == 'panel.html', info)
    width = lambda: ev(page_ws('/a.html'), 'innerWidth')
    full = width()
    bridge({'type': 'side-panel', 'id': info['id']})
    pw = wait(lambda: page_ws('panel.html'), 15); time.sleep(2)
    check('the panel opens with its header', bool(pw) and ui("(document.querySelector('.side-head span')||{}).textContent") == 'Panel Test')
    check('the page makes room for it', full - width() == 380, (full, width()))
    check('it is not a tab, as in Chrome (Claude\'s panel refuses to run otherwise)', ev(pw, 'chrome.tabs.getCurrent()') is None or ev(pw, 'chrome.tabs.getCurrent().then(t => t === undefined)') is True, ev(pw, 'chrome.tabs.getCurrent().then(t => String(t && t.id))'))
    check('it is 380 wide', ev(pw, 'innerWidth') == 380, ev(pw, 'innerWidth'))
    check('its first question about the current tab names the page on screen', ev(pw, 'window.first') == ['http://127.0.0.1:%d/a.html' % SRV], ev(pw, 'window.first'))
    check('...and it can work on that page', ev(pw, TITLE) == 'Page A', ev(pw, TITLE))
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'], 1)
    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/b.html' % SRV}); time.sleep(3)
    check('after switching tabs it means the new one', ev(pw, CURRENT) == ['http://127.0.0.1:%d/b.html' % SRV], ev(pw, CURRENT))
    check('the panel stays open, and the new page has room for it too', ev(page_ws('/b.html'), 'innerWidth') == full - 380, ev(page_ws('/b.html'), 'innerWidth'))
    tabs = V('window.__uiState.tabs.length')
    check('the panel is not a tab', tabs == 2, V('window.__uiState.tabs.map(t=>t.url)'))
    ui("document.querySelector('.side-close').click(); 1"); time.sleep(2)
    check('closing gives the room back', not page_ws('panel.html') and ev(page_ws('/b.html'), 'innerWidth') == full and ui("!document.querySelector('.side-head')") is True)
    bridge({'type': 'side-panel', 'id': info['id']}); wait(lambda: page_ws('panel.html'), 15); time.sleep(1.5)
    bridge({'type': 'toggle-extension', 'id': info['id'], 'enabled': False}); time.sleep(2)
    check('turning the extension off closes it', not page_ws('panel.html') and ui("!document.querySelector('.side-head')") is True)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
