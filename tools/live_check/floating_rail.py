"""Both OSes (N-06): with Settings > Appearance > Floating trail on, the trail floats over a web
page, slides away after a few seconds, and comes back at the left edge. Off, it is docked."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
if WINDOWS:
    import ctypes, ctypes.wintypes as wt
    u32 = ctypes.windll.user32; g32 = ctypes.windll.gdi32; u32.SetProcessDPIAware()


def covered(x_dip, y_dip, dpi):
    """True if a page window covers this main-window DIP point (no hole there)."""
    if not WINDOWS:
        return host.covered(x_dip * dpi, y_dip * dpi)
    pids = set(int(l.split(',')[1].strip('"')) for l in subprocess.run(['tasklist', '/FI', 'IMAGENAME eq constellations.exe', '/FO', 'CSV', '/NH'], capture_output=True, text=True).stdout.splitlines() if l.strip())
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(h, l):
        pid = wt.DWORD(); u32.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value in pids and u32.IsWindowVisible(h):
            r = wt.RECT(); u32.GetWindowRect(h, ctypes.byref(r))
            found.append(((r.right - r.left) * (r.bottom - r.top), h, r))
        return True
    u32.EnumWindows(cb, 0)
    # Page windows are owned by the main window. (A floating trail makes a page as large as it,
    # so size alone does not tell them apart.)
    u32.GetWindow.restype = wt.HWND
    owners = [w for w in found if not u32.GetWindow(w[1], 4)] or found
    main = max(owners, key=lambda w: w[0])[1]
    at = wt.POINT(0, 0); u32.ClientToScreen(main, ctypes.byref(at))
    sx, sy = at.x + int(x_dip * dpi), at.y + int(y_dip * dpi)
    # The topmost window that has a region is the page on screen (the list is front to back).
    # Its region is counted from its own corner, and a docked page does not start at the main one's.
    for _, h, r in found:
        rgn = g32.CreateRectRgn(0, 0, 0, 0)
        shaped = u32.GetWindowRgn(h, rgn) >= 2
        inside = shaped and bool(g32.PtInRegion(rgn, sx - r.left, sy - r.top))
        g32.DeleteObject(rgn)
        if shaped:
            return inside
    return None


out = os.path.join(ROOT, 'out', 'live', 'floating-rail')
os.makedirs(out, exist_ok=True)
prof = tempfile.mkdtemp(prefix='cons-prof-')
urls = os.path.join(prof, 'urls.txt')
open(urls, 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)
p = launch(['--urls-file=' + urls], prof)
D = lambda n: ui("document.getElementById('app').dataset.%s" % n)
shell = lambda: ui('window.__uiState.page')


def tab_of(url_part):
    return json.loads(ui("JSON.stringify((window.__uiState.tabs.find(t=>(t.url||'').includes('%s'))||{}).id)" % url_part))


def switch_floating():
    """Flips the setting on the settings page, then goes back to the web page."""
    bridge({'type': 'open', 'url': 'constellations://settings'})
    time.sleep(1.0)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Appearance')[0].click(); 1")
    time.sleep(0.6)
    ui("[...document.querySelectorAll('.settings-content button[aria-label=\"Floating trail\"]')][0].click(); 1")
    time.sleep(0.8)
    on = ui('!!window.__uiState.settings.floatingRail')
    bridge({'type': 'show', 'view': tab_of('a.html')})
    time.sleep(1.2)
    time.sleep(1.2)
    return on


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: shell() == 'web', 20, 0.1)
    time.sleep(2)
    dpi = ui('window.devicePixelRatio'); ih = ui('window.innerHeight')
    check('at first the trail is docked: no page window over it', D('railFloat') == '0' and not covered(30, ih // 2, dpi))

    check('the setting switches on', switch_floating() is True)
    check('over a web page the trail floats and shows for a moment', D('railFloat') == '1' and D('rail') == 'shown', (D('railFloat'), D('rail')))
    check('...with a hole in the page window', wait(lambda: covered(30, ih // 2, dpi) is False, 3, 0.1))
    wait(lambda: D('rail') == 'hidden', 10, 0.1)
    time.sleep(1.0)
    if not WINDOWS:
        host.capture(os.path.join(out, 'hidden'), 1)
    check('after a few seconds it slides away', D('rail') == 'hidden', D('rail'))
    check('...and the page has the whole width, to the left edge', covered(30, ih // 2, dpi) is True and covered(2, ih // 2, dpi) is True)

    real_cursor(2, ih // 2)
    time.sleep(1.0)
    check('the pointer at the left edge brings it back', D('rail') == 'shown', D('rail'))
    check('...and its hole returns', covered(30, ih // 2, dpi) is False)
    real_cursor(30, ih // 2)
    time.sleep(3.5)
    if not WINDOWS:
        host.capture(os.path.join(out, 'shown'), 1)
    check('it stays while the pointer is on it', D('rail') == 'shown', D('rail'))
    real_cursor(500, 300)
    wait(lambda: D('rail') == 'hidden', 8, 0.1)
    check('moving away hides it again', D('rail') == 'hidden', D('rail'))
    time.sleep(0.6)

    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/b.html' % SRV})
    time.sleep(1.2)
    check('a new tab shows it for a moment', D('rail') == 'shown', D('rail'))

    bridge({'type': 'open', 'url': ''})
    time.sleep(1.2)
    check('on the new-tab page it is docked as designed', D('railFloat') == '0' and ui("document.querySelector('.rail').getBoundingClientRect().left") == 0)

    for page in ('settings', 'chat', 'notes', 'history', 'downloads', 'bookmarks'):
        bridge({'type': 'open', 'url': 'constellations://' + page})
        check('%s: the trail floats there too' % page, wait(lambda: D('railFloat') == '1' and D('rail') == 'shown' and ui("Math.round(document.querySelector('.page').getBoundingClientRect().left)") == 0, 4, 0.1), (D('railFloat'), D('rail')))
        if not WINDOWS: host.capture(os.path.join(out, page + '-shown'), 1)
        real_cursor(700, 300)
        check('... and slides away', wait(lambda: D('rail') == 'hidden', 8, 0.1), D('rail'))
        check('... while the Helm and the notch stay', D('helm') == 'shown' and D('notch') == 'shown', (D('helm'), D('notch')))
        if not WINDOWS: time.sleep(.4); host.capture(os.path.join(out, page + '-hidden'), 1)
        real_cursor(2, ih // 2)
        check('... and comes back at the left edge', wait(lambda: D('rail') == 'shown', 4, 0.1), D('rail'))
        real_cursor(700, 300)
    bridge({'type': 'open', 'url': ''}); time.sleep(1)
    check('a new tab after them has it docked again', D('railFloat') == '0' and D('rail') == 'shown', (D('railFloat'), D('rail')))

    check('the setting switches off', switch_floating() is False)
    time.sleep(1.0)
    check('off again: docked, and no page window over it', D('railFloat') == '0' and not covered(30, ih // 2, dpi))
finally:
    kill(p)

print(f'{sum(bool(ok) for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
