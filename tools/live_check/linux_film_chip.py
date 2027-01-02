"""Linux: films are decoded by the graphics chip that draws (E13), and look right. For a laptop with an
NVIDIA chip next to an Intel or AMD one, whose driver decodes VP9 (`vainfo`); elsewhere it proves nothing.
Needs ffmpeg."""
import os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
from scenario import *

if not host._integrated_gpu_env() or not shutil.which('ffmpeg') or 'VP9' not in subprocess.run(['vainfo'], capture_output=True, text=True).stdout:
    sys.exit('Needs two graphics chips, VP9 in vainfo, and ffmpeg')
def film(matrix, tag, size):
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', 'color=c=red:s=%s:r=30:d=8' % size, '-vf', 'scale=out_color_matrix=%s:out_range=tv,format=yuv420p' % matrix, '-colorspace', tag, '-color_primaries', tag, '-color_trc', tag, '-color_range', 'tv', '-c:v', 'libvpx-vp9', '-deadline', 'realtime', '-cpu-used', '8', os.path.join(site, 'red.webm')], check=True)


film('bt709', 'bt709', '1280x720')
open(os.path.join(site, 'red.html'), 'w').write('<title>red</title><video id=v src=red.webm muted autoplay loop></video>')


def decoder(args):
    prof = tempfile.mkdtemp(prefix='cons-prof-')
    open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/red.html\n' % SRV)
    p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt'), *args], prof)
    try:
        wait(lambda: page_ws('red.html'), 30); w = page_ws('red.html'); wait(lambda: ev(w, 'v.currentTime') > 1, 15)
        s = cdp.ws_connect(w); s.settimeout(3); cdp.send(s, {'id': 1, 'method': 'Media.enable', 'params': {}}); said = {}
        try:
            while 'kIsPlatformVideoDecoder' not in said:
                for q in cdp.recv(s).get('params', {}).get('properties', []):
                    said[q['name']] = q['value']
        except OSError:
            pass
        s.close()
        red = ev(w, "(()=>{const c=document.createElement('canvas');c.width=c.height=4;const x=c.getContext('2d');x.drawImage(v,0,0,4,4);return [...x.getImageData(1,1,1,1).data]})()")
        return said.get('kVideoDecoderName'), said.get('kIsPlatformVideoDecoder'), red
    finally:
        kill(p); shutil.rmtree(prof, ignore_errors=True)


got = decoder([])
check('the graphics chip decodes a film', got[1] == 'true', got)
# 253 would be exact. Chromium doesn't tell the chip that a film is HD, so Chrome and Brave show 231. Our engine
# does (tools/engine/film-colours.patch); the stock one, for development and CI, doesn't.
ours = 'h264' in os.environ.get('CONSTELLATIONS_CEF_DIR', '')
right = lambda c: c[0] > (248 if ours else 225) and c[1] < 15 and c[2] < 15
check('... and its picture is right', right(got[2]), got)
film('bt601', 'smpte170m', '640x480')
got = decoder([])
check('an older film (SD) has its own colours too', got[1] == 'true' and got[2][0] > 248 and got[2][1] < 15 and got[2][2] < 15, got)
film('bt709', 'bt709', '1280x720')
got = decoder(['--gpu=dedicated'])
check('drawn by the NVIDIA chip, films play too', got[2][0] > 240 and got[2][1] < 15, got)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
