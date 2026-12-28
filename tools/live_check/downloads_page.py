"""The Downloads page (N-09): time left while it runs, the list and search, download again after a
failure, remove and clear, the list after a restart, and nothing kept by a private window."""
import os, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

HITS = {'broken': 0, 'whole': False}     # broken.bin stops half way until 'whole'
ASKED = []                               # (cookie, referrer) of every request for a part of members.bin

class Files(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        name = self.path.strip('/').split('?')[0]
        shown = name
        if name == 'members.bin':
            # Only for who is signed in, as on sites with an account.
            if 'member=yes' not in (self.headers.get('Cookie') or ''):
                self.send_response(403); self.send_header('Content-Length', '0'); self.end_headers(); return
            if self.headers.get('Range'):
                ASKED.append((self.headers['Cookie'], self.headers.get('Referer') or ''))
            name = 'large.bin'
        if name == 'large.bin' and self.headers.get('Range'):
            first, _, last = self.headers['Range'].split('=')[1].partition('-')
            first, last = int(first), int(last or 16_000_000 - 1)
            self.send_response(206)
            self.send_header('Content-Range', 'bytes %d-%d/16000000' % (first, last))
            self.send_header('Content-Length', str(last - first + 1))
            self.send_header('Accept-Ranges', 'bytes')
            self.end_headers()
            try:
                for at in range(first, last + 1, 50_000):
                    self.wfile.write(b'x' * min(50_000, last + 1 - at)); self.wfile.flush(); time.sleep(0.25)
            except OSError:
                pass
            return
        if name == '':
            self.send_response(200); self.send_header('Content-Type', 'text/html'); self.send_header('Set-Cookie', 'member=yes; HttpOnly'); self.end_headers()
            self.wfile.write(b'<title>files</title>files'); return
        size = {'slow.bin': 4_000_000, 'large.bin': 16_000_000}.get(name, 200_000)
        short = False
        if name == 'broken.bin':
            HITS['broken'] += 1
            short = not HITS['whole']
        self.send_response(200)
        self.send_header('Content-Type', 'application/octet-stream')
        self.send_header('Content-Disposition', 'attachment; filename=' + shown)
        self.send_header('Content-Length', str(size))
        self.end_headers()
        try:
            if name in ('slow.bin', 'large.bin'):
                for _ in range(size // 100_000):
                    self.wfile.write(b'x' * 100_000); self.wfile.flush(); time.sleep(0.25)
            else:
                self.wfile.write(b'x' * (size // 4 if short else size))
            self.close_connection = True
        except OSError:
            pass

srv = ThreadingHTTPServer(('127.0.0.1', 8791), Files)
threading.Thread(target=srv.serve_forever, daemon=True).start()
BASE = 'http://127.0.0.1:8791/'

prof = tempfile.mkdtemp(prefix='cons-prof-')
dl_dir = downloads_dir(prof)
before = set(os.listdir(dl_dir)) if os.path.isdir(dl_dir) else set()
list_file = os.path.join(prof, 'Constellations', 'downloads.json')
open(os.path.join(prof, 'urls.txt'), 'w').write(BASE + '\n')

def saved():
    try: return json.load(open(list_file))
    except (OSError, ValueError): return []

def state_of(name): return next((e['state'] for e in saved() if e['name'].startswith(name)), None)
def start(args=()):
    p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')] + list(args), prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    return p
def fetch(name):
    bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': BASE}); time.sleep(2)
    pw = wait(lambda: page_ws(':8791/'), 10)
    ev(pw, "location.href='%s%s'" % (BASE, name), gesture=True)
def names(): return V("[...document.querySelectorAll('.downloads-row .downloads-name')].map(n=>n.textContent)")
def row(name, js): return ui("(()=>{const r=[...document.querySelectorAll('.downloads-row')].find(r=>r.querySelector('.downloads-name').textContent===%s); return r ? (%s) : null})()" % (json.dumps(name), js))
def press(name, label): return row(name, "(()=>{const b=[...r.querySelectorAll('button')].find(b=>b.textContent===%s); if(!b) return false; b.click(); return true})()" % json.dumps(label))
def note(name): return row(name, "r.querySelector('.downloads-note').textContent") or ''
def open_page():
    bridge({'type': 'open', 'url': 'constellations://downloads'})
    wait(lambda: ui("!!document.querySelector('.downloads-page')") is True, 10); time.sleep(0.8)

def press_card(label): ui("document.querySelector('.downloads-popover [aria-label=\\'%s\\']').click(); 1" % label)
def got(): return V("((window.__uiState.downloads||[]).find(d=>d.active)||{}).received||0")
def pause_and_resume(what):
    press_card('Pause'); time.sleep(1.5)
    a = got(); time.sleep(2); b = got()
    check('%s: Pause stops it and offers Resume' % what, a == b and ui("!!document.querySelector('.downloads-popover [aria-label=Resume]')") is True, (a, b))
    press_card('Resume')
    check('%s: Resume carries on' % what, bool(wait(lambda: got() > b, 8, 0.3)), (b, got()))

p = start()
try:
    fetch('slow.bin')
    left = wait(lambda: ui("(document.querySelector('.downloads-popover')||{}).textContent||''").find(' left') > 0, 10, 0.3)
    check('a running download says how long is left', bool(left), ui("(document.querySelector('.downloads-popover')||{}).textContent||''"))
    check('...and is in the list as running', wait(lambda: state_of('slow') == 'active', 5), saved())
    pause_and_resume('the engine\'s own download')
    wait(lambda: state_of('slow') == 'done', 30)
    check('...then as done', state_of('slow') == 'done', saved())
    check('the finished row on the card can show the folder', wait(lambda: ui("!!document.querySelector('.downloads-popover .dl-folder')") is True, 5) is True)

    fetch('large.bin')
    part = lambda: any(f.startswith('large.bin.') for f in set(os.listdir(dl_dir)) - before)
    several = wait(lambda: ' connections' in ui("(document.querySelector('.downloads-popover')||{}).textContent||''"), 15, 0.3)
    check('a large download runs over several connections', bool(several) and bool(wait(part, 5)), ui("(document.querySelector('.downloads-popover')||{}).textContent||''"))
    card = lambda: ui("(document.querySelector('.downloads-popover')||{}).textContent||''")
    first = card(); time.sleep(1.5)
    check('...and its progress is reported as it goes', ' left' in card() and card() != first, (first, card()))
    pause_and_resume('over several connections')
    press_card('Cancel download')
    wait(lambda: state_of('large') == 'cancelled', 15)
    check('cancelling it is listed as cancelled, and no part file stays', state_of('large') == 'cancelled' and not part(), (state_of('large'), sorted(set(os.listdir(dl_dir)) - before)))

    fetch('large.bin')
    done = wait(lambda: V("(window.__uiState.downloads||[]).filter(d=>d.name.startsWith('large')&&d.done).length") >= 1, 60)
    big = next((e for e in saved() if e['name'].startswith('large') and e['state'] == 'done'), None)
    check('a large download that is left alone finishes, whole', bool(done) and bool(big) and os.path.getsize(big['path']) == 16_000_000, (done, saved()))
    if big:
        open_page(); press(big['name'], 'Remove')
        os.remove(big['path'])

    fetch('members.bin')
    check('a file behind a sign-in also comes over several connections', bool(wait(lambda: ' connections' in card(), 15, 0.3)) and len(ASKED) > 1, (card(), ASKED[:3]))
    check('...which say who is signed in and where the link was', bool(ASKED) and all('member=yes' in c and r == BASE for c, r in ASKED), ASKED[:3])
    press_card('Cancel download'); wait(lambda: state_of('members') == 'cancelled', 15)
    open_page(); press('members.bin', 'Remove')

    fetch('broken.bin')
    wait(lambda: state_of('broken') == 'failed', 20)
    check('a download that stops half way is marked as failed', state_of('broken') == 'failed', saved())

    card = wait(lambda: ui("!!document.querySelector('.downloads-popover .dl-retry')") is True, 20)
    check('...and the card says so, with Retry', bool(card), ui("(document.querySelector('.downloads-popover')||{}).textContent||''"))

    open_page()
    check('the Downloads page lists both, newest first', names()[:3] == ['broken.bin', 'large.bin', 'slow.bin'], names())
    check('a finished one can be opened and shown', row('slow.bin', "[...r.querySelectorAll('button')].map(b=>b.textContent)") == ['Open', 'Show in folder', 'Make private', 'Remove'], row('slow.bin', "[...r.querySelectorAll('button')].map(b=>b.textContent)"))
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'], 1)
    ui("(()=>{const s=document.querySelector('.downloads-search'); s.value='slow'; s.dispatchEvent(new Event('input'))})(); 1")
    check('search narrows the list', names() == ['slow.bin'], names())
    ui("(()=>{const s=document.querySelector('.downloads-search'); s.value=''; s.dispatchEvent(new Event('input'))})(); 1")

    HITS['whole'] = True
    tries = HITS['broken']
    check('the failed one offers to download again', press('broken.bin', 'Download again') is True)
    wait(lambda: state_of('broken') == 'done', 20)
    check('...which downloads it', HITS['broken'] > tries and state_of('broken') == 'done', (HITS, saved()))

    os.remove(next(e['path'] for e in saved() if e['name'] == 'slow.bin'))
    open_page(); bridge({'type': 'query-downloads'}); time.sleep(0.8)
    check('a deleted file is said to be gone, with no Open button', 'moved or deleted' in note('slow.bin') and press('slow.bin', 'Open') is False, note('slow.bin'))

    count = len(saved())
    press('slow.bin', 'Remove'); time.sleep(0.8)
    check('Remove takes one off the list', len(saved()) == count - 1 and 'slow.bin' not in names(), (count, saved()))
finally:
    kill(p)

time.sleep(1)
left_over = [e['name'] for e in saved()]
p = start()
try:
    open_page()
    check('the list is still there after a restart', bool(left_over) and sorted(names()) == sorted(left_over), (names(), left_over))
    ui("[...document.querySelectorAll('.downloads-page button')].find(b=>b.textContent==='Clear list').click(); 1"); time.sleep(0.8)
    check('Clear list empties it', names() == [] and saved() == [], (names(), saved()))
    kept = [f for f in set(os.listdir(dl_dir)) - before if f.startswith('broken')]
    check('...and keeps the files', len(kept) > 0, kept)
finally:
    kill(p)

time.sleep(1)
os.path.exists(list_file) and os.remove(list_file)
p = start(['--private'])
try:
    fetch('plain.bin')
    got = wait(lambda: V('(window.__uiState.downloads||[]).filter(d=>d.done).length') >= 1, 20)
    open_page()
    check('a private window lists its download', bool(got) and names() == ['plain.bin'], names())
    check('...and writes no list to disk', not os.path.exists(list_file))
finally:
    kill(p)
    srv.shutdown()
    for f in set(os.listdir(dl_dir)) - before:
        try: os.remove(os.path.join(dl_dir, f))
        except OSError: pass
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
