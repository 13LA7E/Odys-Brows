"""Both OSes: "Download the video" (B7): a film in pieces (locked with AES-128, in parts of an MP4 with its own sound), its sizes, a plain
file, other videos of the page, what can't be saved; into Downloads and straight into the private folder; paused, cancelled, tried again.
It needs ffmpeg."""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring()
if not shutil.which('ffmpeg'):
    print('left out: it needs ffmpeg on this computer'); sys.exit(0)
os.environ['CONSTELLATIONS_TEST_AUTH'] = 'allow'
HERE = os.path.dirname(os.path.abspath(__file__)); FILM = os.path.join(HERE, 'film.webm')
shutil.copy(FILM, os.path.join(site, 'film.webm'))
run = lambda *a: subprocess.run(['ffmpeg', '-v', 'error', '-y', *a], check=True)
src = ['-i', FILM, '-f', 'lavfi', '-i', 'sine=frequency=330:sample_rate=44100', '-t', '24']
key = os.path.join(site, 'k.bin'); open(key, 'wb').write(bytes(range(16))); info = os.path.join(tempfile.mkdtemp(prefix='cons-key-'), 'info'); open(info, 'w').write(f'/k.bin\n{key}\n')
for h in (90, 120):
    os.makedirs(os.path.join(site, 'hls', str(h)))
    run(*src, '-map', '0:v', '-map', '1:a', '-vf', f'scale=-2:{h}', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-g', '10', '-c:a', 'aac', '-hls_time', '1', '-hls_list_size', '0', '-hls_key_info_file', info, os.path.join(site, 'hls', str(h), 'l.m3u8'))
open(os.path.join(site, 'hls', 'all.m3u8'), 'w').write('#EXTM3U\n' + ''.join(f'#EXT-X-STREAM-INF:BANDWIDTH={h * 2000},RESOLUTION={h * 4 // 3}x{h}\n{h}/l.m3u8\n' for h in (90, 120)))
for name, how in (('pic', ['-map', '0:v', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-g', '50']), ('snd', ['-map', '1:a', '-c:a', 'aac'])):
    os.makedirs(os.path.join(site, 'mp4', name)); run(*src, *how, '-hls_time', '3', '-hls_list_size', '0', '-hls_segment_type', 'fmp4', os.path.join(site, 'mp4', name, 'l.m3u8'))
open(os.path.join(site, 'mp4', 'all.m3u8'), 'w').write('#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="x",DEFAULT=YES,URI="snd/l.m3u8"\n#EXT-X-STREAM-INF:BANDWIDTH=300000,RESOLUTION=160x120,AUDIO="a"\npic/l.m3u8\n')
open(os.path.join(site, 'ad.m3u8'), 'w').write('#EXTM3U\n#EXTINF:5,\nhls/90/l0.ts\n#EXT-X-ENDLIST\n')
open(os.path.join(site, 'live.m3u8'), 'w').write('#EXTM3U\n#EXTINF:5,\nhls/90/l0.ts\n')
open(os.path.join(site, 'drm.m3u8'), 'w').write('#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI="skd://x"\n#EXTINF:24,\nhls/90/l0.ts\n#EXT-X-ENDLIST\n')
# As a player does: the pieces are fetched by a script, which feeds the <video>.
fed = lambda title, *lists: open(os.path.join(site, title + '.html'), 'w').write(f'<!doctype html><meta charset=utf-8><title>{title}: A night/day</title><video id=v controls muted style="width:100%"></video><video src=/film.webm?ad muted autoplay loop style="width:120px"></video><script>Promise.all({json.dumps(lists)}.map(u=>fetch(u).then(r=>r.text()))).then(()=>fetch("/film.webm?x")).then(r=>r.blob()).then(b=>v.src=URL.createObjectURL(b))</script>')
fed('pieces', '/ad.m3u8', '/hls/all.m3u8'); fed('parts', '/mp4/all.m3u8'); fed('live', '/live.m3u8'); fed('drm', '/drm.m3u8')
open(os.path.join(site, 'plain.html'), 'w').write('<!doctype html><title>Plain</title><video id=v src=/go controls style="width:100%"></video><p><a id=l href=/secret.txt>words</a>')
open(os.path.join(site, 'secret.txt'), 'w').write('secret words'); open(os.path.join(site, 'none.html'), 'w').write('<title>None</title><p>Nothing')
asked, slow = [], [0]
was = H.do_GET
def get(self):
    asked.append((self.path, self.headers.get('Referer'), self.headers.get('Cookie')))
    if self.path == '/go': self.send_response(302); self.send_header('Location', '/film.webm?real'); self.end_headers(); return
    if slow[0] and re.search(r'\.(ts|m4s)$', self.path): time.sleep(slow[0])
    was(self)
H.do_GET = get

prof = tempfile.mkdtemp(prefix='cons-prof-'); dl = downloads_dir(prof); at = lambda n: f'http://127.0.0.1:{SRV}/{n}.html'
open(os.path.join(prof, 'urls.txt'), 'w').write(at('none') + '\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}', '--autoplay-policy=no-user-gesture-required'], prof)
def go(n): bridge({'type': 'open', 'url': at(n)}); wait(lambda: page_ws(n + '.html'), 10); time.sleep(1.5)
def play(n): ev(page_ws(n + '.html'), 'v.muted=false;v.play().then(()=>1)', True); time.sleep(.8)
card = lambda: ui("(()=>{const b=document.querySelector('.films');return b?[...b.querySelectorAll('.deck-title,.deck-note,.deck-none,button')].map(x=>x.getAttribute('aria-label')||x.textContent):null})()")
ready = lambda: wait(lambda: (lambda c: c if c and 'Looking at the page…' not in c else None)(card()), 10, .2) or card()
press = lambda name, where='.films': ui(f"(()=>{{const b=[...document.querySelectorAll('{where} button')].find(x=>(x.getAttribute('aria-label')||x.textContent)==={json.dumps(name)});b?.click();return !!b}})()")
def find(): bridge({'type': 'film-find', 'view': ui('window.__uiState.activeTab')}); return ready()
kept = lambda: {f for f in os.listdir(dl)}
def whole(name, t=30): return wait(lambda: os.path.exists(os.path.join(dl, name)) and os.path.join(dl, name), t, .2)
def good(path, what='codec_name,height'):
    if not path: return 'not there'
    bad = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-f', 'null', '-'], capture_output=True, text=True).stderr
    said = subprocess.run(['ffprobe', '-v', 'error', '-show_entries', f'stream={what}:format=duration', '-of', 'csv=p=0', path], capture_output=True, text=True).stdout.split()
    return bad or said
def clear(): ui("document.querySelector('.films')?.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));1"); time.sleep(.3)
hidden = lambda: [os.path.join(d, n) for d, _, names in os.walk(prof) for n in names if 'private-folder' in d]
def shot(name):
    if os.environ.get('SHOTS'): time.sleep(.5); host.capture(os.path.join(ROOT, 'out', f'film-{name}'))

try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('none.html'), 15)
    c = find(); check('a page without a video says so', c and any('no video' in x for x in c), c); clear(); check('... and Escape closes it', card() is None, card())
    go('pieces'); play('pieces'); ev(page_ws('pieces.html'), "document.cookie='me=1';1")
    ui("(async()=>{(await import('./shell.js')).revealHelm();document.querySelector('.helm-live-name')?.click();return 1})()"); time.sleep(.6)
    check('the card of what plays has the button', press('Download the video', '.deck'), ui("document.querySelector('.deck')?.textContent"))
    c = ready(); check('the sizes of the film that plays, not of the advertisement', c and '120p' in c and '90p' in c and '0:24' in c and 'As it comes' not in c, c); shot('sizes')
    check('... and no address of it reaches our interface', 'm3u8' not in str(ui('JSON.stringify(window.__uiState.films)')), ui('JSON.stringify(window.__uiState.films)'))
    press('Download, 120p'); f = whole('pieces_ A night_day.mp4'); g = good(f)
    check('a locked film in pieces becomes one MP4', isinstance(g, list) and g[:2] == ['h264,120', 'aac'] and abs(float(g[-1]) - 24) < .5, g or os.listdir(dl))
    k = [a for a in asked if a[0].endswith('.ts') and '/120/' in a[0]]; check('the site was asked as the page would', k and all(a[1] and a[1].endswith('/pieces.html') and a[2] == 'me=1' for a in k), k[:2])
    check('its key was fetched once', [a[0] for a in asked].count('/k.bin') == 1); check('nothing else is left', wait(lambda: kept() == {'pieces_ A night_day.mp4'}, 5), kept()); check('the other size was not fetched', not any('/90/' in a[0] and a[0].endswith('.ts') for a in asked))
    go('parts'); play('parts'); c = find(); press('Download, 120p'); g = good(whole('parts_ A night_day.mp4')); check('parts of an MP4 with the sound apart', isinstance(g, list) and g[:2] == ['h264,90', 'aac'] and abs(float(g[-1]) - 24) < .5, (g, c))
    for n, why in (('live', 'live broadcast'), ('drm', 'copy-protected')): go(n); play(n); c = find(); check(f'not to be had, and why: {why}', c and any(why in x for x in c), c); clear()
    go('plain'); play('plain'); c = find(); check('a plain file, after the site sent it on', c and any(x.startswith('Download, The video') for x in c), c); press([x for x in c if x.startswith('Download, ')][0]); f = whole('Plain.webm'); check('... is the same file', f and open(f, 'rb').read() == open(FILM, 'rb').read(), kept())

    if not WINDOWS:
        def menu(what):
            """The last entry of the page's own menu, with a real mouse and keyboard."""
            x, y = ev(page_ws('plain.html'), f"(()=>{{{what}.scrollIntoView();const r={what}.getBoundingClientRect();return [screenX+r.left+12,screenY+r.top+10]}})()"); time.sleep(.3)
            host.focus(); host.pointer_to(x, y); host._x('click', '3'); time.sleep(1); host.key_now('Up'); time.sleep(.2); host.key_now('Return')
        menu('v'); c = ready(); check('the menu of a video has it', c and any('The video that plays' in x for x in c), c); clear()
        menu('l'); check('the menu of a link puts it into the private folder', wait(lambda: 'secret.txt is in the private folder' in str(ui("JSON.stringify(window.__uiState.downloads)")), 15), ui("JSON.stringify(window.__uiState.downloads[0])"))
        for x in hidden(): os.remove(x)

    go('pieces'); play('pieces'); find(); before = kept(); press('Privately, 90p')
    d = wait(lambda: [open(x, 'rb').read() for x in hidden() if x.endswith('.private')], 30); check('straight into the private folder, encrypted', d and not any(b'ftyp' in x or b'night' in x for x in d), len(d or []))
    check('... never in Downloads, and nothing in the clear is left', kept() == before and wait(lambda: all(x.endswith('.private') for x in hidden()), 5), (kept(), hidden()))
    listed = json.dumps([open(os.path.join(a, n), errors='replace').read() for a, _, names in os.walk(prof) for n in names if n.startswith('downloads.json')]); check('... nor in the list on the disk', listed.count('when') == 3 and '/90/' not in listed and 'private\\":true' not in listed and '\\"size\\":0' not in listed, listed[:900])
    check('... which is said', wait(lambda: 'is in the private folder' in str(ui("JSON.stringify(window.__uiState.downloads)")), 5), ui("JSON.stringify(window.__uiState.downloads[0])")); shot('private')
    bridge({'type': 'download-address', 'url': f'http://127.0.0.1:{SRV}/secret.txt', 'private': True}); d = wait(lambda: len([x for x in hidden() if x.endswith('.private')]) == 2, 15); check('any file, by its address', d and 'secret.txt' not in kept() and not any(b'secret words' in open(x, 'rb').read() for x in hidden()), hidden())
    bridge({'type': 'open', 'url': 'constellations://downloads'}); time.sleep(1); press('Private folder', '.downloads-page'); n = wait(lambda: (lambda l: l if len(l) == 2 else None)(ui("[...document.querySelectorAll('.downloads-page .downloads-name')].map(x=>x.textContent)")), 8); check('both are in there under their names', n and set(n) == {'pieces_ A night_day.mp4', 'secret.txt'}, n)

    go('pieces'); play('pieces'); slow[0] = 1; find(); press('Download, 120p'); row = lambda: ui("JSON.stringify(window.__uiState.downloads[0])")
    wait(lambda: '"active":true' in row() and json.loads(row()).get('received', 0) > 0, 10); i = json.loads(row())['id']; bridge({'type': 'download-control', 'id': i, 'action': 'pause'}); check('it can be paused', wait(lambda: json.loads(row()).get('paused'), 6), row()); shot('paused'); slow[0] = 3
    bridge({'type': 'download-control', 'id': i, 'action': 'resume'}); wait(lambda: not json.loads(row()).get('paused'), 5); bridge({'type': 'download-control', 'id': i, 'action': 'cancel'}); check('... and cancelled, which leaves nothing', wait(lambda: json.loads(row()).get('failed'), 8) and wait(lambda: not any('odypart' in x for x in kept()) and len(kept()) == 3, 5), (row(), kept()))
    slow[0] = 0; bridge({'type': 'retry-download', 'id': i}); check('another try fetches the film, not its page', isinstance(good(whole('pieces_ A night_day (1).mp4')), list), kept())
    os.remove(os.path.join(site, 'hls', '90', 'l.m3u8')); find(); press('Download, 90p'); check('what the site no longer gives: it says so', wait(lambda: 'any more' in str(json.loads(row()).get('detail')), 15), row())
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
