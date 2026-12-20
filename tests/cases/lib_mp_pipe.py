import multiprocessing as mp
from multiprocessing.connection import wait
import os

def worker(pipe, parent):
    try:
        pipe.send((mp.parent_process().pid==parent, os.getpid()!=parent, mp.current_process().name))
        msg = pipe.recv()
        pipe.send_bytes(msg.encode())
        pipe.send([i**2 for i in range(11)])
    finally:
        pipe.close()

if __name__ == "__main__":
    ctx = mp.get_context("fork")
    a, b = ctx.Pipe()
    child = ctx.Process(target=worker, args=(b,os.getpid()),name="test-worker")
    child.start()
    b.close()
    print(wait([a],10)==[a], a.recv())
    a.send("你好")
    print(a.recv_bytes().decode(), a.recv())
    a.close()
    child.join(5)
    print(child.is_alive(), child.exitcode, child in mp.active_children())
    child.close()

    r,w=ctx.Pipe(False)
    def finish():
        w.send('one-way')
        raise SystemExit(11)
    child=ctx.Process(target=finish)
    child.start()
    w.close()
    print(r.recv())
    try:
        r.recv()
    except EOFError:
        print('EOF')
    r.close()
    child.join()
    print(child.exitcode)
    child.close()
