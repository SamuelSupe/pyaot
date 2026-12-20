import multiprocessing as mp
from multiprocessing.managers import BaseManager
import queue
import time

class Page:
    def __init__(self, value):
        self.value = value
    def read(self):
        return self.value

class Store:
    def get(self, key):
        return Page(key * 2)
    def echo(self, value):
        return value

class Server(BaseManager):
    pass
class Client(BaseManager):
    pass

Server.register("Page", callable=None, exposed=("read",), create_method=False)
Server.register("Store", Store, exposed=("get","echo"), method_to_typeid={"get":"Page"})
Client.register("Store")
Client.register("Page", callable=None, create_method=False)

def consume(gate, ready, done, lock, q, output, barrier):
    with lock:
        ready.set()
        assert gate.wait(6)
    item = q.get(timeout=6)
    output.append(item)
    q.task_done()
    i = barrier.wait(6)
    output.append(i)
    done.set()

def wake(condition, ready, state):
    with condition:
        ready.set()
        state.value = 1
        assert condition.wait_for(lambda: state.value==2, 8)
        state.value = 3

def calc(data, q):
    x = q.get(timeout=5)
    data.append(x*x)
    return len(data)

if __name__ == '__main__':
    ctx = mp.get_context('spawn')
    with ctx.Manager() as manager:
        q = manager.Queue(1)
        out = manager.list()
        lock = manager.RLock()
        ready, done, gate = (manager.Event() for _ in range(3))
        b = manager.Barrier(2)
        p = ctx.Process(target=consume,args=(gate,ready,done,lock,q,out,b))
        p.start()
        assert ready.wait(10)
        print(lock.acquire(False),lock.acquire(timeout=.03))
        gate.set()
        with lock:
            q.put(11)
        i = b.wait(8)
        q.join()
        assert done.wait(5)
        p.join(8)
        print(p.exitcode, sorted([i, *out]),b.n_waiting)
        p.close()
        try:
            q.get(timeout=.02)
        except queue.Empty:
            print('empty')
        ready.clear()
        condition = manager.Condition()
        state = manager.Value('i',0)
        p = ctx.Process(target=wake,args=(condition,ready,state))
        p.start()
        assert ready.wait(10)
        with condition:
            print(state.value)
            state.value=2
            condition.notify_all()
        p.join(10)
        print(p.exitcode, state.value)
        p.close()
        with ctx.Pool(1) as workers:
            q.put(4)
            row=manager.list()
            print(workers.apply(calc, (row, q)),list(row))
    with Server(address=('127.0.0.1',0),authkey=b'fixture',ctx=ctx) as server:
        client = Client(address=server.address,authkey=b'fixture')
        client.connect()
        store = client.Store()
        print(store.echo("local"), store.get(21).read())
