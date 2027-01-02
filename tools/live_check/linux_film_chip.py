"""Linux: films are decoded by the graphics chip that draws (E13), and look right. For a laptop with an
NVIDIA chip next to an Intel or AMD one, whose driver decodes VP9 (`vainfo`); elsewhere it proves nothing.
Needs ffmpeg."""
import os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
from scenario import *

if not host._integrated_gpu_env() or not shutil.which('ffmpeg') or 'VP9' not in subprocess.run(['vainfo'], capture_output=True, text=True).stdout:
    sys.exit('Needs two graphics chips, VP9 in vainfo, and ffmpeg')
subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', 'color=c=red:s=1280x720:r=30:d=8', '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv', '-c:v', 'libvpx-vp9', '-deadline', 'realtime', '-cpu-used', '8', os.path.join(site, 'red.webm')], check=True)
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
# 253 would be exact. Chromium converts every HD film with the older standard here (native_pixmap_egl_binding.cc), so do Chrome and Brave.
check('... and its picture is right', got[2][0] > 225 and got[2][1] < 15 and got[2][2] < 15, got)
got = decoder(['--gpu=dedicated'])
check('drawn by the NVIDIA chip, films play too', got[2][0] > 240 and got[2][1] < 15, got)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
