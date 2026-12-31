"""Both OSes, by hand: who opens network connections while a check runs, the check or the browser, and what
is taken at the moment Windows refuses one (WinError 10048). `CHECK=<name>` for another check than
translate_offline, where it was seen once (31 Dec 2026). Not in windows_ci.txt."""
import atexit, collections, os, runpy, socket, subprocess, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()

start, real, made, refused, seen = time.time(), socket.socket.connect, collections.Counter(), [], {}
by_second, most = collections.Counter(), (0, '')


def table():
    """(state, own port, other port, process) of every TCP connection."""
    if host.WINDOWS:
        rows = [l.split() for l in subprocess.run(['netstat', '-ano', '-p', 'tcp'], capture_output=True, text=True).stdout.splitlines()]
        rows = [(r[3], r[1], r[2], r[4]) for r in rows if len(r) == 5 and r[0] == 'TCP']
    else:
        rows = [l.split() for l in subprocess.run(['ss', '-tnaH'], capture_output=True, text=True).stdout.splitlines()]
        rows = [(r[0], r[3], r[4], '') for r in rows]
    port = lambda a: int(a.rsplit(':', 1)[1].replace('*', '0'))
    return [(state, port(a), port(b), pid) for state, a, b, pid in rows]


def words(rows):
    states = collections.Counter(r[0] for r in rows)
    services = collections.Counter(min(r[1], r[2]) for r in rows if r[2])
    pids = collections.Counter(r[3] for r in rows if r[2])
    high = {max(r[1], r[2]) for r in rows if r[2]}
    return f'{len(rows)} rows, {dict(states)}, by lower port {services.most_common(6)}, by process {pids.most_common(6)}, {len(high)} high ports from {min(high, default=0)} to {max(high, default=0)}'


def connect(self, address):
    if isinstance(address, tuple):
        made[address[1]] += 1
        by_second[int(time.time() - start)] += 1
    try:
        return real(self, address)
    except OSError as e:
        if getattr(e, 'winerror', 0) == 10048:
            rows = table()
            refused.append(1)
            print('REFUSED', address, 'own', self.getsockname() if not host.WINDOWS else '', round(time.time() - start), 's:', words(rows), flush=True)
            print('REFUSED listeners up there', sorted({r[1] for r in rows if 'LISTEN' in r[0] and r[1] > 40000}), flush=True)
        raise


def look():
    global most
    while True:
        rows = table()
        for r in rows:
            if r[2]:
                seen[tuple(sorted(r[1:3]))] = 1
        if len(rows) > most[0]:
            most = (len(rows), words(rows))
        time.sleep(1)


def report():
    print('CHECK connected', dict(made), 'in', round(time.time() - start), 's; refused', len(refused))
    print('CHECK most in 120 s', max(sum(by_second[s] for s in range(a, a + 120)) for a in range(max(by_second) + 1)))
    print('ALL connections seen, by lower port', collections.Counter(a for a, _b in seen).most_common(10))
    print('ALL at its fullest', most[1])


socket.socket.connect = connect
if host.WINDOWS:
    print(' '.join(subprocess.run(['netsh', 'int', 'ipv4', 'show', 'dynamicport', 'tcp'], capture_output=True, text=True).stdout.split()))
    print('BEFORE', words(table()))
threading.Thread(target=look, daemon=True).start()
atexit.register(report)
runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), os.environ.get('CHECK', 'translate_offline') + '.py'), run_name='__main__')
