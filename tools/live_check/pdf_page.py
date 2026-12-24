"""Q-30: the PDF page: put files together, reorder, turn, delete, split; highlight, write, draw, sign, fill in a
form; damaged, locked and long files. What is saved is read by another program (Poppler) where there is one:
all of it on Linux, on Windows the words only (Git brings pdftotext).
PDF_PART=pages, marks or edit runs one part. PDF_SHOT=<folder>: pictures of the page, to look at."""
import base64, os, re, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
import pdf_files as F
from PIL import Image

PART = os.environ.get('PDF_PART', '')
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
text = lambda s: ui('(document.querySelector(%s)||{}).innerText||""' % json.dumps(s))
GIT = r'C:\Program Files\Git\mingw64\bin\pdftotext.exe'
READER = shutil.which('pdftotext') or (GIT if WINDOWS and os.path.exists(GIT) else None)
DRAWS = shutil.which('pdftoppm')


def drop(*files):
    """Drops files on the page, as if from a folder."""
    js = 'const d=new DataTransfer();'
    for name, data in files:
        js += 'd.items.add(new File([Uint8Array.from(atob(%s),c=>c.charCodeAt(0))],%s,{type:"application/pdf"}));' % (json.dumps(base64.b64encode(data).decode()), json.dumps(name))
    ui('(()=>{%s document.querySelector(".pdf-page").dispatchEvent(new DragEvent("drop",{dataTransfer:d,bubbles:true,cancelable:true}));return 1})()' % js)


def press(label, within='.pdf-page'):
    return ui('(()=>{const b=[...document.querySelectorAll(%s+" button")].find(b=>(b.textContent===%s||b.getAttribute("aria-label")===%s)&&!b.disabled);if(!b)return 0;b.click();return 1})()' % (json.dumps(within), json.dumps(label), json.dumps(label)))


def shot(name):
    folder = os.environ.get('PDF_SHOT')
    if not folder: return
    time.sleep(0.3)
    s = cdp.ws_connect(ui_ws())
    cdp.send(s, {'id': 1, 'method': 'Page.captureScreenshot', 'params': {'format': 'png'}})
    while True:
        m = cdp.recv(s)
        if m.get('id') == 1: break
    s.close()
    open(os.path.join(folder, name + '.png'), 'wb').write(base64.b64decode(m['result']['data']))


def events(*list_):
    """Real mouse and keyboard events, one after the other."""
    s = cdp.ws_connect(ui_ws())
    for n, (method, params) in enumerate(list_, 1):
        cdp.send(s, {'id': n, 'method': 'Input.' + method, 'params': params})
        while cdp.recv(s).get('id') != n: pass
    s.close()


def drag(*points, mods=0):
    m = lambda kind, p, b, c=1: ('dispatchMouseEvent', {'type': kind, 'x': p[0], 'y': p[1], 'button': 'left', 'buttons': b, 'clickCount': c, 'modifiers': mods})
    events(m('mouseMoved', points[0], 0, 0), m('mousePressed', points[0], 1), *[m('mouseMoved', p, 1) for p in points[1:]], m('mouseReleased', points[-1], 0))


def key(name, code, mods=0):
    events(('dispatchKeyEvent', {'type': 'rawKeyDown', 'key': name, 'windowsVirtualKeyCode': code, 'modifiers': mods}), ('dispatchKeyEvent', {'type': 'keyUp', 'key': name, 'windowsVirtualKeyCode': code, 'modifiers': mods}))


def typed(t): events(('insertText', {'text': t}))
def rect(s, n=0): return V('(()=>{const e=document.querySelectorAll(%s)[%d];e.scrollIntoView({block:"nearest"});const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]})()' % (json.dumps(s), n))
def middle(s, n=0): x, y, w, h = rect(s, n); return x + w / 2, y + h / 2
def cells(): return V('[...document.querySelectorAll(".pdf-cell")].map(c=>c.dataset.key)')
def quiet(): return bool(wait(lambda: V('!/Opening|Saving/.test((document.querySelector(".pdf-notes")||{}).innerText||"")'), 60, 0.1))
def pages(n): return bool(wait(lambda: re.search(r'· %d pages?$' % n, text('.pdf-about').split('\n')[0]), 20, 0.1))


def saved(button='Save'):
    """Presses a button that saves and gives back the paths of the new files."""
    before = V('(window.__uiState.downloadList||[]).length')
    press(button)
    line = wait(lambda: text('.pdf-saved') or text('.pdf-problem'), 60, 0.1) or ''
    n = int((re.search(r'Saved (\d+) files', line) or [0, 1])[1])
    wait(lambda: V('(window.__uiState.downloadList||[]).length') >= before + n, 5, 0.1)
    paths = [d['path'] for d in V('window.__uiState.downloadList')][:n][::-1]
    made.extend(paths)
    return paths


def run(*c): return subprocess.run(c, capture_output=True, text=True, encoding='utf-8', errors='replace')
def said(path, *more):
    """Which page says what: ['Alpha 1', ...], in the order of the file."""
    if not READER: return None
    return [' '.join(m) for p in run(READER, '-enc', 'UTF-8', *more, path, '-').stdout.split('\f')[:-1] for m in [re.search(r'(\w+) page (\d+)', p)] if m for m in [m.groups()]]
def turns(path): return [int(n) for n in re.findall(r'rot:\s+(\d+)', run('pdfinfo', '-f', '1', '-l', '999', path).stdout)] if DRAWS else None
def says(got, want): return got is None or got == want


def look(path, page=1):
    """The page as Poppler draws it, 100 dots to the inch."""
    if not DRAWS: return None
    out = os.path.join(prof, 'page')
    run('pdftoppm', '-r', '100', '-f', str(page), '-l', str(page), '-singlefile', '-png', path, out)
    return Image.open(out + '.png').convert('RGB')


def share(img, box, near):
    """How much of a box (in page points from the top left) has about this colour."""
    if img is None: return 1
    part = img.crop([round(v * 100 / 72) for v in box])
    px = list(part.get_flattened_data() if hasattr(part, 'get_flattened_data') else part.getdata())
    return sum(all(abs(a - b) < 45 for a, b in zip(p, near)) for p in px) / len(px)


BLACK, WHITE, YELLOW, RED, BLUE = (0, 0, 0), (255, 255, 255), (255, 225, 90), (195, 38, 31), (28, 73, 184)
made = []
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(site, 'paper.pdf'), 'wb').write(F.pages('Paper', 2))
plain_headers = H.end_headers
def end_headers(self):
    if self.path.endswith('.pdf'): self.send_header('Content-Disposition', 'attachment')
    plain_headers(self)
H.end_headers = end_headers


def part_pages():
    drop(('broken.pdf', b'%PDF-1.4\nnot really'), ('note.pdf', b'hello'))
    check('damaged files are refused in words', bool(wait(lambda: 'broken.pdf is damaged' in text('.pdf-notes') and 'note.pdf is damaged' in text('.pdf-notes'), 15, 0.1)), text('.pdf-notes'))
    f = V('(()=>{const f=document.querySelector("iframe.pdf-engine");return [f.getAttribute("sandbox"),f.contentDocument===null,f.srcdoc.includes("default-src \'none\'")]})()')
    check('the files are read in a sealed frame', f == ['allow-scripts', True, True], f)

    drop(('Alpha.pdf', F.pages('Alpha', 4)), ('Beta.pdf', F.pages('Beta', 2)))
    check('two files make one', pages(6) and 'Alpha.pdf + Beta.pdf' in text('.pdf-about'), text('.pdf-about'))
    drawn = wait(lambda: V('[...document.querySelectorAll(".pdf-cell canvas")].every(c=>c.width>50&&c.getContext("2d").getImageData(3,3,1,1).data[0]<60&&c.getContext("2d").getImageData(c.width-3,3,1,1).data[0]>200)'), 10, 0.1)
    check('every page shows as a small picture', bool(drawn))
    shot('pdf-pages')
    paths = saved()
    check('saved together, in order', says(said(paths[0]), ['Alpha 1', 'Alpha 2', 'Alpha 3', 'Alpha 4', 'Beta 1', 'Beta 2']) and os.path.basename(paths[0]).startswith('Alpha'), (paths, said(paths[0])))

    first = cells()
    a, b = middle('.pdf-cell', 5), rect('.pdf-cell', 1)
    drag(a, (a[0] - 20, a[1]), (b[0] + 30, b[1] + 60), (b[0] + 20, b[1] + 60)); time.sleep(0.3)
    check('a page is dragged to another place', cells() == [first[0], first[5], *first[1:5]], cells())
    press('Turn right'); time.sleep(0.2)
    drag(middle('.pdf-cell', 5)); time.sleep(0.2)               # a click chooses it
    drag(middle('.pdf-cell', 4), mods=2); time.sleep(0.2)       # and with Ctrl the one before too
    check('several pages are chosen', '2 chosen' in text('.pdf-chosen'), text('.pdf-chosen'))
    press('Turn left'); time.sleep(0.2); press('Move forward'); time.sleep(0.2)
    drag(middle('.pdf-cell', 0)); time.sleep(0.2); press('Delete')
    check('a page is deleted', pages(5))
    paths = saved()
    order, angle = said(paths[0]), turns(paths[0])
    check('moved, turned and deleted in the new file', says(order, ['Beta 2', 'Alpha 2', 'Alpha 4', 'Beta 1', 'Alpha 3']) and says(angle, [90, 0, 270, 270, 0]), (order, angle))
    img = look(paths[0], 1)
    check('turned right: the black corner is at the right', share(img, (782, 0, 842, 60), BLACK) > .9 and (img is None or img.width > img.height), img and img.size)
    for _ in range(5): press('Undo'); time.sleep(0.05)
    check('undo goes back to the start', cells() == first and not press('Undo'), cells())

    drag(middle('.pdf-cell', 1)); time.sleep(0.2); drag(middle('.pdf-cell', 2), mods=8); time.sleep(0.2)
    paths = saved('Save as one file')
    check('chosen pages become a file of their own', says(said(paths[0]), ['Alpha 2', 'Alpha 3']) and 'Alpha pages 2-3' in paths[0], (paths, said(paths[0])))
    paths = saved('Save one by one')
    check('or one file each', len(paths) == 2 and says([said(p) for p in paths] if READER else None, [['Alpha 2'], ['Alpha 3']]), paths)
    ui('document.querySelectorAll(".pdf-cell")[0].focus()')
    key('ArrowRight', 39, 2); time.sleep(0.2); key('Enter', 13); time.sleep(0.3)
    check('the keyboard moves a page and opens it', '2 of 6' in text('.pdf-which'), text('.pdf-which'))
    press('Pages'); time.sleep(0.2)
    check('and it is the first one of before', cells()[:2] == [first[1], first[0]], cells())
    press('Close')

    drop(('Secret.pdf', F.pages('Secret', 3, 'open me')))
    check('a locked file asks for its password', bool(wait(lambda: 'Secret.pdf is locked' in text('.pdf-lock'), 10, 0.1)))
    def password(p):
        ui('(()=>{const f=document.querySelector(".pdf-lock");f.querySelector("input").value=%s;f.requestSubmit();return 1})()' % json.dumps(p))
    password('wrong')
    check('a wrong one is told', bool(wait(lambda: 'not the password' in text('.pdf-lock'), 10, 0.1)), text('.pdf-lock'))
    password('open me')
    check('the right one opens it, and the lock is told', pages(3) and 'keeps the password' in text('.pdf-warning'), text('.pdf-about'))
    drag(middle('.pdf-cell', 0)); time.sleep(0.2); press('Turn right'); press('Move back'); time.sleep(0.2)
    paths = saved()
    if READER: check('what is saved needs the same password', said(paths[0]) == [] and says(said(paths[0], '-upw', 'open me'), ['Secret 2', 'Secret 1', 'Secret 3']), (said(paths[0]), said(paths[0], '-upw', 'open me')))
    press('Close')

    t = time.time()
    drop(('Long.pdf', F.pages('Long', 500)))
    ok = pages(500); took = time.time() - t
    check('500 pages open', ok and took < 10, '%.1f s' % took)
    wait(lambda: V('[...document.querySelectorAll(".pdf-cell canvas")].filter(c=>c.width>50).length') > 10, 10, 0.1)
    n = V('[...document.querySelectorAll(".pdf-cell canvas")].filter(c=>c.width>50).length')
    ui('document.querySelectorAll(".pdf-cell")[499].scrollIntoView();1')
    late = wait(lambda: V('document.querySelectorAll(".pdf-cell canvas")[499].width') > 50, 10, 0.1)
    time.sleep(0.3)
    left = V('[...document.querySelectorAll(".pdf-cell canvas")].map((c,i)=>c.width>50?i:-1).filter(i=>i>=0)')
    check('only pages near the window are drawn', 10 < n < 200 and bool(late) and min(left) > 250 and len(left) < 200, (n, len(left)))
    drag(middle('.pdf-cell', 498)); time.sleep(0.2); press('Delete'); pages(499)
    t = time.time(); paths = saved(); took = time.time() - t
    got = said(paths[0])
    check('and are saved without the one deleted', says(got, ['Long %d' % i for i in range(1, 501) if i != 499]) and took < 20, '%.1f s' % took)
    press('Close')


def part_edit():
    bridge({'type': 'open', 'url': f'http://localhost:{SRV}/paper.pdf'}); time.sleep(1.5)
    bridge({'type': 'open', 'url': 'constellations://downloads'}); time.sleep(0.8)
    row = 'JSON.stringify([...document.querySelectorAll(".downloads-row")].filter(r=>/paper/.test(r.innerText)).map(r=>[...r.querySelectorAll("button")].map(b=>b.textContent)))'
    got = wait(lambda: json.loads(ui(row) or '[]'), 8, 0.3)
    check('a downloaded PDF offers Edit', bool(got) and 'Edit' in got[0], got)
    ui('(()=>{const r=[...document.querySelectorAll(".downloads-row")].find(r=>/paper/.test(r.innerText));[...r.querySelectorAll("button")].find(b=>b.textContent==="Edit").click();return 1})()')
    check('and opens on the page', pages(2) and 'paper' in text('.pdf-about'), text('.pdf-page')[:200])
    paths = saved()
    press('To Word')
    check('To Word goes on with it on the Downloads page', bool(wait(lambda: text('.downloads-convert'), 10, 0.1)), text('.downloads-page')[:200])


def part_marks():
    drop(('Alpha.pdf', F.pages('Alpha', 2)))
    pages(2); press('One page')
    ready = lambda: wait(lambda: V('(document.querySelector(".pdf-sheet")||{}).width||0') > 100, 10, 0.1)
    ready()
    def on(x, y):
        """A place of the page, in points from its top left, as a place in the window."""
        X, Y, w, h = V('(()=>{const r=document.querySelector(".pdf-page-box").getBoundingClientRect();return [r.x,r.y,r.width,r.height]})()')
        wide = 842 if w > h else 595
        return X + x * w / wide, Y + y * w / wide
    ui('document.querySelector(".pdf-stage").scrollIntoView();document.querySelector(".pdf-page").parentElement.scrollBy(0,-20);1')
    def tool(name, colour=None):
        press(name, '.work-segments')
        if colour: press(colour, '.pdf-colours')
        time.sleep(0.2); ready()
    tool('Highlight')
    drag(on(74, 115), on(100, 116), on(140, 155), on(200, 156))       # from the heading into the second line
    tool('Text', 'red')
    drag(on(300, 250)); time.sleep(0.2); typed('Größe 5 €\nsecond line'); time.sleep(0.1)
    drag(on(500, 700)); time.sleep(0.3)                               # a click elsewhere ends it
    tool('Draw', 'blue')
    drag(on(100, 400), on(150, 350), on(200, 400), on(250, 350))
    tool('Sign')
    check('signing asks for a signature first', bool(wait(lambda: V('!!document.querySelector(".pdf-pad canvas")'), 5, 0.1)))
    ui('document.querySelector(".pdf-pad").scrollIntoView({block:"center"});1')
    x, y, w, h = rect('.pdf-pad canvas')
    drag((x + 60, y + 120), (x + 120, y + 40), (x + 180, y + 120), (x + 240, y + 40), (x + 300, y + 120))
    shot('pdf-sign')
    press('Use it'); time.sleep(0.3); ready()
    ui('document.querySelector(".pdf-stage").scrollIntoView();document.querySelector(".pdf-page").parentElement.scrollBy(0,-20);1')
    drag(on(400, 420)); time.sleep(0.3); ready()
    check('the signature is placed and held', V('!!document.querySelector(".pdf-grip")'))
    shot('pdf-one-page')
    paths = saved()
    img = look(paths[0])
    if img:
        check('another program shows the highlight, on both lines and not beyond', share(img, (75, 104, 205, 108), YELLOW) > .6 and share(img, (75, 152, 180, 154), YELLOW) > .5 and share(img, (300, 146, 350, 162), YELLOW) == 0,
              (share(img, (75, 104, 205, 108), YELLOW), share(img, (75, 152, 180, 154), YELLOW)))
        check('the text, in red', share(img, (300, 240, 380, 285), RED) > .03, share(img, (300, 240, 380, 285), RED))
        check('the drawing, in blue', share(img, (95, 345, 255, 405), BLUE) > .02 and share(img, (165, 365, 185, 385), BLUE) > .05, (share(img, (95, 345, 255, 405), BLUE), share(img, (165, 365, 185, 385), BLUE)))
        check('and the signature', share(img, (315, 385, 485, 455), BLUE) + share(img, (315, 385, 485, 455), BLACK) > .02)
    if READER:
        words = run(READER, '-enc', 'UTF-8', paths[0], '-').stdout
        check('the text is real text', 'Größe 5 €' in words and 'second line' in words, words[:200])
    # what it looks like here and there is the same place
    here = V('(()=>{const c=document.querySelector(".pdf-sheet"),k=c.width/595,x=c.getContext("2d").getImageData(300*k,235*k,120*k,60*k),o=[1e9,1e9,0,0];for(let j=0;j<x.height;j++)for(let i=0;i<x.width;i++){const p=(j*x.width+i)*4;if(x.data[p]>150&&x.data[p+1]<110){o[0]=Math.min(o[0],i);o[1]=Math.min(o[1],j);o[2]=Math.max(o[2],i);o[3]=Math.max(o[3],j)}}return o.map(v=>v/k)})()')
    if img:
        a = img.crop([round(v * 100 / 72) for v in (300, 235, 420, 295)])
        pts = [(i, j) for j in range(a.height) for i in range(a.width) if a.getpixel((i, j))[0] > 150 and a.getpixel((i, j))[1] < 110]
        there = [min(p[0] for p in pts) * .72, min(p[1] for p in pts) * .72, max(p[0] for p in pts) * .72, max(p[1] for p in pts) * .72]
        check('text stands where it was put, to about a point', all(abs(p - q) < 2 for p, q in zip(here, there)), (here, there))

    drag(on(400, 420), on(420, 520), on(430, 560)); time.sleep(0.3)
    x, y, w, h = rect('.pdf-held')
    check('the signature is moved', abs(y + h / 2 - on(0, 560)[1]) < 12, (y + h / 2, on(0, 560)))
    gx, gy = middle('.pdf-grip')
    drag((gx, gy), (gx - 30, gy - 10), (gx - w / 2, gy - h / 2)); time.sleep(0.3)
    check('and made smaller', abs(rect('.pdf-held')[2] - w / 2) < 12, (w, rect('.pdf-held')[2]))
    key('Delete', 46); time.sleep(0.3)
    check('and deleted', not V('!!document.querySelector(".pdf-held")'))
    press('Undo'); time.sleep(0.2)

    # a page that was turned: what is written then stands upright on it
    press('Next'); time.sleep(0.4); press('Turn'); time.sleep(0.5); ready()
    tool('Text', 'red')
    ui('document.querySelector(".pdf-stage").scrollIntoView();document.querySelector(".pdf-page").parentElement.scrollBy(0,-20);1')
    drag(on(200, 300)); time.sleep(0.2); typed('HHHHHHHH'); drag(on(600, 400)); time.sleep(0.3)
    drag(on(200, 400)); time.sleep(0.2); typed('漢字 שלום 🌟'); drag(on(600, 400)); time.sleep(0.3)
    paths = saved()
    img = look(paths[0], 2)
    if img:
        check('text on a turned page stands upright', img.size[0] > img.size[1] and share(img, (200, 288, 270, 306), RED) > .06 and share(img, (200, 315, 214, 370), RED) < .01, (img.size, share(img, (200, 288, 270, 306), RED)))
        check('letters the plain font lacks are there too', share(img, (200, 388, 290, 408), RED) > .05, share(img, (200, 388, 290, 408), RED))
    press('Close')

    drop(('form.pdf', F.form()))
    pages(1); press('One page'); ready()
    names = wait(lambda: V('[...document.querySelectorAll(".pdf-field")].map(f=>f.dataset.name)'), 5, 0.1)
    check('the fields of a form are there', names == ['name', 'name', 'agree', 'size', 'size', 'colour'], names)
    drag(middle('.pdf-field', 0)); typed('Zoë Example')
    check('a field in two places shows it twice', V('document.querySelectorAll(".pdf-field")[1].value') == 'Zoë Example')
    drag(middle('.pdf-field', 2)); drag(middle('.pdf-field', 4))
    ui('(()=>{const s=document.querySelectorAll(".pdf-field")[5];s.value="Blue";s.dispatchEvent(new Event("change"));return 1})()'); time.sleep(0.2)
    shot('pdf-form')
    paths = saved()
    if READER:
        words = run(READER, '-enc', 'UTF-8', paths[0], '-').stdout
        check('another program reads what was filled in', words.count('Zoë Example') == 2 and 'Blue' in words and 'Red' not in words, words)
    img = look(paths[0])
    if img: check('the tick and the second choice are set, the first is not', share(img, (78, 208, 86, 216), BLACK) > .8 and share(img, (126, 248, 134, 256), BLACK) > .8 and share(img, (78, 248, 86, 256), BLACK) < .1)
    check('and it is still there after saving', V('document.querySelectorAll(".pdf-field")[0].value') == 'Zoë Example' and V('document.querySelectorAll(".pdf-field")[2].checked') is True)


p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1)
    bridge({'type': 'open', 'url': 'constellations://pdf'})
    check('the page opens and asks for a file', bool(wait(lambda: 'Drop PDF files here' in text('.pdf-drop'), 10, 0.2)))
    for name, part in (('pages', part_pages), ('marks', part_marks), ('edit', part_edit)):
        if PART in ('', name): part(); press('Close'); time.sleep(0.3)
finally:
    kill(p)
    for f in made:
        try: os.remove(f)
        except OSError: pass                    # Windows: still open somewhere
    shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
