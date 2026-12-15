"""AUDIT-45: nothing a private window visits reaches the disk (address, page, cookies, site
storage, cache), its tabs and popups share one session, and the session is gone next time."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
import subprocess

MARKS = [b'secretpage-zq81', b'zq81title', b'zq81stored', b'zq81cookie', b'zq81body']
PAD = '<p>padding</p>' * 3000
open(os.path.join(site, 'secretpage-zq81.html'), 'w').write(
    '<!doctype html><title>zq81title</title><p>zq81body</p>'
    '<button id=pop onclick="window.open(\'/popup-zq81.html\')">pop</button>' + PAD)
open(os.path.join(site, 'popup-zq81.html'), 'w').write('<!doctype html><title>popup</title><p>popup</p>')
URL = f'http://127.0.0.1:{SRV}/secretpage-zq81.html'
SEEN = "JSON.stringify([localStorage.getItem('k'), document.cookie])"

prof = tempfile.mkdtemp(prefix='cons-priv-')

# A real layout: the other checks put the cache inside the config folder, and Chromium then
# mirrors the cache path a second time.
original_env = host.app_env


def app_env(profile):
    env = original_env(profile)
    if not WINDOWS:
        env['XDG_CONFIG_HOME'] = os.path.join(profile, 'config')
    return env


host.app_env = app_env


def loaded(part, title):
    """The page whose address holds `part`, once it has finished loading."""
    def ready():
        ws = page_ws(part)
        return ws if ws and ev(ws, "document.readyState + ' ' + document.title") == 'complete ' + title else None
    return wait(ready, 20)


def start():
    p = launch(['--private'], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(2)
    bridge({'type': 'open', 'url': URL})
    return p, loaded('secretpage-zq81', 'zq81title')


def close(p):
    bridge({'type': 'close-window'})
    try:
        p.wait(timeout=40)
    except Exception:
        pass
    # On Windows the program starts a small cleanup run (`--cleanup-private=`) when files are still
    # held at its exit; give it time before everything is killed.
    end = time.time() + 20
    while time.time() < end and folders_left():
        time.sleep(0.5)
    if folders_left() and host.WINDOWS:   # who still runs (diagnostic for the Windows leftover)
        out = subprocess.run(['powershell', '-NoProfile', '-Command',
                              "Get-CimInstance Win32_Process -Filter \"name='constellations.exe'\" | "
                              "ForEach-Object { \"$($_.ProcessId) parent=$($_.ParentProcessId) $($_.CommandLine)\" }"],
                             capture_output=True, text=True).stdout
        print('still running after close:', out[:2500])
        names = subprocess.run(['tasklist', '/FO', 'CSV', '/NH'], capture_output=True, text=True).stdout
        print('all programs:', sorted(set(l.split('","')[0].strip('"') for l in names.splitlines() if l))[:80])
        bad = []
        for rel in folders_left():
            for dp, _dn, fn in os.walk(os.path.join(prof, rel)):
                for f in fn:
                    try:
                        os.remove(os.path.join(dp, f))
                    except OSError as e:
                        bad.append((os.path.relpath(os.path.join(dp, f), prof), str(e)[:60]))
        print('files that cannot be deleted:', bad[:15], len(bad))
    host.kill_all()
    time.sleep(2)


def folders_left():
    return [os.path.relpath(os.path.join(dp, d), prof) for dp, dn, _f in os.walk(prof) for d in dn
            if d in ('private-session', 'Constellations-private', 'cef_user_data', 'User Data')]


def leaked():
    found = []
    for dp, _dn, fn in os.walk(prof):
        for f in fn:
            path = os.path.join(dp, f)
            if f == 'stderr.txt' or not os.path.isfile(path):
                continue
            try:
                with open(path, 'rb') as fh:
                    data = fh.read()
            except OSError:
                continue
            if any(m in data for m in MARKS):
                found.append(os.path.relpath(path, prof))
    return found


p = None
try:
    p, page = start()
    ev(page, "localStorage.setItem('k','zq81stored'); document.cookie='c=zq81cookie; max-age=999; path=/'; 1")
    ev(page, "document.getElementById('pop').click(); 1", gesture=True)
    pop = loaded('popup-zq81', 'popup')
    got = pop and ev(pop, SEEN)
    check('a popup from a private page is in the same private session',
          got == '["zq81stored","c=zq81cookie"]', got)
    # Asking for a private window again hands over to this one, which must be left intact.
    second = launch(['--private'], prof)
    try:
        second.wait(timeout=30)
    except Exception:
        pass
    got = ev(page, SEEN)
    check('a second private launch exits and leaves the first one as it was',
          second.poll() is not None and p.poll() is None and got == '["zq81stored","c=zq81cookie"]',
          (second.poll(), p.poll(), got))
    time.sleep(6)   # time for Chromium to write what it is going to write
    check('nothing of the visit is on disk while the window is open', leaked() == [], leaked()[:5])
    close(p)
    check('nothing of the visit is on disk after closing', leaked() == [], leaked()[:5])
    left = folders_left()
    check('the private window leaves no folder of its own behind', left == [], left)
    if left:   # what is in it and what the program said, to find out why
        for rel in left:
            for dp, dn, fn in os.walk(os.path.join(prof, rel)):
                print('  left:', os.path.relpath(dp, prof), len(dn), 'folders', len(fn), 'files')
        try:
            print(open(os.path.join(prof, 'stderr.txt'), errors='replace').read()[-1500:])
        except OSError:
            pass
    p, page = start()
    got = page and ev(page, SEEN)
    check('the next private window starts empty', got == '[null,""]', got)
finally:
    if p:
        kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
