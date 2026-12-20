from multiprocessing import get_context, TimeoutError
from itertools import count, islice
import os, time
ctx = get_context('fork')

def prepare(k):
    global factor
    factor=k

def calc(x, add=0):
    return x*factor+add

def fail():
    raise ValueError("child problem")

def slow():
    time.sleep(.15)
    return 42

def identity(n):
    return os.getpid()

if __name__=='__main__':
    ok=[]
    errors=[]
    with ctx.Pool(3, initializer=prepare, initargs=(3,)) as pool:
        print(pool.apply(calc,(7,),{'add':2}))
        print(pool.map(calc,range(9),chunksize=2))
        print(pool.starmap(calc,[(1,2),(3,4)]))
        print(pool.map(calc, []))
        task=pool.apply_async(slow,callback=ok.append)
        try:
            task.get(.004)
        except TimeoutError:
            print('pending')
        print(task.get(5),task.successful(),ok)
        bad=pool.apply_async(fail,error_callback=lambda e:errors.append(type(e).__name__))
        try:
            bad.get(5)
        except ValueError as e:
            print(str(e), type(e.__cause__).__name__, bad.successful(),errors)
        print(list(pool.imap(calc, range(7), 2)))
        print(sorted(pool.imap_unordered(calc, range(8))))
        more=pool.imap(calc,count())
        print(list(islice(more,4)))
    pool=ctx.Pool(2,maxtasksperchild=2)
    jobs=pool.map_async(identity,range(12),chunksize=1)
    print(len(set(jobs.get(10)))>=6)
    pool.close()
    pool.join()
    print('joined')
