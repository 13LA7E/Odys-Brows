"""Windows, by hand: does Windows refuse a connection (WinError 10048) while most ports are still free, with
no browser at all? Asked in three ways: the asking side closes first, the answering side does (as a web
server that ends its answer), and both by turns."""
import collections, socket, sys, threading, time


def serve(server, first):
    while True:
        s, _ = server.accept()
        try:
            s.recv(100)
            if first(): s.sendall(b'y'); s.shutdown(socket.SHUT_WR)
            while s.recv(100): pass
        except OSError: pass
        s.close()


def ask(name, server_first, count):
    server = socket.create_server(('127.0.0.1', 0), backlog=200)
    turn = [0]

    def first():
        turn[0] += 1
        return server_first == 1 or (server_first == 2 and turn[0] % 2 == 0)
    threading.Thread(target=serve, args=(server, first), daemon=True).start()
    start, refused, by_number, other = time.time(), [], collections.Counter(), collections.Counter()
    for n in range(count):
        s = socket.socket(); s.settimeout(5)
        try:
            s.connect(server.getsockname()); s.sendall(b'x')
            if server_first == 1:
                while s.recv(100): pass
        except OSError as e:
            code = getattr(e, 'winerror', None) or e.errno
            if code == 10048: refused.append(n); by_number[n // 1000 * 1000] += 1
            else: other[str(code)] += 1
        s.close()
    print(f'no browser, {name}:', count, 'connections in', round(time.time() - start), 's; refused with 10048:', len(refused), '; first', refused[:5], '; by number so far', dict(by_number), '; other errors', dict(other), flush=True)


# One after another they would share what is left over; each has a port of its own to ask, and Windows counts by both ends.
ask('the server closes first', 1, 12000)
ask('by turns', 2, 12000)
ask('the client closes first', 0, 12000)
print('SUMMARY 1 / 1')
