"""Windows, by hand: does Windows refuse a connection (WinError 10048) while most ports are still free, with
no browser at all? Opens and closes them as the checks do (the asking side closes first)."""
import collections, socket, threading, time

server = socket.create_server(('127.0.0.1', 0), backlog=200)


def serve():
    while True:
        s, _ = server.accept()
        try:
            while s.recv(100): pass
        except OSError: pass
        s.close()


for _ in range(4): threading.Thread(target=serve, daemon=True).start()
start, refused, by_fill, other = time.time(), [], collections.Counter(), collections.Counter()
for n in range(14000):
    s = socket.socket()
    try:
        s.connect(server.getsockname()); s.sendall(b'x')
    except OSError as e:
        code = getattr(e, 'winerror', None) or e.errno
        if code == 10048:
            refused.append(n); by_fill[n // 1000 * 1000] += 1
        else: other[code] += 1
    s.close()
    if time.time() - start > 100: break   # after 120 s Windows gives the first ones back
print('no browser:', n + 1, 'connections in', round(time.time() - start), 's; refused with 10048:', len(refused), '; first at', refused[:5], '; by number waiting', dict(by_fill), '; other errors', dict(other))
print('SUMMARY 1 / 1')
