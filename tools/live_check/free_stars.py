"""G5, G6: shortcuts and pinned tabs are free stars. No line joins them to the trail but to what was
really opened from them or they from it; it goes when the last such tab closes. Each has its own place,
can be moved (pointer, Shift and arrows), shows what goes on, and nothing lies on anything with 1, 5 and
20 pins. Pins survive closing, a restart and a session file from before; a private window has its own."""
import glob, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
here = f'http://127.0.0.1:{SRV}/'
for n in range(20):
    open(os.path.join(site, f'p{n}.html'), 'w').write(f'<!doctype html><title>Pin {n}</title>{n}')
prof = tempfile.mkdtemp(prefix='cons-prof-')


def start(args=(), folder=prof):
    p = launch(list(args), folder)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    return p


def mouse(kind, x, y, **more):
    s = cdp.ws_connect(ui_ws()); cdp.send(s, {"id": 1, "method": "Input.dispatchMouseEvent", "params": {"type": kind, "x": x, "y": y, "button": "left", "clickCount": 1, **more}})
    while cdp.recv(s).get('id') != 1: pass
    s.close()


def key(name, mods=0):
    s = cdp.ws_connect(ui_ws())
    for i, kind in enumerate(('rawKeyDown', 'keyUp')):
        cdp.send(s, {"id": i, "method": "Input.dispatchKeyEvent", "params": {"type": kind, "key": name, "code": name, "modifiers": mods, "windowsVirtualKeyCode": {'ArrowLeft': 37, 'ArrowRight': 39}[name]}})
        while cdp.recv(s).get('id') != i: pass
    s.close()


def tabs(): return V("window.__uiState.tabs.map(t=>({id:t.id,name:(t.url||'').split('/').pop(),pinned:!!t.pinned,app:t.app||'',place:t.place??null,parent:t.parent??null,asleep:!!t.sleeping}))")
def tab(name): return next((t for t in tabs() if t['name'] == name), None)
def open_page(name, opener=None):
    old = {t['id'] for t in tabs()}
    bridge({'type': 'open', 'url': here + name, 'opener': opener})
    return wait(lambda: next((t['id'] for t in tabs() if t['id'] not in old and t['name'] == name), None), 8, .1)
def pin(view, on=True):
    bridge({'type': 'pin-tab', 'view': view, 'pinned': on}); wait(lambda: any(t['id'] == view and t['pinned'] == on for t in tabs()), 5, .1); time.sleep(.2)
def lines(): return V("document.querySelectorAll('.free-lines path:not(.line-gone)').length")
def stars(): return V("[...document.querySelectorAll('.free-star')].map(b=>b.getAttribute('aria-label'))")
def star(word): return next((s for s in stars() if word in s), '')
def trail(): return V("[...document.querySelectorAll('.rail > .rail-tab-btn, .rail > .rail-tab-row, .rail-scroll .rail-tab-btn, .rail-scroll .rail-tab-row')].map(b=>b.title)")
def box(word): return V("(b=>{const r=b.getBoundingClientRect();return [r.x,r.y,r.width,r.height]})([...document.querySelectorAll('.free-star')].find(b=>b.getAttribute('aria-label').includes(%s)))" % json.dumps(word))
def wide(on):
    ui("(()=>{const b=document.querySelector(%s);if(b)b.click();return 1})()" % json.dumps('.rail-collapsed .rail-logo' if on else '.rail-collapse-btn')); time.sleep(.7)
def no_overlaps():
    """Stars on stars, on the trail, on the buttons, or out of the trail's width."""
    return V("""(()=>{const box=(b)=>{const r=b.getBoundingClientRect();return [r.left,r.top,r.right,r.bottom,b.getAttribute('aria-label')||b.title||b.className]};
      const sky=document.querySelector('.rail-stars').getBoundingClientRect(),rail=document.querySelector('.rail').getBoundingClientRect();
      const s=[...document.querySelectorAll('.free-star')].map(box),o=[...document.querySelectorAll('.rail > button, .rail-spaces button, .rail-scroll button')].map(box);
      const on=(a,b)=>a[0]<b[2]-.5&&b[0]<a[2]-.5&&a[1]<b[3]-.5&&b[1]<a[3]-.5,bad=[];
      s.forEach((a,i)=>{s.slice(i+1).forEach(b=>on(a,b)&&bad.push([a[4],b[4]]));if(a[0]<rail.left-.5||a[2]>rail.right+.5)bad.push([a[4],'outside']);
        const seen=[a[0],Math.max(a[1],sky.top),a[2],Math.min(a[3],sky.bottom),a[4]];if(seen[3]>seen[1])o.forEach(b=>on(seen,b)&&bad.push([a[4],b[4]]))});
      const spaces=document.querySelector('.rail-spaces');const plus=document.querySelector('.rail-newtab-btn,.rail-newtab-row').getBoundingClientRect();
      if(spaces&&plus.bottom>spaces.getBoundingClientRect().top+.5)bad.push(['new tab','spaces']);return bad})()""")


p = start()
try:
    # Links (G5)
    a = open_page('a.html'); b = open_page('b.html'); pin(b)
    check('a pinned tab is a star of its own, not in the trail', 'Page B' in star('Page B') and not any('Page B' in t for t in trail()), (stars(), trail()))
    check('no line, though it is open', lines() == 0 and 'open now' in star('Page B'), (lines(), star('Page B')))
    c = open_page('c.html', b); time.sleep(.5)
    check('a tab opened from it joins it', lines() == 1 and any('Page C' in t for t in trail()), lines())
    d = open_page('p1.html', b); time.sleep(.5)
    check('two tabs, still one line', lines() == 1, lines())
    host.capture(os.path.join(ROOT, 'out', 'live', 'stars-narrow'), 1, 10)
    bridge({'type': 'close', 'view': c}); time.sleep(.6)
    check('one of them closed: the line stays', lines() == 1, lines())
    bridge({'type': 'close', 'view': d}); gone = wait(lambda: V("document.querySelectorAll('.line-gone').length") == 1, 1, .03); time.sleep(.7)
    check('the last one closed: it fades and is gone', gone is not None and lines() == 0 and V("getComputedStyle(document.querySelector('.line-gone')||document.body).opacity") in ('0', '1'), lines())
    e = open_page('p2.html', a); pin(e)
    check('pinned out of the trail: joined to the tab it came from', lines() == 1, lines())
    bridge({'type': 'close', 'view': a}); time.sleep(.8)
    check('that tab closed: free, and not joined to anything else', lines() == 0 and tab('p2.html')['parent'] is None, tabs())
    pin(e, False)
    check('unpinned it is back in the trail', any('Pin 2' in t for t in trail()) and not star('Pin 2'), (trail(), stars()))
    f = open_page('c.html', b); g = open_page('p3.html', f); bridge({'type': 'close', 'view': f}); time.sleep(.6)
    check('what its tab had opened is not joined to it', lines() == 0 and tab('p3.html')['parent'] is None, tabs())

    # A shortcut and its tab
    bridge({'type': 'open-pinned-site', 'name': 'Calendar'}); time.sleep(1.5)
    check('the tab of a shortcut belongs to its star', 'open now' in star('Calendar') and sum(t['app'] == 'Calendar' for t in tabs()) == 1 and lines() == 0, (stars(), tabs()))
    n = len(tabs()); bridge({'type': 'show', 'view': g}); time.sleep(.4); bridge({'type': 'open-pinned-site', 'name': 'Calendar'}); time.sleep(.8)
    check('chosen again it comes to the front', len(tabs()) == n and 'open now' in star('Calendar'), stars())
    bridge({'type': 'navigate', 'url': here + 'p4.html'}); time.sleep(1)
    check('another address typed there: an ordinary tab', star('Calendar') == 'Calendar' and any('Pin 4' in t for t in trail()), (stars(), trail()))
    bridge({'type': 'open-pinned-site', 'name': 'Mail'}); time.sleep(1.2); m = next(t['id'] for t in tabs() if t['app'] == 'Mail')
    bridge({'type': 'close', 'view': m}); time.sleep(.8)
    check('its tab closed, the shortcut stays', star('Mail') == 'Mail', stars())

    # What a star shows (G6)
    bridge({'type': 'show', 'view': b}); time.sleep(.8); ev(page_ws('b.html'), "const c=new AudioContext(),o=c.createOscillator();o.connect(c.destination);o.start();1", True)
    check('playing', wait(lambda: 'playing' in star('Page B'), 8, .2) is not None, star('Page B'))
    bridge({'type': 'show', 'view': g}); time.sleep(.5); ev(page_ws('b.html'), "document.title='(2) Page B';1")
    check('something new', wait(lambda: 'something new' in star('Page B'), 5, .2) is not None, star('Page B'))
    check('open', ', open' in star('Page B') and 'open now' not in star('Page B'), star('Page B'))
    bridge({'type': 'show', 'view': b}); time.sleep(.5)
    check('looked at, it is not new any more', 'something new' not in star('Page B'), star('Page B'))
    bridge({'type': 'close', 'view': b}); time.sleep(.8)
    check('closed: the pin stays, asleep and silent', 'asleep' in star('Page B') and 'playing' not in star('Page B'), stars())

    # Moving
    wide(True); x, y, w, h = box('Page B'); rects = [box('Mail'), box('Calendar')]
    mouse('mousePressed', x + 16, y + 16)
    for i in range(1, 9): mouse('mouseMoved', x + 16 + (200 - x) * i / 8, y + 16 + 42 * i / 8, buttons=1)
    mouse('mouseReleased', 216, y + 58); time.sleep(.8)
    nx, ny, _, _ = box('Page B'); place = tab('b.html')['place']
    check('pulled to another place it stays there', abs(nx - 200) < 32 and place % 6 in (4, 5), (nx, ny, place))
    check('pulling is not a click, and nothing else moved', 'asleep' in star('Page B') and [box('Mail'), box('Calendar')] == rects, stars())
    ui("[...document.querySelectorAll('.free-star')].find(b=>b.getAttribute('aria-label').includes('Page B')).focus();1"); key('ArrowLeft', 8); time.sleep(.6)
    check('Shift and an arrow key move it, and it keeps the focus', tab('b.html')['place'] == place - 1 and 'Page B' in V("document.activeElement.getAttribute('aria-label')||''"), (tab('b.html')['place'], place))
    ui("document.querySelector('.free-star[aria-label=Mail]').focus();1"); key('ArrowRight', 8); time.sleep(.6)
    check('two shortcuts change places', V("window.__uiState.settings.railPlaces") == {'Mail': 1, 'Calendar': 0}, V("window.__uiState.settings.railPlaces"))

    # 1, 5 and 20 pins
    for count in (1, 5, 20):
        while sum(t['pinned'] for t in tabs()) < count:
            n = sum(t['pinned'] for t in tabs()) - 1; pin(open_page(f'p{n}.html' if n not in (2, 3, 4) else f'p{n}.html?x'))
        for w in (False, True):
            wide(w); bad = no_overlaps()
            check(f'{count} pinned, {"wide" if w else "narrow"}: nothing on anything', not bad and sum('pinned' in s for s in stars()) == count, bad[:4])
            host.capture(os.path.join(ROOT, 'out', 'live', f'stars-{count}-{"wide" if w else "narrow"}'), 1, 10)
    places = {t['name']: t['place'] for t in tabs() if t['pinned']}
    check('every pin has a place of its own', len(set(places.values())) == 20 and None not in places.values(), places)
    bridge({'type': 'close-window'}); end = time.time() + 12
    while time.time() < end and p.poll() is None: time.sleep(.2)
    kill(p)

    # After a restart, and from a session file of an older version
    file = next(iter(glob.glob(os.path.join(prof, '**', 'session.json'), recursive=True)))
    p = start(); again = {t['name']: t['place'] for t in tabs() if t['pinned']}
    check('after a restart: the same pins at the same places, no lines', again == places and lines() == 0, (len(again), lines()))
    check('not loaded yet, they are asleep', 'asleep' in star('Page B'), star('Page B'))
    kill(p); old = json.load(open(file))
    for t in old['tabs']: t.pop('place', None); t.pop('app', None)
    json.dump(old, open(file, 'w')); p = start(); got = [t for t in tabs() if t['pinned']]
    check('pins from an older version are all there, each with a place', len(got) == 20 and len({t['place'] for t in got}) == 20 and not no_overlaps(), got[:3])
    kill(p)

    # A private window
    p = start(['--private'], tempfile.mkdtemp(prefix='cons-priv-')); q = open_page('b.html'); pin(q)
    for w in (False, True):
        wide(w); check(f'private, {"wide" if w else "narrow"}: only its own pin', len(stars()) == 1 and 'Page B' in stars()[0] and not no_overlaps(), (stars(), no_overlaps()))
    host.capture(os.path.join(ROOT, 'out', 'live', 'stars-private'), 1, 10)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
