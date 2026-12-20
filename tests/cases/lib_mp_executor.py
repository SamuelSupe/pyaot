import asyncio
import concurrent.futures as cf
from concurrent.futures.process import BrokenProcessPool
import multiprocessing as mp
import os, time

def start(x):
    global factor
    factor = x

def calc(x, extra=0):
    return x * factor + extra

def fail():
    raise LookupError('remote')

def delay(x):
    time.sleep(.19)
    return x

def crash():
    os._exit(19)

async def work():
    with cf.ProcessPoolExecutor(2, mp_context=ctx, initializer=start, initargs=(5,)) as p:
        loop = asyncio.get_running_loop()
        jobs = [loop.run_in_executor(p, calc, i) for i in range(5)]
        print(await asyncio.gather(*jobs))
        try:
            await asyncio.wrap_future(p.submit(fail))
        except LookupError as exc:
            print('async', str(exc))
        print(await loop.run_in_executor(p, calc, 9))

if __name__ == '__main__':
    ctx = mp.get_context('fork')
    done=[]
    with cf.ProcessPoolExecutor(2, mp_context=ctx, initializer=start, initargs=(3,)) as p:
        a = p.submit(calc, 11, extra=1)
        a.add_done_callback(lambda f: done.append(f.result()))
        print(a.result(5), a.done(), a.running(), a.exception())
        print(list(p.map(calc, range(9), range(9), chunksize=3, buffersize=2)))
        b = p.submit(delay, 7)
        try:
            b.result(.004)
        except TimeoutError:
            print('pending')
        bad = p.submit(fail)
        ready, rest = cf.wait([b, bad], timeout=8, return_when=cf.FIRST_EXCEPTION)
        print(bad in ready, type(bad.exception()).__name__, b.result(5))
        print(len(p.submit(bytes, 240000).result(10)), done)
        with cf.ProcessPoolExecutor(1, mp_context=ctx) as other:
            group = [p.submit(calc, i) for i in range(5)] + [other.submit(abs, -12)]
            print(sorted(f.result() for f in cf.as_completed(group, 7)))
    q = cf.ProcessPoolExecutor(1, mp_context=ctx)
    group = [q.submit(delay, i) for i in range(6)]
    print(group[-1].cancel(), group[-1].cancelled())
    q.shutdown(wait=False)
    print([x.result(6) for x in group[:-1]])
    q.shutdown()
    try:
        q.submit(abs, -1)
    except RuntimeError:
        print('closed')
    with cf.ProcessPoolExecutor(1, mp_context=ctx) as dead:
        x = dead.submit(crash)
        try:
            x.result(7)
        except BrokenProcessPool:
            print('broken')
    asyncio.run(work())
