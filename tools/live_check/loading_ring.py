"""Both OSes: a light runs around the address bar while a page loads and closes the circle when it is there
(Q-54). Switching spaces: big buttons, the trail comes in from the new space's side (Q-55)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
HOLD = [True]


class Slow(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        end = time.time() + 30
        if self.path == '/part.js':
            while HOLD[0] and time.time() < end: time.sleep(0.05)
        body = b'1' if self.path == '/part.js' else b'<!doctype html><title>Slow</title><body style="background:#fff">page<script src=/part.js></script>'
        try:
            self.send_response(200); self.send_header('Content-Type', 'text/javascript' if self.path == '/part.js' else 'text/html')
            self.send_header('Cache-Control', 'no-store'); self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body)
        except OSError: pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Slow); server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
SLOW = f'http://127.0.0.1:{server.server_address[1]}/slow.html'
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
RING = ("(()=>{const h=document.querySelector('.helm'),s=h?.querySelector('.helm-load'),r=s?.firstChild;if(!r)return null;const c=getComputedStyle(r);"
        "return {on:h.classList.contains('is-loading'),end:h.classList.contains('load-done'),seen:+getComputedStyle(s).opacity,at:parseFloat(c.strokeDashoffset),"
        "dash:c.strokeDasharray,runs:s.getAnimations({subtree:true}).filter(a=>a.playState==='running').length}})()")
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    # The Windows test machine asks for reduced motion.
    s = V('window.__uiState.settings'); s['reduceMotion'] = 'Off'
    bridge({'type': 'save-settings', 'settings': s}); bridge({'type': 'load-settings'}); time.sleep(1)
    r = V(RING)
    check('no light, and nothing moving, when no page loads', r and not r['on'] and r['seen'] == 0 and r['runs'] == 0, r)
    ui("window.ends=0;new MutationObserver(l=>{for(const m of l)if(!/load-done/.test(m.oldValue)&&/load-done/.test(m.target.className))ends++}).observe(document.querySelector('#app'),{subtree:true,attributes:true,attributeFilter:['class'],attributeOldValue:true}); 1")
    view = V('window.__uiState.activeTab')
    bridge({'type': 'navigate', 'view': view, 'url': SLOW}); time.sleep(1.2)
    seen = [(time.sleep(0.13), V(RING))[1] for _ in range(4)]
    check('it runs around the bar while the page loads', all(s['on'] and s['seen'] == 1 for s in seen) and len({s['at'] for s in seen}) == 4, seen)
    size = V("(()=>{const h=document.querySelector('.helm').getBoundingClientRect(),r=document.querySelector('.helm-load rect').getBoundingClientRect();return [h.width-r.width,h.height-r.height]})()")
    check('all the way around it', all(0 < d <= 6 for d in size), size)
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'loading-ring'), 1)
    HOLD[0] = False
    check('the circle closes when the page is there', bool(wait(lambda: V('ends') == 1, 5, 0.05)), V('ends'))
    time.sleep(1.2); r = V(RING)
    check('then the light is gone and nothing runs', not r['on'] and not r['end'] and r['seen'] == 0 and r['runs'] == 0, r)
    bridge({'type': 'back', 'view': view})
    check('going back shows it too', bool(wait(lambda: V('ends') == 2, 5, 0.05)), V('ends'))
    s = V('window.__uiState.settings'); s['reduceMotion'] = 'On'
    bridge({'type': 'save-settings', 'settings': s}); bridge({'type': 'load-settings'}); time.sleep(1); HOLD[0] = True
    bridge({'type': 'navigate', 'view': view, 'url': SLOW}); time.sleep(1.2); r = V(RING)
    check('with reduced motion it stands still', r['on'] and r['runs'] == 0 and 0.4 < r['seen'] < 0.8, r)
    HOLD[0] = False; time.sleep(1); s['reduceMotion'] = 'Off'
    bridge({'type': 'save-settings', 'settings': s}); bridge({'type': 'load-settings'}); time.sleep(1)

    BOXES = "[...document.querySelectorAll('.space-btn')].map(b=>(r=>[r.x,r.y,r.width,r.height])(b.getBoundingClientRect()))"
    for rail, least in (('collapsed', (40, 30)), ('expanded', (32, 32))):
        ui(f"window.__uiState.rail='{rail}'; 1"); bridge({'type': 'load-settings'}); time.sleep(1)
        boxes = V(BOXES)
        check(f'{rail}: three big buttons, not on top of each other', len(boxes) == 3 and all(b[2] >= least[0] and b[3] >= least[1] for b in boxes)
              and all(a[1] + a[3] <= b[1] + .5 or a[0] + a[2] <= b[0] + .5 for a, b in zip(boxes, boxes[1:])), boxes)
        # A real press near the edge of the button, far from the dot.
        x, y, w, h = boxes[1] if V('window.__uiState.activeSpace') != 1 else boxes[0]
        goal = 1 if V('window.__uiState.activeSpace') != 1 else 0
        ui("window.came=[];(function f(){const r=document.querySelector('.rail');if(r?.classList.contains('space-in'))came.push([r.style.getPropertyValue('--from'),+getComputedStyle(document.querySelector('.rail-newtab-btn,.rail-newtab-row')).opacity]);if(came.length<200&&!window.enough)requestAnimationFrame(f)})(); 1")
        s_ = cdp.ws_connect(ui_ws())
        for i, kind in enumerate(('mousePressed', 'mouseReleased'), 1):
            cdp.send(s_, {'id': i, 'method': 'Input.dispatchMouseEvent', 'params': {'type': kind, 'x': x + w - 4, 'y': y + 4, 'button': 'left', 'clickCount': 1}})
            while cdp.recv(s_).get('id') != i: pass
        s_.close(); time.sleep(1.2)
        came = V('came'); ui('window.enough=1; 1'); time.sleep(0.1); ui('window.enough=0; 1')
        check(f'{rail}: a press at its edge switches', V('window.__uiState.activeSpace') == goal, V('window.__uiState.activeSpace'))
        check(f'{rail}: the trail fades in from that side', len(came) > 2 and came[0][0] == ('18px' if goal else '-18px') and came[0][1] < 0.9 and came[-1][1] > 0.8, came[:3] + came[-2:])
        if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'spaces-' + rail), 1)
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
