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
open(os.path.join(site, 'zq81name.txt'), 'w').write('zq81words')
open(os.path.join(prof, 'urls.txt'), 'w').write(at('none') + '\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
hidden = lambda: [os.path.join(d, n) for d, _, names in os.walk(prof) for n in names if 'private-folder' in d]
def where():
    out=[]
    for d,_,names in os.walk(prof):
        for n in names:
            x=os.path.join(d,n)
            try: b=open(x,'rb').read()
            except OSError: continue
            for m in (b'zq81name',b'zq81words', 'zq81name'.encode('utf-16le')):
                if m in b: out.append((os.path.relpath(x,prof),m))
    return out
try:
    wait(lambda: page_ws('none.html'), 20); time.sleep(2)
    bridge({'type': 'download-address', 'url': f'http://127.0.0.1:{SRV}/zq81name.txt', 'private': True}); d = wait(lambda: len([x for x in hidden() if x.endswith('.private')]) == 1, 15); print('kept', d)
    time.sleep(8); print('OPEN', where())
    bridge({'type': 'close-window'}); p.wait(timeout=30); time.sleep(1); print('CLOSED', where())
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
