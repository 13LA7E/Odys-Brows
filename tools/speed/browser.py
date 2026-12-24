"""Run by browser.sh: how long one large file takes in the real browser."""
import glob, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'live_check'))
from scenario import *

size = int(float(sys.argv[1]) * 1e6)
prof = tempfile.mkdtemp(prefix='cons-prof-', dir='/dev/shm')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(2)
    for port, server in ((8451, 'open server'), (8453, 'at most 60 Mbps for each connection')):
        for connections, who in ((1, 'the engine alone'), (0, 'ours')):
            if port == 8453 and connections == 1:
                continue                         # 60 Mbps by definition
            bridge({'type': 'save-settings', 'settings': {'connections': connections}}); time.sleep(1)
            bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/' % port})
            page = wait(lambda: page_ws(':%d/' % port), 10); time.sleep(1)
            path = os.path.join(downloads_dir(prof), 'file-%d-%d.bin' % (port, connections))
            # Watched on the disk: the debugging connection shares the simulated line and has to queue.
            there = lambda: max([os.stat(f).st_blocks * 512 for f in glob.glob(glob.escape(path) + '*')] or [0])
            whole = lambda: os.path.exists(path) and os.path.getsize(path) == size and not os.path.exists(path + '.odypart') and there() >= size
            threading.Thread(target=ev, args=(page, "location.href='/file-%d-%d.bin'" % (port, connections)), kwargs={'gesture': True}, daemon=True).start()
            wait(lambda: there() > 0, 10, 0.01)
            began, marks = time.time(), []
            while not whole() and time.time() - began < 60:
                marks.append((time.time(), there())); time.sleep(0.25)
            took = time.time() - began
            top = max([(b[1] - a[1]) / (b[0] - a[0]) for a, b in zip(marks, marks[4:])] or [0])
            print('%s, %s: %s, %.1f s, %.0f Mbps on average, %.0f in the best second' % (server, who, 'whole' if whole() else 'NOT WHOLE', took, size * 8 / took / 1e6, top * 8 / 1e6), flush=True)
            if os.environ.get('TIMELINE'):
                print('   ' + ' '.join('%.0f' % ((b[1] - a[1]) / (b[0] - a[0]) * 8 / 1e6) for a, b in zip(marks, marks[1:])), flush=True)
            time.sleep(1)
            if os.path.exists(path): os.remove(path)
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
