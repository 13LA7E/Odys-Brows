"""Linux: where user namespaces are forbidden the sandbox cannot start, and the app must say so in
a window, not only on a terminal (L-21). The restriction is simulated with `bwrap --unshare-user
--disable-userns`. A stand-in `kdialog` records what it was asked to show, so no real dialog opens.
The AppArmor case of Ubuntu 23.10 and later is not tried (no such system here): unverified."""
import os, shutil, stat, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')
if not shutil.which('bwrap'):
    sys.exit('This check needs bubblewrap (bwrap).')

work = tempfile.mkdtemp(prefix='cons-nosandbox-')
shown = os.path.join(work, 'shown.txt')
bin_dir = os.path.join(work, 'bin')
os.mkdir(bin_dir)
for name in ('kdialog',):
    path = os.path.join(bin_dir, name)
    with open(path, 'w') as f:
        f.write(f'#!/bin/sh\nprintf "%s\\n" "$@" >> {shown}\n')
    os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR)
prof = tempfile.mkdtemp(prefix='cons-prof-')


def run(wrapper):
    env = host.app_env(prof)
    env['PATH'] = bin_dir + os.pathsep + env['PATH']
    return subprocess.run(wrapper + [host.EXE], env=env, capture_output=True, text=True, timeout=60)


forbidden = run(['bwrap', '--dev-bind', '/', '/', '--unshare-user', '--disable-userns'])
text = open(shown).read() if os.path.exists(shown) else ''
check('with user namespaces forbidden the program ends at once, with an error code', forbidden.returncode == 2,
      (forbidden.returncode, forbidden.stderr[-300:]))
check('it says why on the terminal', 'security sandbox needs user namespaces' in forbidden.stderr, forbidden.stderr[-300:])
check('and in a dialog, with the reason', 'security sandbox needs user namespaces' in text and 'Constellations' in text, text[:200])
check('it does not claim anything was changed', 'nothing has been changed' in text)
check('no window of the app was opened', host.windows() == [], host.windows())

os.remove(shown)
p = launch([], prof)
try:
    ok = wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    check('where they are allowed it starts as before', bool(ok))
    check('and shows no dialog', not os.path.exists(shown))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
