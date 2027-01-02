"""Q-02, Q-06: the tab menu's Reading view, Picture in picture, Save as picture and Forget this
site; the address bar after opening Settings from a fresh tab."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

words = 'The quiet sky over the harbour changes slowly in winter, and nobody minds. ' * 6
open(os.path.join(site, 'story.html'), 'w').write('''<!doctype html><meta http-equiv="Content-Security-Policy" content="style-src 'self'; script-src 'self' 'unsafe-inline'">
<title>Story</title><nav>Menu Menu</nav><article><h1>The harbour</h1><p onclick="window.hit=1">%s</p><h2>Later</h2><p>%s <a href="javascript:window.hit=2">bad</a> <a href="/b.html">good</a></p>
<script>window.ran=(window.ran||0)+1</script><form><input value=secret></form></article><footer>Foot</footer>''' % (words, words))
open(os.path.join(site, 'keep.html'), 'w').write('<!doctype html><title>Keep</title><script>window.first = [document.cookie, localStorage.getItem("k")].join("|");'
    'if (location.search === "?set") { document.cookie = "c=1; max-age=9999"; localStorage.setItem("k", "v"); }</script>keep')
video = shutil.which('ffmpeg')
if video:
    subprocess.run([video, '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc=size=320x180:rate=15:duration=20', '-c:v', 'libvpx', '-b:v', '200k', os.path.join(site, 'v.webm')], check=True)
    open(os.path.join(site, 'film.html'), 'w').write('<!doctype html><title>Film</title><video id=v src=/v.webm muted autoplay loop></video>')

# The reading layer is closed to the page; the page's own copy of attachShadow shows it to the check.
SPY = "(() => { const a = Element.prototype.attachShadow; Element.prototype.attachShadow = function (o) { return (window.__layer = a.call(this, o)); }; })(); 1"
base = 'http://127.0.0.1:%d/' % SRV
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(base + 'a.html\n')
names = lambda: V('window.__uiState.tabs.map(t => t.url)')


def menu(label, times=1):
    ui("(() => { const i = window.__uiState.tabs.findIndex(t => t.id === window.__uiState.activeTab);"
       "document.querySelectorAll('.rail-tab-btn')[i].dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, cancelable: true})); return 1 })()")
    time.sleep(0.6)
    said = []
    for _ in range(times):
        said.append(ev(ui_ws(), "(() => { const b = [...document.querySelectorAll('.tab-menu button')].find(b => %s.includes(b.textContent)); b.click(); return b.textContent; })()" % json.dumps([label, 'Sign out and forget?']), gesture=True))
        time.sleep(0.4)
    time.sleep(1)
    return said


def go(page):
    bridge({'type': 'navigate', 'url': base + page}); w = wait(lambda: page_ws('/' + page), 12); time.sleep(1.2)
    return w


def apart(w, js):
    """In the world of our own scripts: the page's world sees nothing of the reading view."""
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


def visits():
    ui('window.__uiState.history = null; 1')
    bridge({'type': 'query-history'})
    wait(lambda: V('window.__uiState.history') is not None, 8)
    return json.dumps(V('window.__uiState.history'))


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('/a.html'), 15); time.sleep(2)
    w = go('story.html'); apart(w, SPY)
    menu('Reading view')
    text = apart(w, "window.__layer ? window.__layer.querySelector('.column').innerText : ''")
    check('the article is there: heading, text, second heading', 'The harbour' in text and 'quiet sky' in text and 'Later' in text, text[:80])
    check('the heading is there once', text.count('The harbour') == 1, text[:80])
    check('...without the menu, the form and the footer', not any(x in text for x in ('Menu', 'Foot')) and apart(w, "window.__layer.querySelectorAll('input,script,nav').length") == 0)
    check('a link that runs code is no link; a real one is', apart(w, "[...window.__layer.querySelectorAll('a')].map(a => a.getAttribute('href'))") == [None, base + 'b.html'], apart(w, "[...window.__layer.querySelectorAll('a')].map(a => a.getAttribute('href'))"))
    check('nothing of the page ran again', ev(w, 'window.ran') == 1 and apart(w, "window.__layer.querySelector('p[onclick]')") is None)
    check('it has our look although the page forbids styles', apart(w, "getComputedStyle(window.__layer.querySelector('.layer')).backgroundColor") == 'rgb(10, 12, 15)')
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'reading-view'), 1)
    menu('Reading view')
    check('the same again closes it', apart(w, "!window.__layer.host.isConnected") is True)
    w = go('b.html'); apart(w, SPY); menu('Reading view')
    check('a page with no article says so', 'no article' in apart(w, "window.__layer.querySelector('.column').innerText"))
    ev(w, "window.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape'})); 1")
    check('Esc closes it', apart(w, "!window.__layer.host.isConnected") is True)

    # Save as picture: the whole page at its own size, and a page too long for one picture.
    from PIL import Image
    folder = downloads_dir(prof)
    for name, tall in (('Tall page', 5000), ('Endless page', 20000)):
        open(os.path.join(site, 'tall.html'), 'w').write('<!doctype html><title>%s</title><body style="margin:0;background:#fff"><div style="height:%dpx"></div><script>document.body.style.background="linear-gradient(#fff 90%%,#00f 90%%)"</script>' % (name, tall))
        w = go('tall.html?%d' % tall); wide = ev(w, 'innerWidth * 1')
        menu('Save as picture')
        file = os.path.join(folder, name + '.jpg')
        wait(lambda: os.path.isfile(file) and os.path.getsize(file) > 0, 15); time.sleep(0.8)
        pic = Image.open(file).convert('RGB') if os.path.isfile(file) else None
        card = V("window.__uiState.downloads[0]")
        if tall == 5000:
            check('the whole page is in the picture, at its own size', pic and pic.height >= 5000 and pic.width >= wide - 20 and pic.getpixel((50, pic.height - 20))[2] > 200 and pic.getpixel((50, pic.height - 20))[0] < 60, pic and pic.size)
            check('...and it is shown like a download', card['done'] and card['name'] == 'Tall page.jpg' and card['path'] == file, card)
            if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'save-picture'), 1)
        else:
            check('a page too long for one says so', pic and pic.height == 16000 and 'first part' in card['detail'], [pic and pic.size, card['detail']])
        if WINDOWS and pic: os.remove(file)

    if video:
        w = go('film.html'); time.sleep(1.5)
        menu('Picture in picture'); time.sleep(1)
        check('the video is in a small window of its own', ev(w, 'document.pictureInPictureElement === v') is True, ev(w, 'String(document.pictureInPictureElement)'))
        check('...which is not a tab', len(names()) == 1, names())
        if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'picture-in-picture'), 1)
        menu('Picture in picture')
        check('the same again brings it back', ev(w, 'document.pictureInPictureElement === null') is True)

    go('keep.html?set'); w = go('keep.html')
    check('(a site keeps a cookie and storage)', ev(w, 'window.first') == 'c=1|v', ev(w, 'window.first'))
    left = visits()
    check('(its visits are in the history)', 'story.html' in left and 'b.html' in left, left[:300])
    said = menu('Forget this site')
    check('one click only asks', said == ['Sign out and forget?'] and ev(w, 'document.cookie') == 'c=1', said)
    ui("document.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})); 1"); time.sleep(0.5)
    menu('Forget this site', 2); time.sleep(2.5)
    w = page_ws('/keep.html')
    check('two clicks: cookie and storage are gone and the page is loaded anew', ev(w, 'window.first') == '|', ev(w, 'window.first'))
    left = visits()
    check('its visits are gone too', 'story.html' not in left and 'b.html' not in left, left[:300])
    ui("window.odysseyBridge(JSON.stringify({type: 'run-command', id: 'newTab'})); 1"); time.sleep(1.5)
    check('(a new tab: the address bar has the keyboard)', ui("document.activeElement.className") == 'helm-input')
    bridge({'type': 'run-command', 'id': 'settings'}); time.sleep(1.5)
    check('Settings from there: the address bar says so', 'settings' in ui("document.querySelector('.helm-address').innerText"), ui("document.querySelector('.helm-address').innerText"))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
