"""Both OSes (F2, F3, F4): our own pages stand beside the trail in every mode, at any size. At the end of a
page nothing lies under the Helm, the notch or the trail; the wheel scrolls Settings wherever the pointer
is; the scroll bar is slim, at the far right, shows while scrolling, can be dragged and hides again."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui(f'JSON.stringify({e})'))


def mouse(kind, x, y, **more):
    s = cdp.ws_connect(ui_ws()); cdp.send(s, {"id": 1, "method": "Input.dispatchMouseEvent", "params": {"type": kind, "x": x, "y": y, **more}})
    while cdp.recv(s).get('id') != 1: pass
    s.close()


def choose(**changes):
    ui("(()=>{const s={...window.__uiState.settings,...%s};window.__uiState.settings=s;window.odysseyBridge(JSON.stringify({type:'save-settings',settings:s}));return 1})()" % json.dumps(changes)); time.sleep(.5)


# Everything of the page that can be read or pressed and what of ours covers it, each scroller at its start
# (rail and notch) or its end (rail and Helm): what is scrolled on passes under the notch, as on any page.
UNDER = """(()=>{
  const page=document.querySelector('.page-internal');
  for (const e of [page,...page.querySelectorAll('*')]) if (e.scrollHeight>e.clientHeight+1 && /auto|scroll/.test(getComputedStyle(e).overflowY)) e.scrollTop=%s;
  const bars=['.rail','.notch','.helm'].map(s=>[s,document.querySelector(s)?.getBoundingClientRect()]).filter(b=>b[1]);
  const bad=[]; const P=page.getBoundingClientRect();
  for (const e of page.querySelectorAll('button,input,textarea,select,a,[role=switch],h1,h2,span,div')) {
    if (!e.matches('button,input,textarea,select,a,[role=switch]') && ![...e.childNodes].some(n=>n.nodeType===3&&n.data.trim())) continue;
    const r=e.getBoundingClientRect(); if (r.width<2||r.height<2||getComputedStyle(e).visibility==='hidden') continue;
    if (e.closest('[style*="opacity: 0"]')) continue;
    let top=r.top, bottom=r.bottom; for(let p=e.parentElement;p&&p!==page.parentElement;p=p.parentElement) if(getComputedStyle(p).overflowY!=='visible'){const c=p.getBoundingClientRect();top=Math.max(top,c.top);bottom=Math.min(bottom,c.bottom);}
    if (bottom-top<2) continue;
    const name=(e.textContent||e.ariaLabel||e.placeholder||e.tagName).trim().slice(0,30);
    if (r.right>P.right+1) bad.push(['cut off',name,Math.round(r.right-P.right)]);
    %s
  }
  return [...new Map(bad.map(b=>[b.join(),b])).values()].slice(0,6)})()"""
AT_END = "for (const [s,b] of bars) if (s!=='.notch'&&r.left<b.right-1&&r.right>b.left+1&&top<b.bottom-1&&bottom>b.top+1) bad.push([s,name]);"
AT_TOP = "for (const [s,b] of bars) if (s!=='.helm'&&r.left<b.right-1&&r.right>b.left+1&&top<b.bottom-1&&bottom>b.top+1) bad.push([s,name]);"

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40); time.sleep(3)
    ev(ui_ws(), "import('./shell.js').then(m=>{m.HIDERS.rail.showMs=m.HIDERS.rail.hideAfterMs=300;return 1})", True)
    for size, scale, float_, helm in (((1280, 800), '100%', False, 'Bottom'), ((900, 600), '110%', True, 'Bottom'), ((760, 560), '100%', True, 'Top'), ((1000, 640), '125%', False, 'Bottom left')):
        host.resize(0, 0, *size); choose(uiScale=scale, floatingRail=float_, helmPosition=helm); time.sleep(.6)
        for wide in (False, True):
            for page in ('settings', 'chat', 'history', 'bookmarks', 'downloads', 'notes'):
                bridge({'type': 'open', 'url': 'constellations://' + page})
                wait(lambda: ui('window.__uiState.pageName') == page, 5); time.sleep(.3)
                ui("document.querySelector('%s')?.click(); 1" % ('.rail-collapsed .rail-logo' if wide else '[aria-label="Collapse trail"]')); time.sleep(.45)
                # Floating, it lies over the page for a moment (3 s; shorter here) and then the page is free.
                if float_: wait(lambda: ui("document.getElementById('app').dataset.rail") == 'hidden', 6, .1); time.sleep(.45)
                bad = V(UNDER % (0, AT_TOP)) + V(UNDER % (1e6, AT_END))
                check(f'{size[0]}x{size[1]} at {scale}, {"wide" if wide else "narrow"}{" floating" if float_ else ""} trail, Helm {helm}: {page} is all free', not bad and (float_ or ui("document.querySelector('.page-internal').getBoundingClientRect().left >= document.querySelector('.rail').getBoundingClientRect().right - 1")) is True, bad)

    host.resize(0, 0, 1280, 800); choose(uiScale='100%', floatingRail=False, helmPosition='Bottom')
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(.5)
    ui("document.querySelector('[aria-label=\"Collapse trail\"]')?.click(); 1"); time.sleep(.5)
    top = lambda: ui("document.querySelector('.settings-content').scrollTop")
    for name, x, y in (('the menu', 200, 200), ('the left edge', 70, 600), ('the gap', 330, 500), ('the middle', 600, 400), ('the empty right side', 1150, 300), ('the far right', 1268, 500)):
        ui("document.querySelector('.settings-content').scrollTop = 0; 1")
        mouse('mouseWheel', x, y, deltaX=0, deltaY=240); wait(lambda: top() > 100, 3, .1)
        check(f'the wheel scrolls Settings over {name}', top() > 100, top())
    thumb = "getComputedStyle(document.querySelector('.settings-content')).getPropertyValue('--thumb')"
    alpha = lambda: V(f"(v=>v.includes('/')?parseFloat(v.split('/')[1]):/rgba/.test(v)?parseFloat(v.split(',')[3]):1)({thumb})")
    ui("document.querySelector('.settings-content').scrollTop = 0; 1"); mouse('mouseMoved', 600, 400); mouse('mouseWheel', 600, 400, deltaX=0, deltaY=120); time.sleep(.5)
    shown = alpha(); time.sleep(2); hidden = alpha()
    check('the scroll bar shows while scrolling and hides when all is still', shown > .05 and hidden == 0, (shown, hidden))
    r = V("(e=>[e.getBoundingClientRect().right,innerWidth,e.offsetWidth-e.clientWidth])(document.querySelector('.settings-content'))")
    check('it is slim and at the far right of the window', r[0] >= r[1] - 1 and 0 < r[2] <= 10, r)
    ui("document.querySelector('.settings-content').scrollTop = 0; 1"); time.sleep(.2)
    mouse('mouseMoved', 1274, 90); mouse('mousePressed', 1274, 90, button='left', clickCount=1, buttons=1)
    for y in range(100, 320, 20): mouse('mouseMoved', 1274, y, button='left', buttons=1)
    mouse('mouseReleased', 1274, 300, button='left', clickCount=1); time.sleep(.3)
    check('it can be dragged', top() > 100, top())
    ui("document.querySelector('.settings-content').scrollTop = 0; document.querySelector('.settings-column button').focus(); 1")
    host.capture(os.path.join(ROOT, 'out', 'live', 'own-pages'), 1, 10)
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True); srv.shutdown()
bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
