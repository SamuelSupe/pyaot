import multiprocessing as mp
import os, time
ctx=mp.get_context('fork')
def send(guard,ready,parent,barrier,q):
    with guard:
        ready.set()
        assert parent.wait(5)
    q.put(('hello',os.getppid()==main_pid))
    barrier.wait(10)
    q.put(42)
    q.close()

if __name__=='__main__':
    main_pid=os.getpid()
    lk=ctx.Lock()
    ev=ctx.Event()
    ack=ctx.Event()
    q=ctx.SimpleQueue()
    bar=ctx.Barrier(2)
    p=ctx.Process(target=send,args=(lk,ev,ack,bar,q))
    p.start()
    assert ev.wait(6)
    print(lk.locked(),lk.acquire(False),lk.acquire(timeout=0.005))
    ack.set()
    print(q.get())
    bar.wait(10)
    print(q.get())
    p.join(5)
    print(p.exitcode,lk.locked(),bar.n_waiting)
    p.close()
    q.close()
    sem=ctx.BoundedSemaphore(2)
    print(sem.acquire(),sem.acquire(),sem.acquire(False),sem.get_value())
    sem.release()
    sem.release()
    try:
        sem.release()
    except ValueError:
        print('bounded')
    with ctx.RLock() as result:
        print('lock',result)
    r=ctx.RLock()
    with r:
        with r:
            print(r.locked(),r._semlock._count())
    print(r.locked())
