"""Q-14: the reading view's text size, light version and reading aloud. The voice is a stand-in
(no sound, and a check machine has none): what is read, in which order, and with which voice."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

words = 'The quiet sky over the harbour changes slowly in winter, and nobody minds. ' * 6
long = ''.join('<p>Part %d. %s</p>' % (i, words) for i in range(1, 13))
open(os.path.join(site, 'story.html'), 'w').write('<!doctype html><html lang="en-GB"><title>Story</title><article><h1>The harbour</h1><ul><li>One<ul><li>Two</li></ul></li></ul><pre>x = 1</pre>%s</article>' % long)
SPY = "(() => { const a = Element.prototype.attachShadow; Element.prototype.attachShadow = function (o) { return (window.__layer = a.call(this, o)); }; })(); 1"
VOICES = """(() => {
  window.said = []; window.now = null; window.cancelled = 0;
  const list = %s;
  Object.defineProperty(window, 'speechSynthesis', { configurable: true, value: {
    getVoices: () => list, cancel() { window.cancelled += 1; window.now = null; },
    speak(u) { window.said.push([u.text, u.voice.name]); window.now = u; } } });
  window.SpeechSynthesisUtterance = function (text) { this.text = text; };
  return 1; })()"""
LIST = json.dumps([{'name': 'Online', 'lang': 'en-GB', 'localService': False}, {'name': 'German', 'lang': 'de-DE', 'localService': True, 'default': True},
                   {'name': 'British', 'lang': 'en_GB', 'localService': True}, {'name': 'American', 'lang': 'en-US', 'localService': True}])
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/story.html\n' % SRV)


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


def reading():
    ui("(() => { const i = window.__uiState.tabs.findIndex(t => t.id === window.__uiState.activeTab);"
       "document.querySelectorAll('.rail-tab-btn')[i].dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, cancelable: true})); return 1 })()")
    time.sleep(0.6)
    ev(ui_ws(), "[...document.querySelectorAll('.tab-menu button')].find(b => b.textContent === 'Reading view').click(); 1", gesture=True)
    time.sleep(1.2)


def mouse(w, steps):
    s = cdp.ws_connect(w)
    for i, (kind, x, y) in enumerate(steps, 1):
        cdp.send(s, {'id': i, 'method': 'Input.dispatchMouseEvent', 'params': {'type': kind, 'x': x, 'y': y, 'button': 'none' if kind == 'mouseMoved' else 'left', 'clickCount': 1}})
        while cdp.recv(s).get('id') != i: pass
    s.close()


def press(w, label):
    """A real click: the buttons take no others. The mouse goes to the top first, which shows them."""
    mouse(w, [('mouseMoved', 600, 30)]); time.sleep(0.4)
    x, y = apart(w, "(() => { const r = [...window.__layer.querySelectorAll('.tools button')].find(b => (b.getAttribute('aria-label') || b.textContent) === %s).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()" % json.dumps(label))
    mouse(w, [('mousePressed', x, y), ('mouseReleased', x, y)])
    time.sleep(0.5)


L = "window.__layer.querySelector('%s')"
css = lambda w, sel, what: apart(w, "getComputedStyle(%s).%s" % (L % sel, what))
aloud = lambda w: apart(w, "[...window.__layer.querySelectorAll('.tools button')].map(b => b.textContent)")

p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); w = wait(lambda: page_ws('/story.html'), 15); time.sleep(2)
    ev(w, SPY); apart(w, SPY); apart(w, VOICES % LIST)
    reading()
    check('it opens dark, at the usual size', css(w, '.layer', 'backgroundColor') == 'rgb(10, 12, 15)' and css(w, '.layer p:not(.from)', 'fontSize') == '18px')
    check('the page has no hand on it', ev(w, 'typeof window.__layer') == 'undefined')
    if not WINDOWS and os.environ.get('SHOTS'): host.capture(os.path.join(os.environ['SHOTS'], 'reading-dark'), 1)
    apart(w, "[...window.__layer.querySelectorAll('.tools button')].forEach(b => b.click()); 1"); time.sleep(0.4)
    check("the page's own clicks do nothing", css(w, '.layer', 'backgroundColor') == 'rgb(10, 12, 15)' and apart(w, 'window.said.length') == 0 and apart(w, 'window.__layer.host.isConnected'))
    apart(w, "window.__layer.querySelector('.layer').scrollTop = 900; 1"); time.sleep(0.5)
    check('scrolling down puts the buttons out of the way of the text', css(w, '.tools', 'opacity') == '0')
    check("the page's own scroll bar is not shown next to ours", apart(w, 'innerWidth === document.documentElement.clientWidth'))
    TOP = "(() => { const e = [...window.__layer.querySelector('.column').children].find(e => e.getBoundingClientRect().bottom > 0); return [e.textContent.slice(0, 9), Math.round(e.getBoundingClientRect().top)]; })()"
    before = apart(w, TOP)
    press(w, 'Larger text'); after = apart(w, TOP)
    check('larger text', css(w, '.layer p:not(.from)', 'fontSize') == '20px', css(w, '.layer p:not(.from)', 'fontSize'))
    check('...and you are still where you were', before[0] == after[0] and abs(before[1] - after[1]) <= 2, [before, after])
    press(w, 'Light')
    check('the light version', css(w, '.layer', 'backgroundColor') == 'rgb(244, 243, 239)' and 'Dark' in aloud(w))
    if not WINDOWS and os.environ.get('SHOTS'): host.capture(os.path.join(os.environ['SHOTS'], 'reading-light'), 1)
    check('the settings know', wait(lambda: V('[window.__uiState.settings.readingSize, window.__uiState.settings.readingLight]') == [2, True], 5), V('[window.__uiState.settings.readingSize, window.__uiState.settings.readingLight]'))

    apart(w, "window.__layer.querySelector('.layer').scrollTop = 0; 1")
    press(w, 'Read aloud')
    check('a voice of this computer, in the language of the page', wait(lambda: apart(w, 'window.said'), 4) == [['The harbour', 'British']], apart(w, 'window.said'))
    check('what is read is marked', apart(w, L % '.now' + '.textContent') == 'The harbour' and 'Stop reading' in aloud(w))
    for _ in range(4): apart(w, 'window.now.onend(); 1')
    said = [t[0][:7] for t in apart(w, 'window.said')]
    check('then the next, a list in its order, no code', said == ['The har', 'One', 'Two', 'Part 1.', 'Part 2.'], said)
    for _ in range(4): apart(w, 'window.now.onend(); 1')
    box = apart(w, "(() => { const r = %s.getBoundingClientRect(); return [r.top, r.bottom, innerHeight]; })()" % (L % '.now'))
    check('the page follows along', 0 <= box[0] < box[2], box)
    press(w, 'Stop reading')
    check('Stop stops it', apart(w, 'window.now') is None and apart(w, L % '.now') is None and 'Read aloud' in aloud(w))
    n = apart(w, 'window.said.length'); press(w, 'Read aloud')
    check('again: from what is on screen', apart(w, 'window.said')[n][0].startswith('Part') and not apart(w, 'window.said')[n][0].startswith('Part 1.'), apart(w, 'window.said')[n][0][:9])
    c = apart(w, 'window.cancelled'); press(w, 'Close')
    check('closing it is quiet too', apart(w, 'window.cancelled') > c and not apart(w, 'window.__layer.host.isConnected'))
    check('...and the page scrolls again', apart(w, "getComputedStyle(document.documentElement).overflow") == 'visible')

    apart(w, VOICES % '[{"name": "Online", "lang": "en-GB", "localService": false}]')
    reading(); press(w, 'Read aloud')
    say = wait(lambda: apart(w, L % '.say' + '.textContent'), 5)
    check('no voice here: it says what to do, and sends nothing to an online one', 'no voice' in (say or '') and apart(w, 'window.said.length') == 0, say)
    apart(w, "for (let i = 0; i < 200; i++) console.debug('__ody_agent__:' + i + ':{\"size\":99,\"light\":\"x\",\"searchEngine\":\"Google\"}'); 1"); time.sleep(1)
    check('a page can put nothing else in the settings', V('[window.__uiState.settings.readingSize, window.__uiState.settings.readingLight, window.__uiState.settings.searchEngine]') == [2, True, 'DuckDuckGo'])
    bridge({'type': 'close-window'}); wait(lambda: p.poll() is not None, 15)
    p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); w = wait(lambda: page_ws('/story.html'), 15); time.sleep(2)
    apart(w, SPY); reading()
    check('after a restart it opens the way you left it', css(w, '.layer', 'backgroundColor') == 'rgb(244, 243, 239)' and css(w, '.layer p:not(.from)', 'fontSize') == '20px')
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
