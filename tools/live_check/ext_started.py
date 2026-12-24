"""What an extension with a side panel hears when the browser starts: "installed" once, when it really
is new, afterwards "started", and "updated" after a new version. Claude's extension opens its sign-in
page on "installed", and heard that at every start."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

ext = tempfile.mkdtemp(prefix='cons-ext-')


def write(version):
    json.dump({'manifest_version': 3, 'name': 'Welcome', 'version': version, 'permissions': ['sidePanel', 'tabs'],
               'side_panel': {'default_path': 'panel.html'}, 'background': {'service_worker': 'bg.js'}},
              open(os.path.join(ext, 'manifest.json'), 'w'))


write('1.0')
open(os.path.join(ext, 'panel.html'), 'w').write('<!doctype html><title>Panel</title>panel')
# Like Claude's: a page of its own on "installed", and nothing else on the others.
open(os.path.join(ext, 'bg.js'), 'w').write("""
globalThis.heard = [];
chrome.runtime.onInstalled.addListener((d) => {
  heard.push(d.reason + (d.previousVersion ? ' ' + d.previousVersion : ''));
  if (d.reason === 'install') chrome.tabs.create({ url: 'http://127.0.0.1:%d/b.html?welcome' });
});
chrome.runtime.onStartup.addListener(() => heard.push('started'));
""" % SRV)
prof = tempfile.mkdtemp(prefix='cons-prof-')


def heard():
    for t in targets():
        if 'service_worker' in t.get('type', '') and 'bg.js' in t.get('url', ''):
            return ev(t['webSocketDebuggerUrl'], "globalThis.heard.join(', ')")


def welcomes(): return sum('b.html?welcome' in t.get('url', '') for t in targets() if t.get('type') == 'page')


def run(label, expected, pages, first=None, last=None):
    p = launch([], prof)
    try:
        wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
        if first: first()
        got = wait(lambda: heard(), 12); time.sleep(1.5)
        check(f'{label}: it hears "{expected}"', heard() == expected, (got, heard()))
        check(f'{label}: {pages} welcome page(s)', welcomes() == pages, welcomes())
        if last: last()
    finally:
        kill(p)


def off_and_on():
    known = json.loads(ui('JSON.stringify(window.__uiState.extensions||[])')) or []
    if not known:
        bridge({'type': 'get-extensions'}); time.sleep(1)
        known = json.loads(ui('JSON.stringify(window.__uiState.extensions)'))
    for on in (False, True):
        bridge({'type': 'toggle-extension', 'id': known[0]['id'], 'enabled': on}); time.sleep(2)
    check('switched off and on again: no welcome page either', wait(lambda: heard(), 8) == 'started' and welcomes() == 0, (heard(), welcomes()))


run('a new extension', 'install', 1, first=lambda: bridge({'type': 'load-unpacked-extension', 'path': ext}))
run('the next start', 'started', 0, last=off_and_on)
# A list saved before 0.1.7 does not say which version ran: it must not count as new.
for dp, _dn, fn in os.walk(prof):
    for f in fn:
        path = os.path.join(dp, f)
        if f.endswith('.json') and '"last_run"' in open(path, encoding='utf-8', errors='replace').read():
            d = json.load(open(path, encoding='utf-8'))
            for e in (d.values() if isinstance(d, dict) else d):
                for x in ([e] if 'last_run' in e else e.values() if isinstance(e, dict) else e): x.pop('last_run', None)
            json.dump(d, open(path, 'w', encoding='utf-8')); print('old list:', f)
run('a list from an earlier version', 'started', 0)
write('1.1')
run('a new version', 'update 1.0', 0)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
