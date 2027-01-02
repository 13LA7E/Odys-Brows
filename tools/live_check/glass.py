"""Both OSes: glass and springs (B8). The card grows out of the Helm and goes back into it, can be turned round half way, and the hole in the page
follows; the Helm gives way under the mouse; words stay readable; nothing runs when all rests; plain and fading with reduced motion, a saved
battery, or Glass off."""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

HERE = os.path.dirname(os.path.abspath(__file__))
shutil.copy(os.path.join(ROOT, 'android', 'test', 'tone.mp3'), os.path.join(site, 'tone.mp3'))
open(os.path.join(site, 'tunes.html'), 'w').write('''<!doctype html><title>Tunes</title><body style="margin:0;background:linear-gradient(#fff,#ffb 30%,#f66 60%,#fff)"><script>const a=new Audio('/tone.mp3');a.loop=true;
navigator.mediaSession.metadata=new MediaMetadata({title:'A song',artist:'Nobody'})</script><div style="height:3000px;font-size:40px">A bright page</div>''')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/tunes.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}', '--autoplay-policy=no-user-gesture-required'], prof)
def settings(**k): bridge({'type': 'save-settings', 'settings': {**ui('window.__uiState.settings'), **k}}); ui(f"window.__uiState.settings={{...window.__uiState.settings,...{json.dumps(k)}}};1"); ui("import('./shell.js').then(m=>{m.renderShell(document.getElementById('app'),window.__uiState);return 1})"); time.sleep(.4)
show_helm = lambda: ui("(async()=>{(await import('./shell.js')).revealHelm();return 1})()")
# Every frame for `ms`: where the card is, how far its words are there, and the hole that was told.
WATCH = '''((act,ms)=>new Promise(done=>{const out=[],t0=performance.now();const go=()=>{const c=document.querySelector('.deck'),t=performance.now()-t0;
if(c){const r=c.getBoundingClientRect();const hole=(window.__overlayRects?.()||[]).some(h=>Math.abs(h.x-r.left)<1.5&&Math.abs(h.y-r.top)<1.5&&Math.abs(h.height-r.height)<1.5);out.push([Math.round(t),+r.top.toFixed(1),+r.bottom.toFixed(1),+r.width.toFixed(1),hole?1:0,c.style.getPropertyValue('--in')])}else out.push([Math.round(t),null]);
t<ms?requestAnimationFrame(go):done(out)};act();requestAnimationFrame(go)}))'''
OPEN = "()=>document.querySelector('.helm-live-name').click()"
SHUT = "()=>document.querySelector('.deck').dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))"
watch = lambda act, ms=900: ui(f'{WATCH}({act},{ms})')
style = lambda sel, prop: ui(f"(()=>{{const e=document.querySelector('{sel}');return e&&getComputedStyle(e).getPropertyValue('{prop}')}})()")
def shot(name):
    if os.environ.get('SHOTS'): host.capture(os.path.join(ROOT, 'out', f'glass-{name}'))
def light(css):
    c = [float(x) for x in re.findall(r'[\d.]+', css)][:3]; c = [x * 255 for x in c] if css.startswith('color(') else c
    c = [x / 255 for x in c]; return sum(w * (x / 12.92 if x <= .04045 else ((x + .055) / 1.055) ** 2.4) for w, x in zip((.2126, .7152, .0722), c))
def contrast(words, ground): a, b = sorted((light(words), light(ground)), reverse=True); return round((a + .05) / (b + .05), 2)

try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('tunes.html'), 15); time.sleep(1.5)
    ev(page_ws('tunes.html'), 'a.play().then(()=>1)', True); wait(lambda: ui("!!document.querySelector('.helm-live-name')"), 6); time.sleep(4.5)
    if ui("matchMedia('(prefers-reduced-motion: reduce)').matches"): settings(reduceMotion='Off')   # as Windows servers ask for
    show_helm(); time.sleep(.8)
    check('Glass is Light until someone chooses', ui('document.documentElement.dataset.glass') == 'light' and ui('document.documentElement.dataset.springs') == 'on')
    f = watch(OPEN); card = [x for x in f if x[1] is not None]; end = card[-1]
    helm = ui("(()=>{const r=document.querySelector('.helm').getBoundingClientRect();return [r.top,r.bottom,r.width]})()")
    check('the card comes out of the Helm as one shape with it', card[0][2] > helm[0] and card[0][2] - card[0][1] < 60, [card[0], helm])
    check('... swings a little past its place, once', 1 < end[1] - min(x[1] for x in card) < 24, [end, min(x[1] for x in card)])
    check('... and comes to rest above it', abs(end[2] - (helm[0] - 12)) < 1.5 and ui("document.querySelector('.deck').getAttribute('class')").split() == ['deck'], [end, helm, ui("document.querySelector('.deck').className")])
    holes = [x[4] for x in card]; check('the hole in the page goes with it', sum(holes) >= len(holes) * .9, f'{sum(holes)} of {len(holes)}')
    gaps = [b[0] - a[0] for a, b in zip(card, card[1:])]; check('no frame is dropped', sorted(gaps)[len(gaps) * 9 // 10] <= 20, [len(gaps), max(gaps)]); shot('light')
    words = {'title': '.deck-title', 'note': '.deck-note'}; ground = style('.deck', 'background-color')
    c = {k: contrast(style(s, 'color'), ground) for k, s in words.items()}; check('words on it are easy to read', min(c.values()) >= 4.5, c)
    f = watch(SHUT); check('it goes back into the Helm', f[-1][1] is None and [x for x in f if x[1] is not None][-1][2] > helm[0], f[-3:])
    # Turned round half way, from where it was.
    f = watch(f"()=>{{({OPEN})();setTimeout({SHUT},110);setTimeout({OPEN},190)}}", 1200); card = [x for x in f if x[1] is not None]
    jumps = [abs(b[1] - a[1]) / max(1, b[0] - a[0]) for a, b in zip(card, card[1:])]
    check('opened, closed and opened again within a moment: no jump, and it is there', card[-1][1] == end[1] and max(jumps) < (helm[0] - end[1]) / 40 and ui("document.querySelectorAll('.deck').length") == 1, [card[-1], round(max(jumps), 2), helm[0] - end[1]])
    # Nothing goes on when all rests.
    ui("window.__n=0;(()=>{const r=requestAnimationFrame;window.requestAnimationFrame=f=>{window.__n++;return r(f)}})();1"); time.sleep(1.5)
    check('nothing runs when all rests', ui('window.__n') <= 2, ui('window.__n'))
    watch(SHUT)
    ui("document.querySelector('.notch-shields').click();1"); time.sleep(1); check('a card with a look of its own has it back', ui("(()=>{const e=document.querySelector('.shields-popover'),s=getComputedStyle(e);return [s.borderTopLeftRadius,s.transform,e.className]})()") == ['14px', 'none', 'shields-popover'])
    ui("document.querySelector('.notch-shields').click();1"); time.sleep(.6)
    # Under the mouse.
    press = lambda kind, x, buttons: ui(f"(()=>{{const h=document.querySelector('.helm'),r=h.getBoundingClientRect();h.dispatchEvent(new PointerEvent('{kind}',{{bubbles:true,clientX:r.left+{x},clientY:r.top+20,button:0,buttons:{buttons}}}));return 1}})()")
    show_helm(); time.sleep(.5); press('pointerdown', 200, 1); time.sleep(.3); flat = style('.helm', 'scale'); press('pointermove', 320, 1); time.sleep(.35); drawn = style('.helm', 'translate')
    press('pointerup', 320, 0); time.sleep(.9); check('the Helm gives way under the mouse, is drawn along, and goes back', flat.startswith('0.99') and float(drawn.split('px')[0]) > 4 and style('.helm', 'scale') == 'none' and style('.helm', 'translate') == 'none', [flat, drawn, style('.helm', 'scale')])
    # The light under the pointer.
    LIT = '''((steps)=>new Promise(done=>{const h=document.querySelector('.helm'),r=h.getBoundingClientRect(),out=[];const at=(x,o={})=>(o.to||h).dispatchEvent(new PointerEvent(o.kind||'pointermove',{bubbles:true,clientX:r.left+r.width*x,clientY:r.top+20,relatedTarget:o.rel||null}));
const s=getComputedStyle(h,'::before');let t0=performance.now();steps(at);const go=()=>{out.push([+s.getPropertyValue('--light'),parseFloat(s.getPropertyValue('--light-x'))]);performance.now()-t0<700?requestAnimationFrame(go):done(out)};go()}))'''
    lit = lambda steps: ui(f'{LIT}({steps})')
    show_helm(); lit("at=>at(.5,{kind:'pointerout'})"); f = lit("at=>at(.1)"); check('the light comes up where the pointer is', f[0][0] < .2 and f[-1] == [1, 10] and all(abs(x[1] - 10) < .5 for x in f), [f[0], f[-1]])
    f = lit("at=>at(.9)"); way = [x[1] for x in f]; check('... glides after it, without a jump', way[0] < 30 and f[-1] == [1, 90] and max(b - a for a, b in zip(way, way[1:])) < 40 and len(set(way)) > 5, way[:12])
    f = lit("at=>at(.9,{kind:'pointerout'})"); check('... and fades where it is when the pointer leaves', f[-1] == [0, 90] and len({x[0] for x in f}) > 5, [f[0], f[-1]])
    f = lit("at=>at(.1)"); check('... and comes up at the other edge without crossing the bar', all(abs(x[1] - 10) < .5 for x in f) and f[-1][0] == 1, f[:3]); lit("at=>at(.1,{kind:'pointerout'})")
    # Glass: full, off; over our own pages.
    settings(glass='Full'); watch(OPEN); ground = style('.deck', 'background-color'); c = {k: contrast(style(s, 'color'), ground) for k, s in words.items()}; check('Full: still easy to read', min(c.values()) >= 4.5, c); shot('full'); watch(SHUT)
    settings(glass='Off'); show_helm(); check('Off: the plain Helm of the design', style('.helm', 'background-color') == 'rgb(19, 22, 26)' and 'inset' not in style('.helm', 'box-shadow'), style('.helm', 'box-shadow'))
    f = watch(OPEN); check('... and it still swings', len({x[1] for x in f if x[1] is not None}) > 8); shot('off'); watch(SHUT)
    settings(glass='Light', reduceMotion='On'); f = watch(OPEN); card = [x for x in f if x[1] is not None]
    check('reduced motion: it is just there', len({x[1] for x in card}) == 1, sorted({x[1] for x in card})); watch(SHUT); check('... and gone', ui("!document.querySelector('.deck')"))
    settings(reduceMotion='Auto', lowPower=True); check('low power: plain and still', [ui('document.documentElement.dataset.glass'), ui('document.documentElement.dataset.springs')] == ['off', 'off'])
    settings(lowPower=False, glass='Full'); bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(2); show_helm(); time.sleep(.5)
    check('over our own pages it is real frost', 'blur(28px)' in str(ui("getComputedStyle(document.querySelector('.helm'),'::before').backdropFilter")), ui("getComputedStyle(document.querySelector('.helm'),'::before').backdropFilter")); shot('own-page')
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
