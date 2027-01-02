"""Shows the spike in the checks' private desktop and takes pictures: run.py <out folder> [program arguments]"""
import os, subprocess, sys, tempfile, time
G = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(G, '../../tools/live_check'))
import host
host.enter_private_session()
out, extra = sys.argv[1], sys.argv[2:]
os.makedirs(out, exist_ok=True)
B = os.path.join(G, 'target/debug')
for name, page, more in (('still', '', []), ('scroll', '#scroll', []), ('opaque', '', ['--opaque'])):
    with tempfile.TemporaryDirectory(prefix='g1-') as profile:
        env = host.app_env(profile) | {'LD_LIBRARY_PATH': B}
        log = open(f'{out}/{name}.log', 'w')
        p = subprocess.Popen([B + '/g1-glass', '--profile=' + profile + '/p', f'--url=file://{G}/ui/page.html{page}', f'--ui=file://{G}/ui/glass.html',
                              '--ozone-platform=x11', '--no-first-run', *more, *extra], env=env, stdout=log, stderr=log, start_new_session=True)
        time.sleep(6)
        for i in range(2):
            subprocess.run(['spectacle', '-b', '-n', '-f', '-o', f'{out}/{name}-{i}.png'], timeout=40, capture_output=True); time.sleep(1)
        os.killpg(p.pid, 9); p.wait(); print(name, 'done', flush=True)
