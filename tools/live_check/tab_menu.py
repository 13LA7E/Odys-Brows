"""N-14: the tab's right-click menu (duplicate, mute, copy address, close others) and Ctrl+1 to
Ctrl+9."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

# An extension's side panel is the one place that can say whether a tab is really muted.
ext = tempfile.mkdtemp(prefix='cons-ext-')
json.dump({'manifest_version': 3, 'name': 'Mute Probe', 'version': '1.0', 'permissions': ['sidePanel', 'tabs'],
           'side_panel': {'default_path': 'panel.html'}, 'action': {}}, open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'panel.html'), 'w').write('<!doctype html><title>Probe</title>probe')
MUTED = "chrome.tabs.query({}).then(t => t.filter(x => x.url.includes('/a.html')).map(x => x.mutedInfo.muted))"
open(os.path.join(site, 'paste.html'), 'w').write('<!doctype html><title>Paste</title><textarea id=t autofocus></textarea>')

base = 'http://127.0.0.1:%d/' % SRV
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(''.join(base + n + '.html\n' for n in ('a', 'b', 'c')))

tabs = lambda: V('window.__uiState.tabs.map(t => [t.url.split("/").pop(), !!t.pinned])')
names = lambda: [n for n, _ in tabs()]
active = lambda: V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url || ""').split('/')[-1]


def menu_on(name):
    ui("(() => { const i = window.__uiState.tabs.findIndex(t => (t.url || '').endsWith('%s'));"
       "const b = document.querySelectorAll('.rail-tab-btn')[i];"
       "b.dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, cancelable: true})); return 1 })()" % name)
    time.sleep(0.8)
    return V("[...document.querySelectorAll('.tab-menu button')].map(b => b.textContent)")


def choose(label):
    ev(ui_ws(), "[...document.querySelectorAll('.tab-menu button')].find(b => b.textContent === '%s').click(); 1" % label, gesture=True)
    time.sleep(1.5)


def key(n):
    ui("window.dispatchEvent(new KeyboardEvent('keydown', {key: '%d', code: 'Digit%d', ctrlKey: true, bubbles: true})); 1" % (n, n))
    time.sleep(1.2)


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(names()) == 3, 15); time.sleep(3)

    items = menu_on('a.html')
    shots = os.path.join(ROOT, 'out', 'live', 'tab-menu')
    os.makedirs(shots, exist_ok=True)
    if not WINDOWS:
        host.capture(os.path.join(shots, 'menu'), 1)
    check('the menu has the new actions', items == ['Pin tab', 'Duplicate tab', 'Mute tab', 'Copy address', 'Bookmark', 'Reading view', 'Translate', 'Picture in picture', 'Save as picture', 'Forget on close', 'Forget this site', 'Close other tabs', 'Close tab'], items)
    choose('Duplicate tab')
    check('duplicate opens the same page in a new tab', names().count('a.html') == 2, names())

    bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(3)
    bridge({'type': 'get-extensions'}); time.sleep(0.8)
    bridge({'type': 'side-panel', 'id': V('window.__uiState.extensions[0]')['id']})
    probe = wait(lambda: page_ws('panel.html'), 15); time.sleep(1.5)
    menu_on('a.html'); choose('Mute tab')
    check('mute silences that tab, not its copy', sorted(ev(probe, MUTED)) == [False, True], ev(probe, MUTED))
    check('the menu then offers to unmute', 'Unmute tab' in menu_on('a.html'))
    choose('Unmute tab')
    check('unmute lets it be heard again', ev(probe, MUTED) == [False, False], ev(probe, MUTED))
    ui("document.querySelector('.side-close').click(); 1"); time.sleep(1.5)

    menu_on('b.html'); choose('Copy address')
    bridge({'type': 'open', 'url': base + 'paste.html'})
    pw = wait(lambda: page_ws('paste.html'), 15); time.sleep(2)
    if not WINDOWS:
        host.focus()
        ev(pw, "document.getElementById('t').focus(); 1")
        host._x('windowactivate', '--sync', host.windows()[1][0]); time.sleep(0.5)
        host._x('key', '--clearmodifiers', 'ctrl+v'); time.sleep(1)
        check('copy address puts it on the clipboard', ev(pw, "document.getElementById('t').value") == base + 'b.html', ev(pw, "document.getElementById('t').value"))

    now = names()
    key(2)
    check('Ctrl+2 goes to the second tab', active() == now[1], (active(), now))
    key(9)
    check('Ctrl+9 goes to the last tab', active() == now[-1], (active(), now))
    key(8)
    check('a number with no tab does nothing', active() == now[-1], (active(), now))
    if not WINDOWS:
        # Real keys, pressed in a row without touching anything in between.
        def real(combo):
            host._x('key', '--clearmodifiers', combo); time.sleep(1.5)

        def click_page():
            _, x, y, w, h = host.windows()[1]
            host.pointer_to(x + w // 2, y + h // 2); host._x('click', '1'); time.sleep(0.8)

        click_page(); real('ctrl+1')
        check('...and from inside a page too (real key)', active() == now[0], (active(), now))
        real('ctrl+2')
        check('a second number works straight after the first', active() == now[1], (active(), now))
        real('ctrl+t')
        check('and so does any other shortcut', len(names()) == len(now) + 1, names())
        real('ctrl+w')
        # A real right click, so the rail has the focus as it does when you use it.
        at = V("(() => { const r = document.querySelector('.rail-tab-btn').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2, window.devicePixelRatio] })()")
        _, mx, my = host.main_window()[:3]
        host.pointer_to(mx + at[0] * at[2], my + at[1] * at[2]); host._x('click', '3'); time.sleep(1.2)
        check('a real right click on a tab opens the menu', ui("!!document.querySelector('.tab-menu')") is True)
        click_page()
        check('a click on the web page closes the menu', ui("!document.querySelector('.tab-menu')") is True)

    menu_on('c.html'); choose('Pin tab')
    menu_on('b.html'); choose('Close other tabs'); time.sleep(1.5)
    check('close others keeps this tab and the pinned one', sorted(names()) == ['b.html', 'c.html'], tabs())
    check('...and shows the one it was asked on', active() == 'b.html', active())
    check('with only pinned company, close others is not offered', 'Close other tabs' not in menu_on('b.html'))
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e => e.children.length === 0 && e.textContent === 'Privacy')[0].click(); 1")
    time.sleep(1)
    check('Privacy says how connections are encrypted', ui("(document.querySelector('.privacy-pq') || {}).textContent || ''").startswith('Connections to sites'))
    if not WINDOWS:
        host.capture(os.path.join(shots, 'privacy'), 1)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
