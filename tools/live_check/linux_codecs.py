"""Linux: the engine we build plays H.264 and AAC (tools/engine). The stock engine of the development
build cannot, so run it with ours: CONSTELLATIONS_CEF_DIR=<unpacked folder> python3 tools/live_check/linux_codecs.py
Needs ffmpeg, which makes the film."""
import os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if 'h264' not in os.environ.get('CONSTELLATIONS_CEF_DIR', '') or not shutil.which('ffmpeg'):
    sys.exit('Needs our own engine (CONSTELLATIONS_CEF_DIR) and ffmpeg')
subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc=s=320x180:r=25:d=3', '-f', 'lavfi', '-i', 'sine=f=440:d=3',
                '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-movflags', '+faststart', os.path.join(site, 'codecs.mp4')], check=True)
open(os.path.join(site, 'codecs.html'), 'w').write('<title>codecs</title><video id=v src=codecs.mp4 muted></video>')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/codecs.html\n' % SRV)
p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: page_ws('codecs.html'), 30)
    w = page_ws('codecs.html')
    check('streams of both are said to work', ev(w, "MediaSource.isTypeSupported('video/mp4; codecs=\"avc1.640028,mp4a.40.2\"')") is True)
    ev(w, "v.play(); 1")
    wait(lambda: ev(w, 'v.ended'), 15)
    got = ev(w, "({end: v.ended, wide: v.videoWidth, frames: v.getVideoPlaybackQuality().totalVideoFrames, sound: v.webkitAudioDecodedByteCount, bad: v.error && v.error.message})")
    check('a film in H.264 plays to its end', got['end'] and got['wide'] == 320 and got['frames'] > 50, got)
    check('its sound in AAC is decoded', got['sound'] > 1000, got)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
