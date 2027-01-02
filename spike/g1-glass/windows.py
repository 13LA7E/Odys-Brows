"""Windows: pictures of the spike with each way of drawing. windows.py <out folder>"""
import os, subprocess, sys, tempfile, time
from PIL import ImageGrab
G = os.path.dirname(os.path.abspath(__file__)); out = sys.argv[1]; os.makedirs(out, exist_ok=True)
ui = 'file:///' + G.replace('\\', '/') + '/ui/'
for name, more in (('plain', []), ('warp', ['--use-angle=d3d11-warp', '--ignore-gpu-blocklist']),
                   ('swiftshader', ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']), ('opaque', ['--opaque'])):
    with open(f'{out}/{name}.log', 'w') as log:
        p = subprocess.Popen([G + r'\target\debug\g1-glass.exe', '--profile=' + tempfile.mkdtemp(prefix='g1-'), '--url=' + ui + 'page.html',
                              '--ui=' + ui + 'glass.html', '--no-first-run', *more], stdout=log, stderr=log)
        time.sleep(14)
        for i in range(2):
            ImageGrab.grab().save(f'{out}/{name}-{i}.png'); time.sleep(1)
        print(name, 'ended by itself' if p.poll() is not None else 'ran', flush=True)
        subprocess.run(['taskkill', '/F', '/T', '/PID', str(p.pid)], capture_output=True); time.sleep(1)
