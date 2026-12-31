"""L-04: checks the Linux half of the harness itself: isolation, window, real pointer, clicks and
keys, a cropped screen picture, and that only our own processes are ended.

It moves the pointer and takes the keyboard focus for a few seconds: don't type while it runs."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for the Linux harness.')

open(os.path.join(site, 'input.html'), 'w').write('''<!doctype html><title>Input</title>
<input id=f style="position:fixed;left:40px;top:40px;width:300px;height:40px">
<script>window.seen={moves:[],keys:[],down:0};
addEventListener('mousemove',e=>seen.moves.push([e.clientX,e.clientY]));
addEventListener('mousedown',()=>seen.down++);
addEventListener('keydown',e=>seen.keys.push((e.ctrlKey?'ctrl+':'')+e.key));</script>''')

# The owner's own browser may be running: its lock is there, and has to stay as it is.
LOCK = os.path.expanduser('~/.local/share/Constellations/running.lock')
def own_lock():
    try: return os.stat(LOCK).st_mtime_ns, open(LOCK).read()
    except OSError: return None
own_before = own_lock()

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/input.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    check('the app starts and answers on the debugging port',
          wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40))
    pw = wait(lambda: page_ws('/input.html'), 15)
    check('the test page is loaded', pw)
    check('profile is inside the throwaway folder', os.path.isfile(os.path.join(prof, 'Constellations', 'running.lock')))
    time.sleep(3)
    wins = host.windows()
    check('main window and page window found', len(wins) >= 2, [w[1:] for w in wins])
    host.focus()
    check('our window has the focus', host.has_focus())

    # the page window is the second largest; aim inside it
    _wid, px, py, pwidth, pheight = wins[1]
    host.pointer_to(px + 300, py + 200); time.sleep(0.2)
    host.pointer_to(px + 320, py + 210); time.sleep(0.8)
    last = ev(pw, 'seen.moves[seen.moves.length-1]||null')
    check('a real pointer move reaches the page at the right place',
          bool(last) and abs(last[0] - 320) <= 2 and abs(last[1] - 210) <= 2, last)

    host.click_at(px + 190, py + 60); time.sleep(0.8)
    check('a real click reaches the page', ev(pw, 'seen.down') == 1 and ev(pw, 'document.activeElement.id') == 'f',
          [ev(pw, 'seen.down'), ev(pw, 'document.activeElement.id')])

    # Sound: into the session's own server, and nothing of ours at the real one.
    ev(pw, "(()=>{const c=new AudioContext(),o=c.createOscillator();o.connect(c.destination);o.start();window.tone=c;return c.resume()})()", True)
    def players(server):
        r = subprocess.run(['pactl', '--format=json', 'list', 'sink-inputs'], env=dict(os.environ, PULSE_SERVER=server), capture_output=True, text=True)
        return [int(i['properties'].get('application.process.id', 0)) for i in json.loads(r.stdout or '[]')] if r.returncode == 0 else None
    here = lambda: [n for n in players(os.environ['PULSE_SERVER']) or [] if n in host.app_pids()]
    check('sound goes to the virtual speaker', wait(here, 10), players(os.environ['PULSE_SERVER']))
    real = players(f'unix:/run/user/{os.getuid()}/pulse/native')
    check('...and nothing of it to the real one', not [n for n in real or [] if n in host.app_pids()], real)
    devices = subprocess.run(['pactl', 'list', 'short', 'sources'], capture_output=True, text=True).stdout.split('\n')
    names = sorted(l.split('\t')[1] for l in devices if l)
    check('no real microphone is in reach', names == ['check-microphone', 'check-speaker.monitor'], names)
    heard = ui("navigator.mediaDevices.getUserMedia({audio: true}).then(s => s.getAudioTracks()[0].label, e => e.name)")
    check("Chromium's own fake microphone is used", 'Fake' in str(heard), heard)
    ev(pw, 'window.tone.close()')

    host.type_text('hello'); time.sleep(0.8)
    check('real typing reaches the page', ev(pw, 'document.getElementById("f").value') == 'hello',
          ev(pw, 'document.getElementById("f").value'))

    prefix = os.path.join(ROOT, 'out', 'live', 'linux-harness')
    host.capture(prefix)
    from PIL import Image
    with Image.open(prefix + '-00.png') as im:
        check('the picture is exactly the main window', im.size == (wins[0][3], wins[0][4]), im.size)

    pids = host.app_pids()
    check('helper processes are seen as ours', len(pids) >= 4, len(pids))
finally:
    kill(p)
    left = host.app_pids()
    check('nothing of ours is left running', not left, left)
    check('the default profile was not touched',
          own_lock() == own_before)
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
