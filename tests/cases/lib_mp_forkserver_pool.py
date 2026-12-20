import multiprocessing as mp
from concurrent.futures import ProcessPoolExecutor
from multiprocessing.connection import wait
import os
import signal
import time

def sample(q, event):
    q.put((os.getppid(), mp.parent_process().pid, mp.get_start_method(), __name__))
    if event is not None:
        event.wait(18)
    else:
        time.sleep(30)

def cube(i):
    return i**3

def nested(q):
    with mp.Pool(1) as workers:
        q.put(workers.map(cube,range(4)))

if __name__ == '__main__':
    mp.set_forkserver_preload(['math', 'json'])
    ctx=mp.get_context('forkserver')
    q=ctx.Queue()
    gate=ctx.Event()
    group=[ctx.Process(target=sample,args=(q,gate if i==2 else None)) for i in range(3)]
    for p in group:
        p.start()
    entries = [q.get(timeout=15) for p in group]
    print(len(set(x[0] for x in entries)),all(x[1] == os.getpid() for x in entries),entries[0][2:])
    print(all(p.is_alive() for p in group),len(wait([p.sentinel for p in group],.03)))
    group[0].terminate()
    group[1].kill()
    for p in group[:2]:
        p.join(10)
    gate.set()
    group[2].join(10)
    print([p.exitcode for p in group])
    for p in group:
        p.close()
    with ctx.Pool(2, maxtasksperchild=2) as workers:
        print(list(workers.imap(cube,range(8))))
    with ProcessPoolExecutor(2, mp_context=ctx) as exe:
        print(list(exe.map(cube,range(7), chunksize=2)))
    child = ctx.Process(target=nested, args=(q,))
    child.start()
    print(q.get(timeout=23))
    child.join(10)
    print(child.exitcode, len(mp.active_children()))
    child.close()
    q.close()
