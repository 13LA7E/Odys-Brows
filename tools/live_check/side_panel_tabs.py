"""A side panel that belongs to one tab, as Claude's does (it names its tab in `?tabId=` and its worker
refuses a panel without the right one: "panelTabId does not match the sending document"): it finds
the tab on screen, also an empty one among several, stays with it, comes along to the tabs the
extension opens, and goes with its tab."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

ext = tempfile.mkdtemp(prefix='cons-ext-')
# No "side_panel" in the manifest: the panel is only ever opened for a tab.
json.dump({'manifest_version': 3, 'name': 'Tab Panel', 'version': '1.0', 'permissions': ['sidePanel', 'tabs', 'tabGroups', 'debugger'],
           'host_permissions': ['<all_urls>'], 'background': {'service_worker': 'bg.js'}, 'action': {}},
          open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'sidepanel.html'), 'w').write('<!doctype html><meta charset=utf-8><title>Tab Panel</title><body style="background:#345">panel')
open(os.path.join(ext, 'bg.js'), 'w').write("""
const tabOf = (address) => { const n = new URL(address).searchParams.get('tabId'); return n === null ? undefined : Number(n); };
chrome.runtime.onMessage.addListener((m, sender, respond) => {
  const n = tabOf(sender.url);
  if (sender.tab || n === undefined || n !== m.panelTabId) { respond('refused'); return; }
  chrome.tabs.get(n).then((t) => respond(t.url), (e) => respond(String(e)));
  return true;
});""")
page = lambda n: f'http://127.0.0.1:{SRV}/{n}.html'
panels = lambda: [t for t in targets() if 'sidepanel.html' in t.get('url', '')]
number = lambda t: int(t['url'].split('tabId=')[1]) if 'tabId=' in t['url'] else None
worker = lambda: next(t for t in targets() if 'service_worker' in t.get('type', '') and t['url'].endswith('/bg.js'))['webSocketDebuggerUrl']
ask = lambda t: ev(t['webSocketDebuggerUrl'], 'chrome.runtime.sendMessage({panelTabId: %s})' % number(t))
head = lambda: ui("(document.querySelector('.side-head span')||{}).textContent || ''")
active = lambda: V('window.__uiState.activeTab')
address = lambda view: V('(window.__uiState.tabs.find(t => t.id === %d) || {}).url || ""' % view)
def shows(name): return wait(lambda: address(active()) == page(name), 8)
def show(view): bridge({'type': 'show', 'view': view}); time.sleep(1.2)
def panel_count(n): return wait(lambda: len(panels()) == n and all(number(t) for t in panels()), 10)

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(3)
    bridge({'type': 'get-extensions'}); time.sleep(0.8)
    key = V('window.__uiState.extensions[0].id')
    toggle = lambda: bridge({'type': 'side-panel', 'id': key})

    first = active()
    bridge({'type': 'open', 'url': ''}); time.sleep(1); bridge({'type': 'open', 'url': ''}); time.sleep(1)
    show(first)   # three empty tabs, the oldest on screen: nothing but the engine can tell them apart
    toggle()
    check('on a new tab the panel is given a tab', panel_count(1), [t['url'] for t in panels()])
    one = panels()[0]
    check('...and its worker accepts it', ask(one) == 'chrome://newtab/', ask(one))
    ev(worker(), "chrome.tabs.update(%d, {url: '%s'}).then(() => 1)" % (number(one), page('a')))
    check('it is the tab on screen, not another empty one', shows('a') and active() == first, (active(), first, V('window.__uiState.tabs.map(t => [t.id, t.url])')))
    check('...and still is, on the new page', ask(one) == page('a'), ask(one))
    full = 380 + ev(page_ws('/a.html'), 'innerWidth')
    ev(one['webSocketDebuggerUrl'], 'window.kept = 1')

    bridge({'type': 'open', 'url': page('b')}); shows('b'); time.sleep(1); second = active()
    check('on another tab it is not there, and the page has the whole width', head() == '' and ev(page_ws('/b.html'), 'innerWidth') == full, (head(), ev(page_ws('/b.html'), 'innerWidth'), full))
    toggle()
    check('that tab gets a panel of its own', panel_count(2), [t['url'] for t in panels()])
    two = next(t for t in panels() if t['id'] != one['id'])
    check('...for that tab', ask(two) == page('b') and head() == 'Tab Panel', ask(two))
    show(first)
    check('back on the first tab its own panel is there, as it was left', head() == 'Tab Panel' and ev(one['webSocketDebuggerUrl'], 'window.kept') == 1 and ev(one['webSocketDebuggerUrl'], 'document.visibilityState') == 'visible' and ev(two['webSocketDebuggerUrl'], 'document.visibilityState') == 'hidden')

    ev(worker(), "chrome.tabs.create({url: '%s', active: false}).then(() => 1)" % page('c')); shows('c'); time.sleep(1); third = active()
    check('it comes along to a tab the extension opens', head() == 'Tab Panel' and len(panels()) == 2 and ev(one['webSocketDebuggerUrl'], 'document.visibilityState') == 'visible', (head(), len(panels())))
    check('...which is a branch of the tab it worked in', V('(window.__uiState.tabs.find(t => t.id === %d) || {}).parent || null' % third) == first)
    made = ev(worker(), "chrome.tabs.create({active: false}).then((t) => [t.id, t.url])"); time.sleep(1.5); empty = active()
    check('an empty tab it opens is our new tab, not Chromium\'s', empty != third and address(empty) == '' and not any('new-tab-page' in t.get('url', '') for t in targets()) and made[1] == 'chrome://newtab/', (made, address(empty)))
    ev(worker(), "chrome.tabs.update(%d, {url: '%s'}).then(() => 1)" % (made[0], page('spam')))
    check('...and the one it is told about', shows('spam') and active() == empty, address(active()))
    check('the panel is still there', head() == 'Tab Panel' and ask(one) == page('a'), (head(), ask(one)))

    bridge({'type': 'close', 'view': first}); time.sleep(1.5)
    check('its first tab closed: it stays with the tabs that share it', len(panels()) == 2, len(panels()))
    bridge({'type': 'close', 'view': third}); bridge({'type': 'close', 'view': empty}); time.sleep(2)
    left = panels()
    check('with the last of them it goes', len(left) == 1 and left[0]['id'] == two['id'], [t['url'] for t in left])
    show(second)
    check('the other tab still has its own', head() == 'Tab Panel')
    toggle(); time.sleep(1.5)
    check('the button closes it', head() == '' and not panels() and ev(page_ws('/b.html'), 'innerWidth') == full)
    toggle(); panel_count(1)
    bridge({'type': 'open', 'url': page('c')}); shows('c'); toggle(); panel_count(2)
    bridge({'type': 'toggle-extension', 'id': key, 'enabled': False}); time.sleep(2)
    check('turning the extension off closes every one of them', not panels() and head() == '', [t['url'] for t in panels()])
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
