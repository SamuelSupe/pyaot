import multiprocessing as mp
import concurrent.futures as futures
import asyncio
import pickle

class Label:
    def __init__(self, value):
        self.value = value

def compute(i):
    return (i**2, mp.get_start_method())

def take(value):
    if value < 0:
        raise ValueError("worker rejected negative")
    return Label(value * 2)

def apply_label(label, k):
    return label.value+k

async def queued(ctx):
    with futures.ProcessPoolExecutor(2, mp_context=ctx) as workers:
        tasks = [asyncio.get_running_loop().run_in_executor(workers, take, i) for i in range(3)]
        print([result.value for result in await asyncio.gather(*tasks)])
        pending = workers.submit(take, -1)
        try:
            pending.result(10)
        except ValueError as exc:
            print(str(exc))
        print(workers.submit(apply_label, Label(9), 2).result(12))

if __name__ == '__main__':
    mp.set_start_method("spawn")
    ctx=mp.get_context()
    with ctx.Pool(2, maxtasksperchild=2) as pool:
        print(pool.map(compute, range(6), chunksize=1))
        print(pool.apply(len, (b'z'*250000,)))
    asyncio.run(queued(ctx))
    try:
        p=ctx.Process(target=lambda: None)
        p.start()
    except (TypeError, AttributeError, pickle.PicklingError):
        print('unpicklable')
    print('live',len(mp.active_children()))
