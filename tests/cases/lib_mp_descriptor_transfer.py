import multiprocessing as mp
from multiprocessing import reduction, resource_sharer
import os
import socket

def handle(queue, reply):
    received = queue.get(timeout=12)
    with received:
        received.send(('pipe', received.recv() * 2))
    with queue.get(timeout=12) as sock:
        sock.sendall(sock.recv(20).upper())
    handle = queue.get(timeout=12).detach()
    try:
        os.write(handle, b'via fd')
    finally:
        os.close(handle)
    a, b = mp.Pipe()
    with a, b:
        reply.send(a)
        assert b.recv() == 'reverse'
        b.send('ok')
    reply.send('end')

def run(method):
    ctx = mp.get_context(method)
    queue = ctx.Queue()
    reader, writer = ctx.Pipe()
    child = ctx.Process(target=handle, args=(queue, writer))
    child.start()
    writer.close()
    a, b = ctx.Pipe()
    with a, b:
        queue.put(b)
        a.send(21)
        pipe = a.recv()
    left, right = socket.socketpair()
    with left, right:
        queue.put(right)
        left.sendall(b'via socket')
        data = left.recv(20)
    r,w = os.pipe()
    queue.put(reduction.DupFd(w))
    os.close(w)
    raw = os.read(r, 50)
    os.close(r)
    with reader.recv() as conn:
        conn.send('reverse')
        result = conn.recv()
    assert reader.recv() == 'end'
    reader.close()
    child.join(10)
    print(method, pipe, data, raw, result, child.exitcode)
    child.close()
    queue.close()
    queue.join_thread()
    resource_sharer.stop()

if __name__ == '__main__':
    for method in ('spawn', 'forkserver', 'fork'):
        run(method)
