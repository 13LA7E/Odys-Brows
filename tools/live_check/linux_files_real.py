"""Phase S together: the browser and the real star-index, with 200,000 files of its own. Files made, renamed
and deleted while you type, the service stopped and started, and the time from the key to the rows on screen.

    STAR_INDEX_BUILD=~/Projects/firmament/target/release python3 tools/live_check/linux_files_real.py
"""
import os, subprocess, sys
BUILD = os.path.expanduser(os.environ.get('STAR_INDEX_BUILD', '~/Projects/firmament/target/release'))
if 'TOGETHER' not in os.environ:
    if not os.path.exists(os.path.join(BUILD, 'star-indexd')): sys.exit('STAR_INDEX_BUILD: no star-indexd there')
    # A space of its own: the service is root there, the browser an ordinary user, the files are in memory.
    os.environ.update(TOGETHER='1', BUILD=BUILD, XDG_RUNTIME_DIR='/mnt/run', TMPDIR='/mnt/tmp')
    os.execvp('unshare', ['unshare', '--user', '--map-root-user', '--map-auto', '--mount', '--pid', '--fork', '--kill-child', '--mount-proc', 'sh', '-c', '''
        mount -t tmpfs -o mode=755 none /mnt && mkdir -p /mnt/run /mnt/tmp /mnt/files /mnt/service && chmod 700 /mnt/run || exit 1
        mount -t tmpfs -o mode=1777 none /tmp/.X11-unix
        mount -t tmpfs none /mnt/files; "$BUILD/examples/bench" make /mnt/files/many 200000 >/dev/null
        while [ ! -e /mnt/service/end ]; do   # as systemd does: it is started again
            [ -e /mnt/service/stop ] || "$BUILD/star-indexd" --filesystems tmpfs --settings /dev/null --saved /mnt/service/index --socket /mnt/service/socket --within /mnt/files
            sleep 0.2
        done &
        unshare --user --map-user=1000 --map-group=1000 python3 "$0"; code=$?; touch /mnt/service/end; exit $code''', os.path.abspath(__file__)])
os.environ['CONSTELLATIONS_STAR_INDEX'] = '/mnt/service/socket'
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
note = '/mnt/tmp/opened'; os.makedirs('/mnt/tmp/bin', exist_ok=True)
open('/mnt/tmp/bin/xdg-open', 'w').write('#!/bin/sh\nprintf "%%s\\n" "$1" >> %s\n' % note); os.chmod('/mnt/tmp/bin/xdg-open', 0o755)
os.environ['PATH'] = '/mnt/tmp/bin:' + os.environ['PATH']
names = lambda: V("[...document.querySelectorAll('.helm-file')].map(r => r.children[0].textContent)")
said = lambda: V("[...document.querySelectorAll('.helm-note')].map(r => r.textContent)")
TYPE = ("(() => { window._focusHelm(); const i = document.querySelector('.helm-input'); i.value = %s; i.setSelectionRange(99, 99);"
        "i.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertText'})); return 1 })()")
def type_in(text, pause=0.4): ui(TYPE % json.dumps(text)); time.sleep(pause)
def shows(text, wanted, t=3):
    begun = time.time()
    while time.time() - begun < t:
        type_in(text, 0.03)
        if names() == wanted: return True
    return False

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    check('200,000 files: a search has rows', bool(wait(lambda: (type_in(':IMG'), names())[1], 20)), names()[:2])
    home = '/mnt/files/new folder'; os.makedirs(home)
    open(home + '/Überweisung März.pdf', 'w').write('x')
    check('a new file is found, in any spelling of its letters', shows(':überweisung', ['Überweisung März.pdf']) and shows(':U\u0308BERWEISUNG', ['Überweisung März.pdf']), names())
    os.rename(home + '/Überweisung März.pdf', home + '/Quittung 7.pdf')
    check('renamed: the new name, not the old one', shows(':quittung 7', ['Quittung 7.pdf']) and shows(':überweisung', []), names())
    os.rename(home, '/mnt/files/moved')
    shows(':quittung 7', ['Quittung 7.pdf']); folder = V("document.querySelector('.helm-file')?.children[1].textContent")
    check('its folder renamed: the new place', folder == '/mnt/files/moved', folder)
    ui("document.querySelector('.helm-input').dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', bubbles: true, cancelable: true})); 1"); time.sleep(0.6)
    check('Enter opens it there', open(note).read() == '/mnt/files/moved/Quittung 7.pdf\n', open(note).read())
    os.remove('/mnt/files/moved/Quittung 7.pdf')
    check('deleted: gone', shows(':quittung 7', []) and said() == ['No files found.'], [names(), said()])

    # From the key to the rows on the screen: typed letter by letter, as fast as a good typist.
    times = json.loads(ev(ui_ws(), '''(async () => {
        const wait = (ms) => new Promise((r) => setTimeout(r, ms)), times = [];
        window._focusHelm(); const input = document.querySelector('.helm-input');
        for (const word of ['report', 'IMG_20', 'invoice', 'main.rs', 'readme', 'photo'])
          for (let n = 1; n <= word.length; n++) {
            const text = ':' + word.slice(0, n), begun = performance.now();
            const done = new Promise((r) => { const o = new MutationObserver(() => { o.disconnect(); r(performance.now() - begun); });
              const see = () => { const h = document.querySelector('.helm'); h && o.observe(h, { childList: true, subtree: true }); };
              input.value = text; input.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText' })); see(); });
            times.push(await Promise.race([done, wait(1000).then(() => 1000)])); await wait(120);
          }
        return JSON.stringify(times); })()'''))
    times.sort(); half, most = times[len(times) // 2], times[int(len(times) * .95)]
    check('from the key to the rows: 95%% within 50 ms' % (), most < 50, 'half within %.1f ms, 95%% within %.1f ms, slowest %.1f ms, %d times' % (half, most, times[-1], len(times)))

    open('/mnt/service/stop', 'w').close(); os.system('pkill -x star-indexd'); time.sleep(1)
    type_in(':IMG', 0.8); check('stopped: a short line, and the window goes on', said() == ["File search isn't running on this computer."] and names() == [], [said(), names()])
    os.remove('/mnt/service/stop'); open('/mnt/files/while stopped.txt', 'w').close()
    check('started again: the next letter finds files, also new ones', shows(':while stopped', ['while stopped.txt'], 10), [names(), said()])
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
