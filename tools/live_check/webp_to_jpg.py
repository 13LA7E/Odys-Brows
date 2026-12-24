"""WebP and AVIF pictures are saved as JPG (Q-31): see-through ones as PNG, moving ones and a file that
only claims to be a picture stay, the list and the disk agree, and the setting turns it off."""
import base64, io, os, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image, features

def made(kind, mode='RGB', colour=(200, 40, 30), frames=1, **how):
    out = io.BytesIO()
    first = Image.new(mode, (320, 200), colour)
    if frames > 1:
        how.update(save_all=True, append_images=[Image.new(mode, (320, 200), (30, 40, 200))] * (frames - 1), duration=100)
    first.save(out, kind, **how)
    return out.getvalue()

WEBP = made('WEBP')
turned = Image.Exif(); turned[0x0112] = 6                  # "turn me a quarter to the right"
FILES = {
    'photo.webp': WEBP,
    'named.jpg': WEBP,                                     # sites do this: a WebP picture called .jpg
    'clear.webp': made('WEBP', 'RGBA', (10, 200, 30, 90), lossless=True),
    'solid.webp': made('WEBP', 'RGBA', (10, 200, 30, 255), lossless=True),
    'moving.webp': made('WEBP', frames=3),
    'turned.webp': made('WEBP', exif=turned),
    'broken.webp': WEBP[:30] + b'\x00' * 400,
    'real.jpg': made('JPEG'),
    'kept.webp': WEBP,
}
if features.check('avif'):
    FILES['photo2.avif'] = made('AVIF')

class Server(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        name = self.path.strip('/')
        body = FILES.get(name, b'<title>pictures</title>pictures')
        if name == 'search':                               # small previews are written into the page, as on Google Images
            body = b'<title>search</title><style>body{margin:0}img{width:100vw;height:100vh}</style><img src="data:image/webp;base64,%s">' % base64.b64encode(WEBP)
        self.send_response(200 if name in FILES or name in ('', 'search') else 404)
        self.send_header('Content-Type', 'application/octet-stream' if name in FILES else 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers(); self.wfile.write(body)

srv = ThreadingHTTPServer(('127.0.0.1', 8796), Server)
threading.Thread(target=srv.serve_forever, daemon=True).start()
BASE = 'http://127.0.0.1:8796/'
prof = tempfile.mkdtemp(prefix='cons-prof-')
dl_dir = downloads_dir(prof)
before = set(os.listdir(dl_dir)) if os.path.isdir(dl_dir) else set()
list_file = os.path.join(prof, 'Constellations', 'downloads.json')

def listed():
    try: return {e['name']: e for e in json.load(open(list_file))}
    except (OSError, ValueError): return {}
def files(): return set(os.listdir(dl_dir)) - before
def picture(name):
    try:
        with Image.open(os.path.join(dl_dir, name)) as i: i.load(); return i.format, i.size, i.convert('RGB').getpixel((9, 9))
    except (OSError, SyntaxError) as e: return type(e).__name__, None, None
def fetch(name):
    # Typed in: a page that starts several by itself has to ask first.
    bridge({'type': 'navigate', 'view': TAB, 'url': BASE + name})
def close(a, b): return a and all(abs(x - y) <= 6 for x, y in zip(a, b))
RED = (200, 40, 30)

p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1)
    bridge({'type': 'open', 'url': BASE}); wait(lambda: page_ws(':8796/'), 10); time.sleep(1)
    TAB = json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))

    fetch('photo.webp')
    wait(lambda: 'photo.jpg' in listed(), 15, 0.2)
    kind, size, colour = picture('photo.jpg')
    check('a WebP picture is saved as a real JPG', kind == 'JPEG' and size == (320, 200) and close(colour, RED), (kind, size, colour))
    check('...the WebP file is gone', files() == {'photo.jpg'}, files())
    entry = listed().get('photo.jpg', {})
    check('...the list has the new name, place and size', len(listed()) == 1 and entry.get('path', '').endswith('photo.jpg') and entry.get('size') == os.path.getsize(os.path.join(dl_dir, 'photo.jpg')), listed())
    check('...and the card says so', wait(lambda: 'photo.jpg' in (ui("(document.querySelector('.downloads-popover')||{}).textContent||''") or ''), 5), ui("(document.querySelector('.downloads-popover')||{}).textContent||''"))

    names = [n for n in FILES if n not in ('photo.webp', 'kept.webp')]
    for n in names: fetch(n); time.sleep(0.4)
    want = {'photo.jpg', 'named.jpg', 'clear.png', 'solid.jpg', 'moving.webp', 'turned.jpg', 'broken.webp', 'real.jpg'} | ({'photo2.jpg'} if 'photo2.avif' in FILES else set())
    wait(lambda: files() == want and set(listed()) == want, 20, 0.3)
    check('several at once: every file has the right name', files() == want and set(listed()) == want, (sorted(files()), sorted(listed())))
    check('a WebP picture that a site calls .jpg becomes a real one', picture('named.jpg')[0] == 'JPEG' and close(picture('named.jpg')[2], RED), picture('named.jpg'))
    with Image.open(os.path.join(dl_dir, 'clear.png')) as i: see = i.convert('RGBA').getpixel((5, 5))
    check('a see-through one becomes a PNG and stays see-through', 80 < see[3] < 100, see)
    check('one that only could be see-through becomes a JPG', picture('solid.jpg')[0] == 'JPEG', picture('solid.jpg'))
    page = page_ws(':8796/') or page_ws('')
    shown = None
    try: shown = tuple(json.loads(ev(page, "(async()=>{const i=new Image();i.src='/turned.webp';await i.decode();return JSON.stringify([i.naturalWidth,i.naturalHeight])})()")))
    except Exception as e: shown = repr(e)
    check('a photo with a turn written in it looks as on the page', picture('turned.jpg')[1] == shown, (picture('turned.jpg')[1], shown))
    check('a moving one stays exactly as it was', open(os.path.join(dl_dir, 'moving.webp'), 'rb').read() == FILES['moving.webp'])
    check('a damaged one stays exactly as it was', open(os.path.join(dl_dir, 'broken.webp'), 'rb').read() == FILES['broken.webp'])
    check('a real JPG is not touched', open(os.path.join(dl_dir, 'real.jpg'), 'rb').read() == FILES['real.jpg'])
    if 'photo2.avif' in FILES:
        check('an AVIF picture becomes a JPG', picture('photo2.jpg')[0] == 'JPEG' and close(picture('photo2.jpg')[2], RED), picture('photo2.jpg'))
    check('the frame that read them is gone', ui("document.querySelectorAll('iframe').length") == 0)

    fetch('photo.webp')
    wait(lambda: 'photo (1).jpg' in listed(), 15, 0.2)
    check('a name that is taken is not replaced', {'photo.jpg', 'photo (1).jpg'} <= files() and 'photo.webp' not in files(), sorted(files()))

    if not WINDOWS:
        had = files()
        fetch('search'); wait(lambda: page_ws('/search'), 10); time.sleep(1.5)
        _, x, y, w, h = host.main_window()
        host.focus(); host.pointer_to(x + w // 3, y + h // 2); host._x('click', '3'); time.sleep(1.2)
        host._x('key', 'v')                                # "Save image as..."
        wait(lambda: files() - had and all(n.endswith('.jpg') for n in files() - had), 10, 0.3)
        new = sorted(files() - had)
        check('"Save image as" on a WebP picture inside a page gives a JPG', len(new) == 1 and picture(new[0])[0] == 'JPEG', new)

    if ui("!!document.querySelector('.downloads-popover')") is not True:
        ui("document.querySelector('[aria-label=\"Downloads\"], [aria-label=\"Show downloads\"], .helm-download').click(); 1"); time.sleep(0.5)
    seen = json.loads(ui("(()=>{const p=document.querySelector('.downloads-popover'),c=p.querySelector('.dl-clear').getBoundingClientRect(),h=p.getBoundingClientRect();p.scrollTop=9999;const d=p.querySelector('.dl-clear').getBoundingClientRect();return JSON.stringify([h.top,c.top,d.top,p.scrollHeight>p.clientHeight])})()"))
    check('a long list of downloads stays in the window, its buttons in reach', seen[0] > 0 and seen[1] == seen[2] > 0 and seen[3], seen)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    ui("(()=>{[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Downloads').click()})(); 1"); time.sleep(0.5)
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'], 1)
    ui("document.querySelector('[role=switch][aria-label=\"Save WebP pictures as JPG\"], [role=switch]').click(); 1"); time.sleep(1)
    fetch('kept.webp')
    wait(lambda: 'kept.webp' in listed(), 10, 0.2); time.sleep(3)
    check('switched off in Settings, a WebP picture stays one', 'kept.webp' in files() and picture('kept.webp')[0] == 'WEBP', sorted(files()))
finally:
    kill(p); srv.shutdown()
    for f in files():
        try: os.remove(os.path.join(dl_dir, f))
        except OSError: pass
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
