"""Linux: over a page with a film, the Helm and the floating trail are really drawn on the screen, not only their openings in the
page's window, and the openings close again. Looks at pictures (owner, 2 Jan 2027: black shapes with nothing in them)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image
FILM = os.environ.get('FILM') or os.path.join(os.path.dirname(os.path.abspath(__file__)), 'film.webm')
shutil.copy(FILM, os.path.join(site, 'film' + os.path.splitext(FILM)[1]))
open(os.path.join(site, 'watch.html'), 'w').write('<!doctype html><title>watch</title><style>html,body{margin:0;height:100%%;background:#2a6}video{position:fixed;inset:0;width:100%%;height:100%%;object-fit:cover}</style><video src="film%s" autoplay muted loop></video>' % os.path.splitext(FILM)[1])
open(os.path.join(site, 'plain.html'), 'w').write('<!doctype html><title>plain</title><body style="margin:0;background:#2a6;height:100vh">')
prof = tempfile.mkdtemp(prefix='cons-prof-'); os.makedirs(prof + '/Constellations')
SET = dict(floatingRail=True, theme='Void', startup='New tab', uiScale="110%", helmPosition='Bottom left', glass='Light', trail="Wide", showGuideBar=False); SET.update(json.loads(os.environ.get('SET', '{}')))
json.dump(SET, open(prof + '/Constellations/settings.json', 'w'))
out = os.path.join(host.ROOT, 'out', 'live', 'drawn'); os.makedirs(out, exist_ok=True)
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e)); D = lambda n: ui("document.getElementById('app').dataset.%s" % n)


def shot(name):
    f = os.path.join(out, name + '.png'); _w, x, y, w, h = host.main_window()
    if os.path.exists(f): os.remove(f)
    subprocess.run(['spectacle', '-b', '-n', '-f', '-o', f], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20)
    for _ in range(60):
        try: im = Image.open(f).convert('RGB').crop((x, y, x + w, y + h)); im.save(f); return im
        except Exception: time.sleep(.05)


def part(im, css):
    """(share of the element's place that is lit, share that is the page)"""
    r = V("(()=>{const r=document.querySelector(%s).getBoundingClientRect();return [r.left,r.top,r.right,r.bottom]})()" % json.dumps(css)); k = ui('devicePixelRatio')
    q = im.crop((int(max(0, r[0]) * k) + 12, int(r[1] * k) + 6, int(r[2] * k) - 12, int(r[3] * k) - 6)); n = q.width * q.height
    return sum(c for c, p in q.getcolors(1 << 24) if max(p) > 70 and max(p) - min(p) < 60) / n


p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1.5)
    _w, wx, wy, ww, wh = host.main_window(); k = ui('devicePixelRatio')
    def look(what, rounds=1):
        for i in range(rounds):
            real_cursor(700, 300); wait(lambda: D('rail') == 'hidden' and D('helm') == 'hidden', 9, .1); time.sleep(.6)
            im = shot(f'{what}-{i}-rest'); left = [im.getpixel((c, im.height // 2)) for c in (6, 20, 40, 60)]
            check(f'{what} {i}: nothing is left of the trail', all(max(c) > 40 for c in left), left)
            real_cursor(330, wh / k - 30); time.sleep(.1); real_cursor(330, wh / k - 1); wait(lambda: D('helm') == 'shown', 4, .05); time.sleep(.6)
            lit = part(shot(f'{what}-{i}-helm'), '.helm'); check(f'{what} {i}: the Helm is drawn', lit > .005, round(lit, 4))
            real_cursor(700, 300); time.sleep(.3); real_cursor(1, 400); wait(lambda: D('rail') == 'shown', 4, .05); time.sleep(.6)
            lit = part(shot(f'{what}-{i}-rail'), '.rail'); check(f'{what} {i}: the trail is drawn', lit > .002, round(lit, 4))

    X = lambda *a: subprocess.run(['xdotool', *map(str, a)], capture_output=True, text=True, timeout=10).stdout.strip()
    for name in os.environ.get('PAGES', 'plain,watch').split(','):
        bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/{name}.html'}); wait(lambda: page_ws(f'/{name}.html'), 10, .2); host.focus()
        look(name)
        X('windowminimize', _w); time.sleep(2); print('hidden while minimised:', V('document.hidden'), flush=True)
        X('windowactivate', _w); time.sleep(1.2); print('hidden after it:', V('document.hidden'), flush=True); host.focus(); look(name + ' after being minimised')
        other = subprocess.Popen(['kdialog', '--msgbox', 'another window'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); time.sleep(3); other.terminate(); other.wait(5); time.sleep(.5)
        host.focus(); look(name + ' after another window')
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
