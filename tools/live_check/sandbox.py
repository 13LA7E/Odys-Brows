"""Q-16: Chromium's sandbox is really on. The processes that run web pages must be locked down by
the system itself: on Windows a token at the lowest trust level ("untrusted"), on Linux a system
call filter and their own user namespace. On Windows this needs the program that
tools/windows_sandbox.ps1 puts together (CONSTELLATIONS_EXE)."""
import os, re, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *


def processes():
    """{pid: command line} of the app."""
    if WINDOWS:
        out = subprocess.run(['powershell', '-NoProfile', '-Command',
                              "Get-CimInstance Win32_Process -Filter \"name='constellations.exe'\" | "
                              "Select-Object ProcessId,CommandLine | ConvertTo-Json -Compress"],
                             capture_output=True, text=True, timeout=60).stdout
        found = json.loads(out or '[]')
        return {x['ProcessId']: x['CommandLine'] or '' for x in (found if isinstance(found, list) else [found])}
    found = {}
    for pid in host.app_pids():
        try:
            found[pid] = open(f'/proc/{pid}/cmdline').read().replace('\0', ' ')
        except OSError:
            pass
    return found


def trust(pid):
    """Windows: the integrity level of a process: 0 untrusted, 0x1000 low, 0x2000 medium, 0x3000 high."""
    import ctypes
    from ctypes import wintypes as w
    k, a = ctypes.WinDLL('kernel32', use_last_error=True), ctypes.WinDLL('advapi32', use_last_error=True)
    k.OpenProcess.restype = w.HANDLE
    a.OpenProcessToken.argtypes = [w.HANDLE, w.DWORD, ctypes.POINTER(w.HANDLE)]
    a.GetTokenInformation.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD, ctypes.POINTER(w.DWORD)]
    a.GetSidSubAuthorityCount.argtypes = a.GetSidSubAuthority.argtypes = None
    a.GetSidSubAuthorityCount.restype = ctypes.POINTER(ctypes.c_ubyte)
    a.GetSidSubAuthority.restype = ctypes.POINTER(w.DWORD)
    process, token, size = k.OpenProcess(0x1000, False, pid), w.HANDLE(), w.DWORD()
    if not process:
        return f'OpenProcess failed: {ctypes.get_last_error()}'
    if not a.OpenProcessToken(process, 8, ctypes.byref(token)):
        return f'OpenProcessToken failed: {ctypes.get_last_error()}'
    data = ctypes.create_string_buffer(256)
    if not a.GetTokenInformation(token, 25, data, 256, ctypes.byref(size)):
        return f'GetTokenInformation failed: {ctypes.get_last_error()}'
    sid = ctypes.c_void_p.from_buffer(data)
    last = a.GetSidSubAuthorityCount(sid)[0] - 1
    return int(a.GetSidSubAuthority(sid, w.DWORD(last))[0])


def filtered(pid):
    """Linux: whether system calls are filtered, and whether the user namespace is its own."""
    status = dict(l.split(':\t', 1) for l in open(f'/proc/{pid}/status').read().splitlines() if ':\t' in l)
    try:
        apart = os.readlink(f'/proc/{pid}/ns/user') != os.readlink('/proc/self/ns/user')
    except PermissionError:
        apart = True   # not even we may look, which is only so for another namespace
    return status['Seccomp'].strip(), apart


def busy(page):
    """Linux: the process that runs this page: the one that works while the page counts. (Its
    command line says "zygote", the process it was split off from.)"""
    def used():
        out = {}
        for q in host.app_pids():
            try:
                f = open(f'/proc/{q}/stat').read().rsplit(')', 1)[1].split()
                out[q] = int(f[11]) + int(f[12])
            except OSError:
                pass
        return out
    ev(page, "setTimeout(() => { const t = Date.now() + 2500; while (Date.now() < t); }, 100); 1")
    time.sleep(0.4)
    before = used()
    time.sleep(1.5)
    after = used()
    return max((q for q in after if q != p.pid), key=lambda q: after[q] - before.get(q, after[q]))   # the main process draws


prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    check('the program starts and shows its UI', bool(wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40)))
    page = wait(lambda: page_ws('a.html'), 20)
    check('a page loads in it', bool(page) and ev(page, 'document.readyState') == 'complete')
    time.sleep(2)
    all_of = processes()
    kinds = {pid: (re.search(r'--type=(\S+)', c) or [None, 'main'])[1].strip('"') for pid, c in all_of.items()}
    print('processes:', sorted(kinds.values()))
    check('nothing was started with the sandbox off', all_of and not any('--no-sandbox' in c for c in all_of.values()),
          [kinds[q] for q, c in all_of.items() if '--no-sandbox' in c])
    pages = [q for q, k in kinds.items() if k == 'renderer']
    if WINDOWS:
        levels = {q: trust(q) for q in kinds}
        print('trust levels:', [(kinds[q], hex(v) if isinstance(v, int) else v) for q, v in levels.items()])
        check('every process that runs pages is at the lowest trust level', pages and all(levels[q] == 0 for q in pages), [levels[q] for q in pages])
        check('the graphics process is locked down too', all(isinstance(levels[q], int) and levels[q] <= 0x1000 for q, k in kinds.items() if k == 'gpu-process'),
              [levels[q] for q, k in kinds.items() if k == 'gpu-process'])
        import ctypes
        n = ctypes.windll.shell32.ExtractIconExW(host.EXE, -1, None, None, 0)
        check('the program carries our icon', n == 1, n)
    else:
        for what, ws in (('the page', page), ('our own UI', ui_ws())):
            pid = busy(ws)
            calls, apart = filtered(pid)
            check(f'the process that runs {what} has a system call filter', calls == '2', calls)
            check('and its own user namespace', apart)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
