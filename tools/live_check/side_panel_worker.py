"""Side panels and the extension's background worker (the Claude panel's needs): the worker is
helped as it starts, so (1) it sees the panel as it would in Chrome, not as a tab, (2) tab groups
work for it, and (3) an extension with no side panel is left alone. Also after a restart."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

BG = """
chrome.runtime.onMessage.addListener((m, sender, respond) => {
  if (m.type === 'who') respond({ tab: !!sender.tab, page: (sender.url || '').split('/').pop().split('?')[0] });
  if (m.type === 'group') {
    chrome.tabs.group({ tabIds: [m.tab] }).then(async (id) => {
      const inGroup = await chrome.tabs.query({ groupId: id });
      const info = await chrome.tabGroups.update(id, { title: 'T' });
      const tab = await chrome.tabs.get(m.tab);
      respond({ ok: true, members: inGroup.length, title: info.title, tabGroupId: tab.groupId === id });
    }, (e) => respond({ ok: false, error: String(e.message) }));
  }
  return true;
});
"""
def make(name, permissions, panel):
    d = tempfile.mkdtemp(prefix='cons-ext-')
    m = {'manifest_version': 3, 'name': name, 'version': '1.0', 'permissions': permissions}
    m['background'] = {'service_worker': 'bg.js'}
    if panel: m['side_panel'] = {'default_path': 'panel.html'}
    json.dump(m, open(os.path.join(d, 'manifest.json'), 'w'))
    open(os.path.join(d, 'bg.js'), 'w').write(BG)
    open(os.path.join(d, 'panel.html'), 'w').write('<!doctype html><meta charset=utf-8><title>Panel</title>panel')
    return d
panel_ext = make('Panel Worker', ['sidePanel', 'tabs', 'tabGroups'], True)
plain_ext = make('Plain Worker', ['tabs', 'tabGroups'], False)

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)


def worker(name):
    for t in targets():
        if 'service_worker' in t.get('type', '') and name in t.get('url', ''): return t['webSocketDebuggerUrl']


def exercise(label):
    info = V('window.__uiState.extensions.find(e => e.name === "Panel Worker")')
    print('extension:', {k: info.get(k) for k in ('name', 'enabled', 'live', 'side_panel', 'chrome_id')})
    bridge({'type': 'side-panel', 'id': info['id']})
    pw = wait(lambda: page_ws('panel.html'), 15); time.sleep(2)
    check(f'{label}: the panel opens', bool(pw))
    if not pw: return
    msg = lambda m: ev(pw, "chrome.runtime.sendMessage(%s).then(r => r, e => ({error: String(e)}))" % json.dumps(m))
    who = msg({'type': 'who'})
    check(f'{label}: the worker sees the panel as a page of the extension, not a tab (as in Chrome)', who == {'tab': False, 'page': 'panel.html'}, who)
    tabs = ev(worker(info['chrome_id']), "chrome.tabs.query({url: 'http://127.0.0.1/*'}).then(t => t.map(x => x.id))")
    g = msg({'type': 'group', 'tab': tabs[0]})
    check(f'{label}: tab groups work for the worker', g and g.get('ok') is True and g.get('members') == 1 and g.get('title') == 'T' and g.get('tabGroupId') is True, g)
    bridge({'type': 'side-panel', 'id': info['id']}); time.sleep(1)


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    bridge({'type': 'load-unpacked-extension', 'path': panel_ext}); time.sleep(3)
    bridge({'type': 'load-unpacked-extension', 'path': plain_ext}); time.sleep(3)
    bridge({'type': 'get-extensions'}); time.sleep(1)
    exercise('first start')
    # An extension with no side panel keeps Chrome's own behaviour.
    marks = {}
    for t in targets():
        if 'service_worker' in t.get('type', ''):
            marks[t['url'].split('/')[2]] = ev(t['webSocketDebuggerUrl'], "String(globalThis.__constellationsGroups) + ' ' + chrome.runtime.getManifest().name")
    print('workers:', marks)
    check('only the extension with a side panel was given the stand-in', sorted(marks.values()) == ['true Panel Worker', 'undefined Plain Worker'], marks)
finally:
    kill(p)

p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(5)
    bridge({'type': 'get-extensions'}); time.sleep(1)
    exercise('after a restart')
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
