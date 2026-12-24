"""Download options (Q-33): speed limit, one after the other, carry on after a restart, sort into
folders, by address, a chosen folder, ask where to save, and nothing left behind by a private window."""
import os, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

BLOCK = bytes(range(256)) * 256                       # 64 KiB; byte n of a file is n % 256
SIZE = 12_000_000
PACE = [0]                                            # seconds between two blocks of 64 KiB
SENT = [0]
REFERERS = []

class Files(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *a): pass
    def do_GET(self):
        name = self.path.strip('/')
        if '.' not in name or name == 'favicon.ico':
            body = b'<title>files</title>files' if not name else b''
            self.send_response(200 if not name else 404); self.send_header('Content-Type', 'text/html')
            self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body); return
        size = SIZE if name.startswith('big') else 3000
        if name == 'typed.txt': REFERERS.append(self.headers.get('Referer'))
        a, b = 0, size - 1
        r = self.headers.get('Range')
        if r:
            x, _, y = r.split('=')[1].partition('-'); a = int(x); b = min(int(y or b), b)
        self.send_response(206 if r else 200)
        if r: self.send_header('Content-Range', 'bytes %d-%d/%d' % (a, b, size))
        for h in (('Accept-Ranges', 'bytes'), ('ETag', '"%s"' % name), ('Content-Type', 'application/octet-stream'), ('Content-Length', str(b - a + 1))): self.send_header(*h)
        self.end_headers()
        try:
            while a <= b:
                part = BLOCK[a % 256:a % 256 + min(b - a + 1, 65000)]
                self.wfile.write(part); a += len(part); SENT[0] += len(part)
                if PACE[0]: self.wfile.flush(); time.sleep(PACE[0])
        except OSError:
            self.close_connection = True

class Server(ThreadingHTTPServer):
    daemon_threads = True
    def handle_error(self, *a): pass
srv = Server(('127.0.0.1', 8797), Files)
threading.Thread(target=srv.serve_forever, daemon=True).start()
BASE = 'http://127.0.0.1:8797/'

prof = tempfile.mkdtemp(prefix='cons-prof-')
home = downloads_dir(prof)
mine = os.path.join(prof, 'my files'); os.makedirs(mine)
os.makedirs(os.path.join(prof, 'Constellations'), exist_ok=True)
list_file = os.path.join(prof, 'Constellations', 'downloads.json')
settings_file = os.path.join(prof, 'Constellations', 'settings.json')
notes = os.path.join(prof, 'Constellations', 'unfinished-downloads')

def listed():
    try: return {e['name']: e for e in json.load(open(list_file))}
    except (OSError, ValueError): return {}
def state_of(name): return listed().get(name, {}).get('state')
def tree(d): return sorted(os.path.relpath(os.path.join(r, f), d) for r, _, fs in os.walk(d) for f in fs)
def whole(path):
    try: data = open(path, 'rb').read()
    except OSError: return False
    return len(data) == SIZE and data == (BLOCK * (SIZE // len(BLOCK) + 1))[:SIZE]
def start(args=()):
    p = launch(list(args), prof)
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1)
    bridge({'type': 'open', 'url': BASE}); wait(lambda: page_ws(':8797/'), 10); time.sleep(0.5)
    return p, V('window.__uiState.activeTab')
def fetch(name): bridge({'type': 'navigate', 'view': TAB, 'url': BASE + name})
def setting(**new): bridge({'type': 'save-settings', 'settings': {**V('window.__uiState.settings'), **new}}); ui('Object.assign(window.__uiState.settings, %s); 1' % json.dumps(new)); time.sleep(0.4)
def running(): return V('(window.__uiState.downloads||[]).filter(d=>d.active).map(d=>({name:d.name,received:d.received,speed:d.speed,detail:d.detail,paused:!!d.paused}))')
def page():
    bridge({'type': 'open', 'url': 'constellations://downloads'})
    wait(lambda: ui("!!document.querySelector('.downloads-page')") is True, 10); time.sleep(0.5)
ROW = "[...document.querySelectorAll('.downloads-row')].find(r=>r.querySelector('.downloads-name').textContent===%s)"
def row(name, js): return ui("(()=>{const r=%s; return r ? (%s) : null})()" % (ROW % json.dumps(name), js))
def press(name, label): return row(name, "(()=>{const b=[...r.querySelectorAll('button')].find(b=>b.textContent===%s); if(!b) return false; b.click(); return true})()" % json.dumps(label))
def windows_now():
    found = {}
    for wid in host._x('search', '--onlyvisible', '--name', '.*').split():
        g = dict(l.split('=') for l in host._x('getwindowgeometry', '--shell', wid).splitlines() if '=' in l)
        if g: found[wid] = (host._x('getwindowname', wid), int(g['X']), int(g['Y']), int(g['WIDTH']), int(g['HEIGHT']))
    return found
def dialog(before, path):
    """The system's window for a file or folder: types `path` and presses its button, or Esc without one."""
    new = wait(lambda: [v for k, v in windows_now().items() if k not in before and v[3] > 300], 15, 0.3)
    if not new: return None
    time.sleep(1.5)
    if path is None: host._x('key', 'Escape'); time.sleep(1); return new[0][0]
    host._x('key', 'ctrl+a'); host._x('type', '--delay', '20', path); time.sleep(1.2)
    _, x, y, w, h = new[0]
    host.pointer_to(x + w - 50, y + h - 23); time.sleep(0.3); host._x('click', '1'); time.sleep(1.5)
    return new[0][0]

p, TAB = start()
try:
    # Speed limit and turns
    setting(downloadLimit=1024, downloadsAtOnce=1)
    fetch('big1.bin'); wait(lambda: len(running()) == 1, 10, 0.2)
    fetch('big2.bin'); wait(lambda: len(running()) == 2, 10, 0.2); time.sleep(1.5)
    began, had = time.time(), running()[-1]['received']; time.sleep(3)
    now = {d['name']: d for d in running()}
    first, second = now.get('big1.bin', {}), now.get('big2.bin', {})
    rate = (first.get('received', 0) - had) / (time.time() - began)
    check('the speed limit of 1 MB/s holds', 700_000 < rate < 1_300_000, (round(rate), first))
    check('with one at a time the second waits and says so', second.get('detail') == 'Waiting for the others' and second.get('received', 0) < 400_000, second)
    setting(downloadLimit=0)
    wait(lambda: state_of('big1.bin') == 'done' and state_of('big2.bin') == 'done', 25, 0.3)
    check('without the limit both finish, one after the other', whole(os.path.join(home, 'big1.bin')) and whole(os.path.join(home, 'big2.bin')), tree(home))

    # Folders for each kind
    setting(sortDownloads=True, downloadsAtOnce=0)
    for n in ('song.mp3', 'paper.pdf', 'other.xyz', 'big3.zip'): fetch(n); time.sleep(0.8)
    wait(lambda: all(state_of(n) == 'done' for n in ('song.mp3', 'paper.pdf', 'other.xyz', 'big3.zip')), 20, 0.3)
    want = {os.path.join('Music', 'song.mp3'), os.path.join('Documents', 'paper.pdf'), 'other.xyz', os.path.join('Archives', 'big3.zip')}
    check('sorted: each kind in its folder, the rest beside them', want <= set(tree(home)), (tree(home), {n: (e['state'], e['path']) for n, e in listed().items()}, V('(window.__uiState.downloads||[]).map(d=>[d.name,d.detail,d.received])')))
    setting(sortDownloads=False)

    # By address
    ui("(document.querySelector('.downloads-popover [aria-label=Close]')||{click(){}}).click(); 1")
    page()
    ui("[...document.querySelectorAll('.downloads-page button')].find(b=>b.textContent==='From an address').click(); 1"); time.sleep(0.3)
    TYPE = "(()=>{const f=document.querySelector('.downloads-address'),i=f.querySelector('input'); i.value=%s; i.dispatchEvent(new Event('input')); f.requestSubmit(); return i.getAttribute('aria-invalid')})()"
    check('something that is no web address is refused', ui(TYPE % json.dumps('javascript:alert(1)')) == 'true' and ui(TYPE % json.dumps('two words')) == 'true')
    ui(TYPE % json.dumps(BASE + 'typed.txt'))
    wait(lambda: state_of('typed.txt') == 'done', 10, 0.2)
    check('...and no card covers the page', ui("!document.querySelector('.downloads-popover')") is True)
    check('a file by its address arrives, and its site is not told where you were', state_of('typed.txt') == 'done' and REFERERS == [None], (state_of('typed.txt'), REFERERS))

    # The page follows a running one, and it goes on after a restart
    PACE[0] = 0.9
    fetch('big4.bin'); wait(lambda: (running() or [{}])[0].get('received', 0) > 1_000_000, 15, 0.2)
    page()
    one = row('big4.bin', "r.querySelector('.downloads-note').textContent"); time.sleep(1.2)
    two = row('big4.bin', "r.querySelector('.downloads-note').textContent")
    check('the Downloads page shows how it goes', one and two and one != two and ' of ' in two, (one, two))
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'] + '-page', 1)
    check('...and can pause it', press('big4.bin', 'Pause') is True and bool(wait(lambda: 'Paused' in (row('big4.bin', "r.querySelector('.downloads-note').textContent") or ''), 5, 0.2)))
    press('big4.bin', 'Resume'); time.sleep(6)          # the note about what is there is written every 5 s
finally:
    if p.poll() is not None: print(open(os.path.join(prof, 'stderr.txt')).read()[-1500:])
    kill(p)                                             # as in a crash

left = [f for f in tree(home) if f.startswith('big4')]
check('after a crash the parts are still there, with a note', left == ['big4.bin.odypart'] and len(os.listdir(notes)) == 1, (left, os.listdir(notes) if os.path.isdir(notes) else None))
PACE[0] = 0
p, TAB = start()
try:
    page()
    text = row('big4.bin', "r.querySelector('.downloads-note').textContent") or ''
    check('after a restart it is listed as paused, with what is there', text.startswith('Paused · ') and ' of 11.4 MB' in text and not text.startswith('Paused · 0 B'), text)
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'] + '-paused', 1)
    SENT[0] = 0
    check('...and offers Resume', press('big4.bin', 'Resume') is True)
    wait(lambda: state_of('big4.bin') == 'done', 15, 0.2)
    check('it goes on, is whole, and was not fetched twice', whole(os.path.join(home, 'big4.bin')) and SENT[0] < SIZE, (state_of('big4.bin'), SENT[0]))
    check('no parts and no notes stay', not [f for f in tree(home) if f.endswith('.odypart')] and not os.listdir(notes), (tree(home), os.listdir(notes)))

    PACE[0] = 0.12
    fetch('big5.bin'); wait(lambda: (running() or [{}])[0].get('received', 0) > 1_000_000, 15, 0.2)
finally:
    kill(p)
p, TAB = start()
try:
    page()
    check('cancelling one that waits after a restart deletes its parts', press('big5.bin', 'Cancel') is True and bool(wait(lambda: not [f for f in tree(home) if f.startswith('big5')] and not os.listdir(notes), 5, 0.2)), tree(home))
    PACE[0] = 0

    # The UI cannot name a folder, only the system's window can
    setting(downloadFolder=mine); time.sleep(0.5)
    saved = json.load(open(settings_file))
    check('the UI cannot set the folder by itself', saved.get('downloadFolder', '') == '' and V('window.__uiState.downloadsFolder') == home, (saved.get('downloadFolder'), V('window.__uiState.downloadsFolder')))
    if os.environ.get('SHOT'):
        bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
        ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Downloads').click(); 1"); time.sleep(0.5)
        ui("window.__uiState.downloadsOpen=false; 1"); host.capture(os.environ['SHOT'] + '-settings', 1)
    if not WINDOWS:
        host.focus()
        before = windows_now(); bridge({'type': 'download-folder', 'usual': False}); title = dialog(before, mine)
        wait(lambda: V('window.__uiState.downloadsFolder') == mine, 8, 0.3)
        check('a folder is chosen in the system\'s window', V('window.__uiState.downloadsFolder') == mine, (title, V('window.__uiState.downloadsFolder')))
        fetch('there.txt'); wait(lambda: 'there.txt' in tree(mine), 8, 0.2)
        check('...and files go there', tree(mine) == ['there.txt'], tree(mine))
        bridge({'type': 'download-folder', 'usual': True}); time.sleep(0.6)
        check('...until the usual one is back', V('window.__uiState.downloadsFolder') == home, V('window.__uiState.downloadsFolder'))

        setting(askWhereToSave=True)
        count = len(listed())
        before = windows_now(); fetch('asked.txt'); title = dialog(before, None); time.sleep(1.5)
        check('asked where to save: closing the window means no download', title is not None and len(listed()) == count and not [f for f in tree(prof) if 'asked' in f], (title, listed().keys()))
        before = windows_now(); fetch('big6.bin'); dialog(before, os.path.join(mine, 'renamed.bin'))
        wait(lambda: state_of('renamed.bin') == 'done', 15, 0.2)
        check('...choosing a place and a name saves it there, whole', whole(os.path.join(mine, 'renamed.bin')) and state_of('renamed.bin') == 'done', (tree(mine), list(listed())))
        setting(askWhereToSave=False)
finally:
    if p.poll() is not None: print(p.poll(), open(os.path.join(prof, 'stderr.txt')).read()[-1500:])
    kill(p)

# A private window: closed in the middle of a download
PACE[0] = 0.12
p, TAB = start(['--private'])
try:
    fetch('big7.bin'); wait(lambda: (running() or [{}])[0].get('received', 0) > 500_000, 15, 0.2)
    there = [f for f in tree(home) if f.startswith('big7')]
    bridge({'type': 'close-window'})
    wait(lambda: p.poll() is not None, 15, 0.2)
    check('a private window closed during a download leaves nothing of it', bool(there) and p.poll() is not None and not [f for f in tree(home) if f.startswith('big7')] and not os.listdir(notes), (there, p.poll(), [f for f in tree(home) if f.startswith('big7')]))
finally:
    kill(p); srv.shutdown()
    if WINDOWS:
        for n in ('big1.bin', 'big2.bin', 'big4.bin', 'other.xyz', 'typed.txt', os.path.join('Music', 'song.mp3'), os.path.join('Documents', 'paper.pdf'), os.path.join('Archives', 'big3.zip')):
            try: os.remove(os.path.join(home, n))
            except OSError: pass
    shutil.rmtree(prof, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
