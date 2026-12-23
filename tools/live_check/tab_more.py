"""Q-02: the tab menu's Reading view, Picture in picture and Forget this site."""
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


def visits():
    ui('window.__uiState.history = null; 1')
    bridge({'type': 'query-history'})
    wait(lambda: V('window.__uiState.history') is not None, 8)
    return json.dumps(V('window.__uiState.history'))


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('/a.html'), 15); time.sleep(2)
    w = go('story.html'); ev(w, SPY)
    menu('Reading view')
    text = ev(w, "window.__layer ? window.__layer.querySelector('.column').innerText : ''")
    check('the article is there: heading, text, second heading', 'The harbour' in text and 'quiet sky' in text and 'Later' in text, text[:80])
    check('the heading is there once', text.count('The harbour') == 1, text[:80])
    check('...without the menu, the form and the footer', not any(x in text for x in ('Menu', 'Foot')) and ev(w, "window.__layer.querySelectorAll('input,script,nav').length") == 0)
    check('a link that runs code is no link; a real one is', ev(w, "[...window.__layer.querySelectorAll('a')].map(a => a.getAttribute('href'))") == [None, base + 'b.html'], ev(w, "[...window.__layer.querySelectorAll('a')].map(a => a.getAttribute('href'))"))
    check('nothing of the page ran again', ev(w, 'window.ran') == 1 and ev(w, "window.__layer.querySelector('p[onclick]')") is None)
    check('it has our look although the page forbids styles', ev(w, "getComputedStyle(window.__layer.querySelector('.layer')).backgroundColor") == 'rgb(10, 12, 15)')
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'reading-view'), 1)
    menu('Reading view')
    check('the same again closes it', ev(w, "!window.__layer.host.isConnected") is True)
    w = go('b.html'); ev(w, SPY); menu('Reading view')
    check('a page with no article says so', 'no article' in ev(w, "window.__layer.querySelector('.column').innerText"))
    ev(w, "window.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape'})); 1")
    check('Esc closes it', ev(w, "!window.__layer.host.isConnected") is True)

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
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
