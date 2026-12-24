"""Q-29: the Pictures page: open, crop, turn, resize, convert and save pictures; hidden details stay
out; damaged files are refused; an entry of the Downloads page opens in it."""
import base64, io, os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))


def photo(w=1200, h=800, exif=True, turned=0):
    """Four coloured corners, so that a turn can be seen; Exif with a place, a camera and a time."""
    img = Image.new('RGB', (w, h))
    for i, c in enumerate([(220, 30, 30), (30, 200, 30), (30, 30, 220), (230, 220, 40)]):
        img.paste(c, (i % 2 * w // 2, i // 2 * h // 2, (i % 2 + 1) * w // 2, (i // 2 + 1) * h // 2))
    out = io.BytesIO()
    if exif:
        e = Image.Exif()
        e[0x010f], e[0x0110] = 'Maker', 'Camera One'
        if turned: e[0x0112] = turned
        e.get_ifd(0x8769)[0x9003] = '2026:01:02 03:04:05'
        g = e.get_ifd(0x8825)
        g[1], g[2], g[3], g[4] = 'N', (51.0, 30.0, 0.0), 'W', (0.0, 7.0, 0.0)
        img.save(out, 'JPEG', quality=92, exif=e, comment=b'a secret remark')
    else:
        img.save(out, 'JPEG', quality=92)
    return out.getvalue()


def noise(w, h):
    img = Image.frombytes('RGB', (w, h), os.urandom(w * h * 3))
    out = io.BytesIO(); img.save(out, 'PNG'); return out.getvalue()


def moving():
    out = io.BytesIO()
    Image.new('RGB', (40, 30), 'red').save(out, 'WEBP', save_all=True, append_images=[Image.new('RGB', (40, 30), 'blue')], duration=100)
    return out.getvalue()


def drop(*files):
    """Drops files on the page, as if from a folder."""
    js = 'const d=new DataTransfer();'
    for name, kind, data in files:
        js += 'd.items.add(new File([Uint8Array.from(atob(%s),c=>c.charCodeAt(0))],%s,{type:%s}));' % (json.dumps(base64.b64encode(data).decode()), json.dumps(name), json.dumps(kind))
    ui('(()=>{%s document.querySelector(".pictures-page").parentElement.dispatchEvent(new DragEvent("drop",{dataTransfer:d,bubbles:true,cancelable:true}));return 1})()' % js)


def press(label):
    return ui('(()=>{const b=[...document.querySelectorAll(".pictures-page button")].find(b=>b.textContent===%s&&!b.disabled);if(!b)return 0;b.click();return 1})()' % json.dumps(label))


text = lambda s: ui('(document.querySelector(%s)||{}).innerText||""' % json.dumps(s))
ready = lambda: wait(lambda: ', was ' in text('.pictures-result'), 10, 0.1)


def saved(button='Save'):
    """Presses Save and gives back the new file's path."""
    press(button)
    line = wait(lambda: text('.pictures-saved'), 15, 0.1)
    path = V('window.__uiState.downloadList ? window.__uiState.downloadList[0].path : ""')
    return line, path


def field(name, value):
    ui('(()=>{const i=document.querySelector(".pictures-%s");i.value=%s;i.dispatchEvent(new Event("change"));return 1})()' % (name, json.dumps(str(value))))


def host_shot(name):
    """With PICTURES_SHOT=<folder>: a picture of our interface, to look at."""
    folder = os.environ.get('PICTURES_SHOT')
    if not folder: return
    s = cdp.ws_connect(ui_ws())
    cdp.send(s, {'id': 1, 'method': 'Page.captureScreenshot', 'params': {'format': 'png'}})
    while True:
        m = cdp.recv(s)
        if m.get('id') == 1: break
    s.close()
    open(os.path.join(folder, name + '.png'), 'wb').write(base64.b64decode(m['result']['data']))


def near(a, b): return all(abs(x - y) < 40 for x, y in zip(a, b))


RED, GREEN, BLUE, YELLOW = (220, 30, 30), (30, 200, 30), (30, 30, 220), (230, 220, 40)


def corners(path):
    i = Image.open(path).convert('RGB')
    w, h = i.size
    return [i.getpixel(p) for p in ((w // 8, h // 8), (w * 7 // 8, h // 8), (w // 8, h * 7 // 8), (w * 7 // 8, h * 7 // 8))]


open(os.path.join(site, 'shot.webp'), 'wb').write((lambda o: (Image.new('RGB', (300, 200), 'red').save(o, 'WEBP'), o.getvalue())[1])(io.BytesIO()))
plain_headers = H.end_headers
def end_headers(self):
    if self.path.endswith('.webp'): self.send_header('Content-Disposition', 'attachment')
    plain_headers(self)
H.end_headers = end_headers

prof = tempfile.mkdtemp(prefix='cons-prof-')
made = []
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1)
    bridge({'type': 'open', 'url': 'constellations://pictures'})
    check('the page opens and asks for a picture', bool(wait(lambda: 'Drop pictures here' in text('.pictures-drop'), 10, 0.2)))
    drop(('broken.jpg', 'image/jpeg', b'\xff\xd8 not a picture'), ('a.heic', 'image/heic', b'x' * 50))
    check('damaged and unknown files are refused in words', bool(wait(lambda: 'broken.jpg is not a picture' in text('.pictures-notes') and 'HEIC' in text('.pictures-notes'), 8, 0.1)), text('.pictures-notes'))

    original = photo()
    drop(('holiday.jpg', 'image/jpeg', original))
    ready()
    check('it says what is hidden in the file', 'where it was taken, the camera (Camera One) and when' in text('.pictures-hidden'), text('.pictures-hidden'))
    host_shot('one')
    line, path = saved(); made.append(path)
    data = open(path, 'rb').read()
    check('saved unchanged, the picture is the same to the last pixel', Image.open(path).tobytes() == Image.open(io.BytesIO(original)).tobytes(), line)
    check('without place, camera, time or remark', not Image.open(path).getexif() and b'Camera One' not in data and b'secret' not in data and len(data) < len(original), len(data))

    press('Turn right'); ready()
    _, path = saved(); made.append(path)
    i = Image.open(path)
    check('turned right', i.size == (800, 1200) and all(map(near, corners(path), (BLUE, RED, YELLOW, GREEN))), (i.size, corners(path)))
    press('Mirror'); ready(); press('Turn right'); ready()
    _, path = saved(); made.append(path)
    # worked out by hand: right turn B R / Y G, mirror R B / G Y, right turn G R / Y B
    check('mirrored, then turned right again', all(map(near, corners(path), (GREEN, RED, YELLOW, BLUE))), corners(path))
    press('Undo'); press('Undo'); press('Undo'); ready()
    check('undo goes back to the start', '1200 × 800' in text('.pictures-about') and not press('Undo'))

    press('Crop')
    press('1:1')
    box = V('(()=>{const f=document.querySelector(".pictures-crop"),r=f.getBoundingClientRect();return [r.x,r.y,r.width,r.height]})()')
    # pull the lower right corner to the middle of the frame, with real pointer events
    s = cdp.ws_connect(ui_ws())
    def mouse(n, kind, x, y, buttons):
        cdp.send(s, {'id': n, 'method': 'Input.dispatchMouseEvent', 'params': {'type': kind, 'x': x, 'y': y, 'button': 'left', 'buttons': buttons, 'clickCount': 1}})
        while cdp.recv(s).get('id') != n: pass
    x, y, w, h = box
    mouse(1, 'mousePressed', x + w, y + h, 1); mouse(2, 'mouseMoved', x + w * .7, y + h * .7, 1); mouse(3, 'mouseMoved', x + w / 2, y + h / 2, 1); mouse(4, 'mouseReleased', x + w / 2, y + h / 2, 0)
    s.close()
    got = text('.pictures-cropsize')
    side = [int(n) for n in got.split(' × ')] if ' × ' in got else [0, 1]
    check('the crop frame follows the pointer and keeps its shape', abs(side[0] - 400) < 12 and side[0] == side[1], got)
    host_shot('crop')
    ui('(()=>{const b=[...document.querySelectorAll(".pictures-action")].find(b=>b.textContent==="Crop");b.click();return 1})()'); ready()
    field('width', 200); ready()
    press('PNG'); ready()
    _, path = saved(); made.append(path)
    i = Image.open(path)
    check('cropped, resized and saved as PNG', i.format == 'PNG' and i.size == (200, 200), (i.format, i.size))
    press('Close')

    drop(('turned.jpg', 'image/jpeg', photo(turned=6)))
    ready()
    check('a photo taken upright stands upright', '800 × 1200' in text('.pictures-about'), text('.pictures-about'))
    _, path = saved(); made.append(path)
    check('also once saved', Image.open(path).size == (800, 1200) and all(map(near, corners(path), (BLUE, RED, YELLOW, GREEN))), Image.open(path).size)
    press('Close')

    see_through = io.BytesIO(); Image.new('RGBA', (300, 200), (0, 0, 0, 0)).save(see_through, 'PNG')
    drop(('logo.png', 'image/png', see_through.getvalue()), ('noise.png', 'image/png', noise(1500, 1100)), ('moves.webp', 'image/webp', moving()),
         ('drawing.svg', 'image/svg+xml', b'<svg xmlns="http://www.w3.org/2000/svg" width="80" height="60"><rect width="80" height="60" fill="lime"/></svg>'))
    ready()
    check('several pictures at once', V('document.querySelectorAll(".pictures-strip button").length') == 4, text('.pictures-notes'))
    press('JPG'); ready()
    press('500 KB'); ready()
    before = V('window.__uiState.downloadList.length')
    press('Save all 4')
    check('all are saved', bool(wait(lambda: 'Saved 4 pictures' in text('.pictures-saved'), 40, 0.2)), text('.pictures-notes'))
    paths = [d['path'] for d in V('window.__uiState.downloadList')][:4][::-1]; made += paths
    imgs = [Image.open(q) for q in paths]
    for i in imgs: i.load()
    check('as JPG, each under the limit', all(i.format == 'JPEG' for i in imgs) and all(os.path.getsize(q) <= 500000 for q in paths), [os.path.getsize(q) for q in paths])
    check('see-through parts become white', near(imgs[0].getpixel((10, 10)), (255, 255, 255)), imgs[0].getpixel((10, 10)))
    check('the first picture of a moving one, and a drawing', near(imgs[2].getpixel((5, 5)), (254, 0, 0)) and near(imgs[3].getpixel((5, 5)), (0, 255, 0)))

    bridge({'type': 'open', 'url': f'http://localhost:{SRV}/shot.webp'}); time.sleep(1.5)
    bridge({'type': 'open', 'url': 'constellations://downloads'}); time.sleep(1)
    row = wait(lambda: V('[...document.querySelectorAll(".downloads-row")].filter(r=>r.innerText.includes("shot.jpg")).map(r=>[...r.querySelectorAll("button")].map(b=>b.textContent))'), 8, 0.3)
    check('a downloaded picture offers Edit', bool(row) and 'Edit' in row[0], row)
    ui('(()=>{const r=[...document.querySelectorAll(".downloads-row")].find(r=>r.innerText.includes("shot.jpg"));[...r.querySelectorAll("button")].find(b=>b.textContent==="Edit").click();return 1})()')
    check('and opens on the page', bool(wait(lambda: 'shot.jpg · 300 × 200' in text('.pictures-about'), 10, 0.2)), text('.pictures-page')[:200])
    check('beside the ones already there', V('document.querySelectorAll(".pictures-strip button").length') == 5)
    host_shot('list')
finally:
    kill(p)
    for f in made:
        try: os.path.dirname(f or '') and os.remove(f)
        except OSError: pass                    # Windows: this script itself may still have it open
    shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
