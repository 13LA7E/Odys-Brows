#!/usr/bin/env python3
"""Starts an installed (or unpacked) Linux build and checks that it really comes up (L-22, L-23).

    python3 tools/installer/start_check.py /path/to/constellations [--seconds 90] [--h264] [-- program arguments]

It needs a display (a real one or Xvfb), uses a throwaway profile and talks to the program only
through its debug port on 127.0.0.1:9333, with the Python standard library alone. Exit code 0 means:
the program's own page (`odyssey-ui://app/index.html`) was loaded, the program was still running
three seconds later, and it said nothing about a failed sandbox. With `--h264` the engine must also
say it plays H.264 and AAC, which the stock engine does not (tools/engine/). Chromium's sandbox is left ON
(no `--no-sandbox`); on a system that forbids user namespaces this check fails, and says why."""
import json, os, shutil, signal, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'live_check'))
import cdp

PORT = 9333
CODECS = '''['video/mp4; codecs="avc1.640028"', 'audio/mp4; codecs="mp4a.40.2"']
  .every((t) => MediaSource.isTypeSupported(t))'''


def plays_h264(pages):
    page = next(p for p in pages if p.get('url', '').startswith('odyssey-ui://app/index.html'))
    return cdp.evaluate(page['webSocketDebuggerUrl'], CODECS) is True


def main():
    argv = sys.argv[1:]
    # Everything after `--` goes to the program (CI without a graphics device passes --disable-gpu).
    extra = argv[argv.index('--') + 1:] if '--' in argv else []
    argv = argv[:argv.index('--')] if '--' in argv else argv
    h264 = '--h264' in argv
    argv = [a for a in argv if a != '--h264']
    seconds = 90
    if '--seconds' in argv:
        i = argv.index('--seconds')
        seconds = int(argv[i + 1])
        del argv[i:i + 2]
    if len(argv) != 1:
        raise SystemExit(__doc__)
    exe = argv[0]
    tmp = tempfile.mkdtemp(prefix='cons-start-')
    env = dict(os.environ, XDG_CONFIG_HOME=os.path.join(tmp, 'config'), XDG_DATA_HOME=os.path.join(tmp, 'data'),
               XDG_CACHE_HOME=os.path.join(tmp, 'cache'), XDG_DOWNLOAD_DIR=os.path.join(tmp, 'dl'))
    env.pop('WAYLAND_DISPLAY', None)   # XWayland / X11 only, as the program expects
    log = os.path.join(tmp, 'stderr.txt')
    proc = subprocess.Popen([exe, f'--remote-debugging-port={PORT}', '--no-widevine-download', *extra], env=env,
                            stdout=subprocess.DEVNULL, stderr=open(log, 'w'), start_new_session=True)
    ok, why = False, 'the program did not load its page'
    try:
        end = time.time() + seconds
        while time.time() < end:
            if proc.poll() is not None:
                why = f'the program exited with code {proc.returncode}'
                break
            try:
                pages = json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json', timeout=2))
            except Exception:
                pages = []
            if any(p.get('url', '').startswith('odyssey-ui://app/index.html') for p in pages):
                time.sleep(3)
                if proc.poll() is None:
                    ok = not h264 or plays_h264(pages)
                    why = 'the engine does not play H.264 and AAC'
                else:
                    why = f'the program exited with code {proc.returncode} after loading its page'
                break
            time.sleep(1)
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGTERM)
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
        text = open(log, errors='replace').read()
        shutil.rmtree(tmp, ignore_errors=True)
    if not ok:
        print('FAIL:', why)
        print(text[-3000:])
        sys.exit(1)
    print('PASS: the program loaded its page and kept running' + (', and plays H.264 and AAC' if h264 else ''))


main()
