from multiprocessing import get_context
from queue import Empty, Full
ctx=get_context('fork')

def worker(q, out):
    while True:
        x=q.get(timeout=6)
        try:
            if x is None:
                return
            out.put((x, x*x))
        finally:
            q.task_done()

def producer(q,n):
    for i in range(75):
        q.put((n,i,'a'*i*500))
    q.close()
    q.join_thread()


def check_timeouts(ctx):
    class Delay:
        calls = 0
        def __float__(self):
            self.calls += 1
            return 0.0

    q = ctx.Queue(1)
    sem = ctx.Semaphore(1)
    delay = Delay()
    try:
        for timeout in (float('nan'), float('inf'), float('-inf'), delay):
            q.put('first', timeout=timeout)
            assert sem.acquire(timeout=timeout)
            if timeout != float('inf'):
                try:
                    q.put('second', timeout=timeout)
                except Full:
                    pass
                else:
                    raise AssertionError('overfilled queue')
                assert not sem.acquire(timeout=timeout)
            sem.release()
            assert q.get(timeout=5) == 'first'
        assert delay.calls == 4
        for op in (lambda: q.put('bad', False, '0'),
                   lambda: q.get(False, '0'),
                   lambda: sem.acquire(False, '0')):
            try:
                op()
            except TypeError:
                pass
            else:
                raise AssertionError('unconverted timeout')
        assert q.qsize() == 0 and sem.get_value() == 1
        q.put('preserved')
        for timeout, error in ((float('nan'), ValueError),
                               (float('inf'), OverflowError),
                               (1e37, OverflowError)):
            try:
                q.get(timeout=timeout)
            except error:
                pass
            else:
                raise AssertionError('unexpected read')
        assert q.get(timeout=5) == 'preserved'
    finally:
        q.close()
        q.join_thread()


if __name__=='__main__':
    check_timeouts(ctx)
    q=ctx.Queue(3)
    try:
        q.get(timeout=.01)
    except Empty:
        print('empty')
    q.put(b'a'*28000)
    q.put(b'b'*23000)
    q.put(b'c'*1000)
    print(q.qsize(), q.full())
    try:
        q.put(0,timeout=.01)
    except Full:
        print('full')
    assert q.get() == b'a'*28000
    q.put(b'd'*20000)
    assert q.get() == b'b'*23000
    q.put(b'e'*200000)
    print([len(q.get(timeout=3)) for i in range(3)])
    q.close()
    q.join_thread()
    for op in (q.get_nowait,lambda:q.put(1)):
        try:
            op()
        except ValueError:
            print('closed')
    work=ctx.JoinableQueue(5)
    result=ctx.Queue()
    pool=[ctx.Process(target=worker,args=(work,result)) for _ in range(3)]
    for p in pool:p.start()
    for i in range(25):work.put(i,timeout=4)
    for _ in pool:work.put(None,timeout=4)
    work.join()
    print(sorted(result.get(timeout=3) for _ in range(25))[-3:])
    for p in pool:p.join(5)
    print([p.exitcode for p in pool],work.qsize())
    try:
        work.task_done()
    except ValueError:
        print('finished')
    work.close()
    work.join_thread()
    result.close()
    result.join_thread()
    q=ctx.Queue(7)
    children=[ctx.Process(target=producer,args=(q,n)) for n in range(3)]
    for p in children:p.start()
    items=[q.get(timeout=8) for _ in range(225)]
    for p in children:p.join(5)
    print([p.exitcode for p in children], len(items))
    print(all([i for a,i,s in items if a==n] == list(range(75)) for n in range(3)))
    print(all(s=='a'*i*500 for a,i,s in items))
    q.close()
    q.join_thread()
