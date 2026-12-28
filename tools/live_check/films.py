"""Films on the Downloads page: small pictures, playing and winding on, files moved in from elsewhere,
and the private folder: encrypted, played while it is open, closed with the page, given back whole."""
import hashlib, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring()
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
FILM = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'film.webm'), 'rb').read()

prof = tempfile.mkdtemp(prefix='cons-prof-')
dl = downloads_dir(prof)
away = tempfile.mkdtemp(prefix='cons-away-')
chosen = os.path.join(prof, 'chosen.txt')
os.environ['CONSTELLATIONS_TEST_FILES'] = chosen
os.environ['CONSTELLATIONS_TEST_AUTH'] = 'allow'

def put(name, data):
    path = os.path.join(away, name); open(path, 'wb').write(data); return path
def choose(*paths): open(chosen, 'w', encoding='utf-8').write('\n'.join(paths))
def rows(): return V("[...document.querySelectorAll('.downloads-row .downloads-name')].map(n=>n.textContent)")
def row(name, js): return ev(ui_ws(), "(()=>{const r=[...document.querySelectorAll('.downloads-row')].find(r=>r.querySelector('.downloads-name').textContent===%s); return r ? (%s) : null})()" % (json.dumps(name), js), gesture=True)   # as a real click: a film with sound starts only then
def press(name, label): return row(name, "(()=>{const b=[...r.querySelectorAll('button')].find(b=>b.textContent===%s); if(!b) return false; b.click(); return true})()" % json.dumps(label))
def head(label): return ui("(()=>{const b=[...document.querySelectorAll('.downloads-page button')].find(b=>b.textContent===%s); if(!b) return false; b.click(); return true})()" % json.dumps(label))
def said(): return ui("(document.querySelector('.downloads-convert')||{}).textContent||''")
def title(): return ui("(document.querySelector('.downloads-title')||{}).textContent||''")
def film(js): return ui("(()=>{const v=document.querySelector('.media-player video'); return v ? (%s) : null})()" % js)
def pictured(name): return row(name, "r.querySelector('.media-thumb').style.backgroundImage.startsWith('url(\"data:image/webp')")
def runs(): return wait(lambda: film('v.videoWidth===160 && v.currentTime>0.3'), 10, 0.2)
def shut(): ui("document.querySelector('.media-close')?.click(); 1"); time.sleep(0.3)
def folder():
    f = [os.path.join(d, n) for d, _, names in os.walk(prof) for n in names if 'private-folder' in d]
    return [open(p, 'rb').read() for p in f]
def open_page():
    bridge({'type': 'open', 'url': 'constellations://downloads'})
    wait(lambda: ui("!!document.querySelector('.downloads-page')") is True, 10); time.sleep(0.6)

p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    open_page()
    first, notes = put('first film.webm', FILM), put('notes.txt', b'words')
    choose(first, notes)
    head('Add files'); wait(lambda: len(rows()) == 2, 10, 0.2)
    check('files from elsewhere are moved to Downloads', sorted(rows()) == ['first film.webm', 'notes.txt'] and os.listdir(away) == [] and sorted(os.listdir(dl)) == ['first film.webm', 'notes.txt'], (rows(), os.listdir(away), os.listdir(dl)))
    check('... which is said', '2 files moved' in said(), said())
    check('a film has a small picture', bool(wait(lambda: pictured('first film.webm'), 10, 0.2)), row('first film.webm', "r.querySelector('.media-thumb').outerHTML.slice(0,300)"))
    check('... another file its ending', row('notes.txt', "r.querySelector('.media-thumb').textContent") == 'TXT')
    press('first film.webm', 'Play')
    check('it plays right there', bool(runs()), film('[v.currentTime, v.videoWidth, v.error?.message]'))
    film('v.currentTime=20')
    check('... and can be wound on', bool(wait(lambda: film('!v.seeking && v.currentTime>=20 && v.readyState>=2'), 8, 0.2)), film('[v.currentTime, v.seekable.length && v.seekable.end(0)]'))
    before = film('v.currentTime=2,1'); bridge({'type': 'query-downloads'}); time.sleep(1)
    check('... and goes on when the page is drawn again', film('v.currentTime') > 2.2, film('v.currentTime'))
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'] + '-player.png', 1)
    size = lambda: V('[innerWidth, innerHeight]')
    small = size()
    ev(ui_ws(), "document.querySelector('.media-player video').requestFullscreen().then(()=>1)", gesture=True)
    check('full screen takes the whole screen', bool(wait(lambda: size() == V('[screen.width, screen.height]') != small, 6, 0.2)), (small, size(), V('[screen.width, screen.height]')))
    ui("document.exitFullscreen().then(()=>1)")
    check('... and gives it back', bool(wait(lambda: size() == small, 6, 0.2)) and film('!v.paused') is True, size())
    shut()
    check('Close ends it', ui("document.querySelectorAll('.media-player,video').length") == 0)
    answer = ev(ui_ws(), "(async()=>{const u=window.__uiState.downloadList.find(d=>d.play).play; const out=[]; for(const r of ['bytes=0-','bytes=1000-1009','bytes=5-']){const a=await fetch(u,{headers:{Range:r}}); out.push([a.status,a.headers.get('content-range'),(await a.arrayBuffer()).byteLength])} return JSON.stringify(out)})()")
    n = len(FILM)
    check('a part of a file is just that part', json.loads(answer) == [[206, 'bytes 0-%d/%d' % (n - 1, n), n], [206, 'bytes 1000-1009/%d' % n, 10], [206, 'bytes 5-%d/%d' % (n - 1, n), n - 5]], answer)
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'] + '-list.png', 1)

    # H.264: in the engine that the Linux packages carry, not in the stock one.
    choose(put('phone.mp4', open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'film.mp4'), 'rb').read()))
    head('Add files'); wait(lambda: 'phone.mp4' in rows(), 10, 0.2); press('phone.mp4', 'Play')
    other = lambda: ui("(document.querySelector('.media-failed')||{}).textContent||''")
    wait(lambda: other() or film('v.currentTime>0.3'), 10, 0.2)
    check('a film plays, or it is said that this engine can not, and what can', film('v.currentTime>0.3') or 'Open with another program' in other(), other())
    shut(); press('phone.mp4', 'Remove'); time.sleep(0.5); os.remove(os.path.join(dl, 'phone.mp4'))

    press('first film.webm', 'Make private')
    wait(lambda: rows() == ['notes.txt'], 10, 0.2)
    check('a download goes into the private folder and is gone from Downloads', rows() == ['notes.txt'] and os.listdir(dl) == ['notes.txt'], (rows(), os.listdir(dl), said()))
    check('... encrypted, its name too', len(folder()) == 1 and b'first film' not in folder()[0] and FILM[1000:1040] not in folder()[0] and len(folder()[0]) > n, [len(f) for f in folder()])
    head('Private folder'); wait(lambda: title() == 'Private folder', 10, 0.2)
    check('the folder opens and shows it', rows() == ['first film.webm'], (title(), rows(), said()))
    check('... with its picture', bool(wait(lambda: pictured('first film.webm'), 10, 0.2)))
    press('first film.webm', 'Play')
    check('... and plays it', bool(runs()), film('[v.currentTime, v.error?.message]'))
    film('v.currentTime=21')
    check('... from any place', bool(wait(lambda: film('!v.seeking && v.currentTime>=21 && v.readyState>=2'), 8, 0.2)), film('v.currentTime'))
    shut()
    second = put('second.webm', FILM)
    choose(second, os.path.join(away, 'not there.webm'))
    head('Add files'); wait(lambda: len(rows()) == 2 and 'Moving' not in said(), 10, 0.2)
    check('files go straight in, and are gone from where they were', len(rows()) == 2 and not os.path.exists(second) and len(folder()) == 2, (rows(), said()))
    check('... and what did not work is said', '1 file moved' in said() and 'not moved: not there.webm' in said(), said())
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'] + '-private.png', 1)
    secret = V("window.__uiState.privateFolder.items[0].play")
    press('second.webm', 'Move back'); wait(lambda: rows() == ['first film.webm'], 10, 0.2)
    back = os.path.join(dl, 'second.webm')
    check('Move back gives it back, the same to the byte', os.path.exists(back) and hashlib.sha256(open(back, 'rb').read()).digest() == hashlib.sha256(FILM).digest() and len(folder()) == 1, (os.listdir(dl), said()))

    choose(back); head('Add files'); wait(lambda: len(rows()) == 2 and 'Moving' not in said(), 10, 0.2); time.sleep(0.5)
    kept = open(os.path.join(prof, 'Constellations', 'downloads.json')).read()
    check('one of Downloads that goes in leaves the list there too', 'second.webm' not in kept and 'second.webm' not in json.dumps(V('window.__uiState.downloadList')), kept[:300])
    press('second.webm', 'Move back'); wait(lambda: rows() == ['first film.webm'], 10, 0.2)

    bridge({'type': 'open', 'url': 'constellations://history'}); wait(lambda: ui("!document.querySelector('.downloads-page')"), 5, 0.2); time.sleep(0.5)
    status = ev(ui_ws(), "fetch(%s).then(r=>r.status)" % json.dumps(secret))
    check('leaving the page closes the folder: nothing can be read', V("window.__uiState.privateFolder===null") and status == 404, status)
    open_page()
    check('... and Downloads is shown again, with what came back', title() == 'Downloads' and sorted(rows()) == ['notes.txt', 'second.webm'], (title(), rows()))
    head('Private folder'); wait(lambda: title() == 'Private folder', 10, 0.2)
    press('first film.webm', 'Delete')
    check('Delete asks once more', len(folder()) == 1 and press('first film.webm', 'Delete for good?') is True)
    wait(lambda: rows() == [], 5, 0.2)
    check('... and then it is gone', rows() == [] and folder() == [], rows())
    web = os.path.join(site, 'peek.html')
    open(web, 'w').write('<!doctype html><title>peek</title>')
    head('Close the folder'); time.sleep(0.5)
    known = V("window.__uiState.downloadList.find(d=>d.play).play")
    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/peek.html' % SRV})
    pw = wait(lambda: page_ws('peek.html'), 10); time.sleep(1.5)
    got = ev(pw, "Promise.all([fetch(%s).then(r=>'read '+r.status,()=>'no'), new Promise(d=>{const v=document.createElement('video'); v.onloadedmetadata=()=>d('plays'); v.onerror=()=>d('no'); v.src=%s; setTimeout(()=>d('no'),3000)})]).then(JSON.stringify)" % (json.dumps(known), json.dumps(known)))
    check('a website can neither read nor play them', got == '["no","no"]', got)
finally:
    kill(p)

time.sleep(1)
os.environ['CONSTELLATIONS_TEST_AUTH'] = 'deny'
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    open_page(); head('Private folder'); time.sleep(1.5)
    check('who is not verified does not get in', title() == 'Downloads', title())
    press('second.webm', 'Make private'); wait(lambda: 'Not moved' in said(), 5, 0.2)
    check('... and the first file stays where it is until that works', os.path.exists(back) and 'Not moved' in said(), said())
finally:
    kill(p); shutil.rmtree(away, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
