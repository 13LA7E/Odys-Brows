import atexit, json, os, subprocess, sys, time, threading, http.server, socketserver, urllib.request, shutil, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cdp
import host
from host import ROOT, EXE, WINDOWS, downloads_dir

host.enter_private_session()   # Linux only; returns at once on Windows

# Everything a check puts into the temporary folder goes again when it has passed: on Linux that folder
# often lies in memory, and 1,800 left behind filled it up (31 Dec 2026). After a failure they stay, to
# be looked at.
_made, _mkdtemp = [], tempfile.mkdtemp


def _remember(*a, **k):
    _made.append(_mkdtemp(*a, **k))
    return _made[-1]


def _tidy():
    if results and all(r[1] for r in results):
        for folder in _made:
            shutil.rmtree(folder, ignore_errors=True)


tempfile.mkdtemp = _remember
atexit.register(_tidy)
PORT = 9333
SRV = int(os.environ.get('LIVE_SRV', 8765))   # another one beside android/test/phone.py

# ---- local site -------------------------------------------------------------------
site = tempfile.mkdtemp(prefix='cons-site-')
open(os.path.join(site, 'a.html'), 'w').write('''<!doctype html><title>Page A</title>
<a id=blank href="/b.html" target=_blank>b</a>
<button id=wopen onclick="window.open('/c.html')">open</button>
<script>setTimeout(()=>{ try{window.open('/spam.html')}catch(e){} }, 1500)</script>
<p>Findme findme FINDME</p><div style="height:2000px"></div>''')
for n in ('b', 'c', 'spam'):
    open(os.path.join(site, n + '.html'), 'w').write(f'<!doctype html><title>Page {n.upper()}</title><p>{n}</p>')
with open(os.path.join(site, 'big.bin'), 'wb') as f:
    f.truncate(120 * 1024 * 1024)

class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k): super().__init__(*a, directory=site, **k)
    def log_message(self, *a): pass
    def copyfile(self, src, dst):  # throttle the big file so progress is observable
        if self.path.endswith('big.bin'):
            try:
                while True:
                    b = src.read(256 * 1024)
                    if not b: break
                    dst.write(b); time.sleep(0.02)
            except Exception: pass
        else:
            super().copyfile(src, dst)
class TS(socketserver.ThreadingMixIn, http.server.HTTPServer): daemon_threads = True
srv = TS(('127.0.0.1', SRV), H); threading.Thread(target=srv.serve_forever, daemon=True).start()

# ---- helpers -----------------------------------------------------------------------
results = []
def check(name, ok, info=''):
    results.append((name, ok, info)); print(('PASS ' if ok else 'FAIL ') + name + (' :: ' + str(info) if info else ''), flush=True)

def targets():
    for again in range(20):
        try:
            return json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json'))
        except urllib.error.URLError as e:
            # Seen once on Windows, for this question of ours to the browser (`port_use.py` measures it).
            if getattr(e.reason, 'winerror', 0) != 10048 or again == 19: raise
            print('  refused by Windows (10048), asked again', flush=True)
            time.sleep(0.5)
def ui_ws():
    for t in targets():
        if 'odyssey-ui' in t.get('url', ''): return t['webSocketDebuggerUrl']
def page_ws(sub):
    for t in targets():
        if t.get('type') == 'page' and sub in t.get('url', '') and 'odyssey-ui' not in t.get('url', ''): return t['webSocketDebuggerUrl']
def ev(ws, expr, gesture=False):
    s = cdp.ws_connect(ws)
    cdp.send(s, {"id": 1, "method": "Runtime.evaluate", "params": {"expression": expr, "awaitPromise": True, "returnByValue": True, "userGesture": gesture}})
    while True:
        m = cdp.recv(s)
        if m.get('id') == 1:
            s.close(); r = m.get('result', {}); return r.get('result', {}).get('value', r)
def ui(expr): return ev(ui_ws(), expr)
# compact, as the UI's JSON.stringify writes it (the bridge picks a size limit from the first bytes)
def bridge(obj): return ui(f"window.odysseyBridge({json.dumps(json.dumps(obj, separators=(',', ':')))}); 1")
def apart(w, js):
    """In the world of our own scripts: the page's world sees nothing of what they do."""
    s = cdp.ws_connect(w)
    def ask(i, method, params):
        cdp.send(s, {'id': i, 'method': method, 'params': params})
        while True:
            m = cdp.recv(s)
            if m.get('id') == i: return m.get('result', {})
    try:
        frame = ask(1, 'Page.getFrameTree', {})['frameTree']['frame']['id']
        world = ask(2, 'Page.createIsolatedWorld', {'frameId': frame, 'worldName': 'constellations'})['executionContextId']
        r = ask(3, 'Runtime.evaluate', {'expression': js, 'contextId': world, 'returnByValue': True, 'awaitPromise': True})
        return r['result'].get('value', r)
    finally:
        s.close()

def wait(fn, t=15, step=0.5):
    end = time.time() + t
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(step)
    return None

def launch(args, profile):
    # UI_SCALE=110% runs any check with another interface size.
    if os.environ.get('UI_SCALE'):
        folder = os.path.join(profile, 'Constellations')
        file = os.path.join(folder, 'settings.json')
        os.makedirs(folder, exist_ok=True)
        now = json.load(open(file)) if os.path.exists(file) else {}
        json.dump({'uiScale': os.environ['UI_SCALE'], **now}, open(file, 'w'))
    return host.launch([f'--remote-debugging-port={PORT}'] + args, profile)

def kill(p):
    p.kill(); host.kill_all(); time.sleep(2)

STATE = "(()=>{const t=[...document.querySelectorAll('*')];return 0})()"


# ---- real pointer at a point of the main window (client DIP), for edge-hover tests
def real_cursor(x_dip, y_dip):
    if not WINDOWS:
        host.focus()
        _wid, wx, wy, ww, wh = host.main_window()
        dpi = ui('window.devicePixelRatio')
        x = wx + (ww + x_dip * dpi if x_dip < 0 else x_dip * dpi)
        y = wy + (wh + y_dip * dpi if y_dip < 0 else y_dip * dpi)
        host.pointer_to(x, y); time.sleep(0.05); host.pointer_to(x + 1, y); time.sleep(0.6)
        return
    import ctypes, ctypes.wintypes as wt
    u32 = ctypes.windll.user32; u32.SetProcessDPIAware()
    pids = set(int(l.split(',')[1].strip('"')) for l in subprocess.run(['tasklist', '/FI', 'IMAGENAME eq constellations.exe', '/FO', 'CSV', '/NH'], capture_output=True, text=True).stdout.splitlines() if l.strip())
    best = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(h, l):
        pid = wt.DWORD(); u32.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value in pids and u32.IsWindowVisible(h):
            r = wt.RECT(); u32.GetWindowRect(h, ctypes.byref(r))
            best.append(((r.right - r.left) * (r.bottom - r.top), h))
        return True
    u32.EnumWindows(cb, 0)
    hw = max(best)[1]
    u32.ShowWindow(hw, 9) if u32.IsIconic(hw) else None
    u32.SetForegroundWindow(hw)
    dpi = ui('window.devicePixelRatio')
    pt = wt.POINT(0, 0); u32.ClientToScreen(hw, ctypes.byref(pt))
    cr = wt.RECT(); u32.GetClientRect(hw, ctypes.byref(cr))
    x = pt.x + (cr.right + x_dip * dpi if x_dip < 0 else x_dip * dpi)
    y = pt.y + (cr.bottom + y_dip * dpi if y_dip < 0 else y_dip * dpi)
    u32.SetCursorPos(int(x), int(y)); time.sleep(0.05); u32.SetCursorPos(int(x) + 1, int(y)); time.sleep(0.6)
