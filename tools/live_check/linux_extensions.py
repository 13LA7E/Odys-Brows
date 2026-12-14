"""Linux: extensions (L-13). An extension loads while the app runs; the tab and the window it opens
by itself land in our Trail without a Chrome window showing; extensions other programs registered for
Chrome are not taken in; the private channel to Chromium stays private to this process."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

for name in ('tabbed', 'windowed'):
    open(os.path.join(site, name + '.html'), 'w').write(f'<!doctype html><title>{name}</title><p>{name}</p>')
ext = tempfile.mkdtemp(prefix='cons-ext-')
open(os.path.join(ext, 'manifest.json'), 'w').write(json.dumps(
    {'manifest_version': 3, 'name': 'Opens Things', 'version': '1.0', 'background': {'service_worker': 'bg.js'}}))
open(os.path.join(ext, 'bg.js'), 'w').write(f'''
chrome.runtime.onInstalled.addListener(() => {{
  setTimeout(() => chrome.tabs.create({{url: 'http://127.0.0.1:{SRV}/tabbed.html'}}), 1500);
  setTimeout(() => chrome.windows.create({{url: 'http://127.0.0.1:{SRV}/windowed.html'}}), 5000);
}});
''')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')


def x(*args):
    return subprocess.run(args, capture_output=True, text=True, timeout=10).stdout


def windows_now(pid):
    """Every visible window of the app: id -> (kind, width, height, title)."""
    found = {}
    for wid in x('xdotool', 'search', '--onlyvisible', '--pid', str(pid)).split():
        props = x('xprop', '-id', wid, '_NET_WM_WINDOW_TYPE', 'WM_NAME', '_NET_WM_WINDOW_OPACITY')
        geo = dict(l.split('=') for l in x('xdotool', 'getwindowgeometry', '--shell', wid).splitlines() if '=' in l)
        if geo:
            kind = 'page' if 'UTILITY' in props else 'normal'
            if 'OPACITY(CARDINAL) = 0' in props:
                kind = 'invisible'
            title = props.split('WM_NAME', 1)[-1].split('=', 1)[-1].split('\n')[0].strip()
            found[wid] = (kind, int(geo['WIDTH']), int(geo['HEIGHT']), title)
    return found


# A second one for the rest of what D-003 lists: network blocking, the options page and the popup.
ext2 = tempfile.mkdtemp(prefix='cons-ext2-')
open(os.path.join(ext2, 'manifest.json'), 'w').write(json.dumps({
    'manifest_version': 3, 'name': 'Blocks Things', 'version': '1.0',
    'permissions': ['declarativeNetRequest'], 'host_permissions': ['http://127.0.0.1/*'],
    'action': {'default_popup': 'popup.html'}, 'options_page': 'options.html',
    'declarative_net_request': {'rule_resources': [{'id': 'r', 'enabled': True, 'path': 'rules.json'}]}}))
open(os.path.join(ext2, 'rules.json'), 'w').write(json.dumps([{'id': 1, 'action': {'type': 'block'},
    'condition': {'urlFilter': '/blocked-by-extension.js', 'resourceTypes': ['script']}}]))
for name in ('popup', 'options'):
    open(os.path.join(ext2, name + '.html'), 'w').write(f'<!doctype html><title>ext {name}</title><p>ext {name}</p>')
open(os.path.join(site, 'blocked-by-extension.js'), 'w').write('window.ran = "yes";')
open(os.path.join(site, 'uses.html'), 'w').write(
    '<!doctype html><title>uses</title><script src="/blocked-by-extension.js"></script>')

p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    main = [w for w, v in windows_now(p.pid).items() if v[0] == 'normal']
    check('one ordinary window to begin with', len(main) == 1, windows_now(p.pid))

    fds = {n: os.readlink(f'/proc/{p.pid}/fd/{n}') for n in ('3', '4')}
    flags = {n: int(open(f'/proc/{p.pid}/fdinfo/{n}').read().split('flags:')[1].split()[0], 8) for n in ('3', '4')}
    check('Chromium has its two pipes, closed to any program we start',
          all(v.startswith('pipe:') for v in fds.values()) and all(f & 0o2000000 for f in flags.values()), (fds, flags))

    bridge({'type': 'load-unpacked-extension', 'path': ext})
    strays, end = {}, time.time() + 12
    while time.time() < end:
        for wid, v in windows_now(p.pid).items():
            if v[0] == 'normal' and wid not in main:
                strays.setdefault(wid, []).append((round(time.time() - end + 12, 2), v))
    listed = json.loads(ui('JSON.stringify(window.__uiState.extensions)'))
    check('the extension loads while the app runs', [e['name'] for e in listed] == ['Opens Things'], listed)
    titles = ui('JSON.stringify(window.__uiState)')
    check('the tab and the window it opened are tabs in the Trail',
          '/tabbed.html' in titles and '/windowed.html' in titles,
          [t.get('url') for t in targets() if t.get('type') == 'page'])
    check('no window of Chromium\'s own could be seen on screen', not strays,
          {w: (s[0], s[-1], len(s)) for w, s in strays.items()})
    check('our window is still there, alone, and has the keyboard again',
          [w for w, v in windows_now(p.pid).items() if v[0] != 'page'] == main and x('xdotool', 'getactivewindow').strip() in windows_now(p.pid),
          (windows_now(p.pid), x('xdotool', 'getactivewindow').strip()))
    def ran():
        bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/uses.html'})
        ws = wait(lambda: page_ws('uses.html'), 10)
        time.sleep(1.5)
        got = ev(ws, "document.readyState + ' ' + (window.ran || 'blocked')")
        bridge({'type': 'close', 'view': json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))})
        time.sleep(1)
        return got

    before = ran()
    bridge({'type': 'load-unpacked-extension', 'path': ext2})
    time.sleep(3)
    after = ran()
    check('its network rules block a request', (before, after) == ('complete yes', 'complete blocked'), (before, after))
    other = [e for e in json.loads(ui('JSON.stringify(window.__uiState.extensions)')) if e['name'] == 'Blocks Things']
    other = other[0] if other else {}
    bridge({'type': 'open', 'url': f"chrome-extension://{other.get('chrome_id')}/{other.get('options')}"})
    def loaded(part, title):
        def ready():
            ws = page_ws(part)
            return ws and ev(ws, "document.readyState + ' ' + document.title") == 'complete ' + title
        return bool(wait(ready, 20))

    check('its options page opens as a tab', loaded('options.html', 'ext options'), other.get('options'))
    count = len(windows_now(p.pid))
    bridge({'type': 'open-extension-popup', 'id': other.get('id')})
    ws = wait(lambda: page_ws('popup.html'), 10)
    time.sleep(1.5)
    now = windows_now(p.pid)
    got = ws and ev(ws, "document.title + ' ' + innerWidth")
    check('its popup opens in a window of ours, over the page',
          got and got.startswith('ext popup') and len(now) == count + 1, (got, now))
    bridge({'type': 'close-extension-popup'})
    time.sleep(1.5)
    check('...and closes', len(windows_now(p.pid)) == count and not page_ws('popup.html'), windows_now(p.pid))

    time.sleep(20)   # time for Chromium to fetch what other programs registered
    folder = os.path.join(prof, 'Constellations', 'Default', 'Extensions')
    got = os.listdir(folder) if os.path.isdir(folder) else []
    workers = [t['url'] for t in targets() if 'service_worker' in t.get('type', '')]
    registered = [f[:-5] for d in ('/usr/share/chromium/extensions', '/usr/share/google-chrome/extensions')
                  if os.path.isdir(d) for f in os.listdir(d) if f.endswith('.json')]
    check('extensions other programs registered for Chrome are not taken in',
          not set(got) & set(registered), (registered or 'none registered on this computer', got, workers))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
