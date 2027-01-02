"""Linux: while the floating trail slides out over a page, nothing of what lies behind the page is seen (owner, 2 Jan 2027).
The page's ground is painted pink and pictures are taken at different moments of the way."""
import sys,os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image
open(os.path.join(site,'dark.html'),'w').write('<!doctype html><title>dark</title><body style="margin:0;background:#16181d;color:#ddd;font:20px serif">'+'<p>words on a page that go on and on for a while</p>'*60)
prof=tempfile.mkdtemp(prefix='cons-prof-'); os.makedirs(prof+'/Constellations'); json.dump(dict(floatingRail=True,theme='Void',startup='New tab'),open(prof+'/Constellations/settings.json','w'))
out=tempfile.mkdtemp(prefix='cons-shot-'); os.makedirs(out,exist_ok=True); p=launch([],prof); D=lambda n: ui("document.getElementById('app').dataset.%s"%n)
SEL=("#app .page-web,#app .page-web:not(:has(.page-site)){background:#f0f!important}")
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'),30); time.sleep(1.5)
    bridge({'type':'open','url':'http://127.0.0.1:%d/dark.html'%SRV}); time.sleep(1.5)
    ev(ui_ws(),"import('./shell.js').then(m=>{m.HIDERS.rail.showMs=m.HIDERS.rail.hideAfterMs=150;return 1})",True)
    ui("(()=>{const e=document.createElement('style');e.textContent=%s;document.head.append(e);return 1})()"%json.dumps(SEL))
    host.focus(); moving=0
    for i in range(18):
        real_cursor(700,300); wait(lambda: D('rail')=='hidden',5,.05); time.sleep(.45)
        f=os.path.join(out,'f%02d.png'%i); _w,x,y,w,h=host.main_window()
        q=subprocess.Popen(['spectacle','-b','-n','-f','-o',f],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); time.sleep(.05+.012*i); real_cursor(1,300); q.wait(20)
        for _ in range(40):
            try: im=Image.open(f).convert('RGB').crop((x,y,x+110,y+h)); break
            except Exception: time.sleep(.05)
        line=[im.getpixel((c,500)) for c in range(110)]; mag=[c for c,v in enumerate(line) if v[0]>200 and v[1]<60 and v[2]>200]; blk=[c for c,v in enumerate(line) if sum(v)<12]
        moving += bool(blk) and blk[-1] < 50
        check('picture %d: nothing from behind the page' % i, not mag, mag and (mag[0], mag[-1]))
    check('the trail was caught on its way', moving >= 2, moving)
finally:
    kill(p); shutil.rmtree(out, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
