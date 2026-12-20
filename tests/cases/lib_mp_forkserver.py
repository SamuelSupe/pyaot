import multiprocessing as mp
import os
import sys
from multiprocessing.managers import ValueProxy, DictProxy, ListProxy, SetProxy

token = "clean"

class Record:
    def __init__(self, name):
        self.name = name

def sender(tx, rx, q, values, counter, event):
    assert token == 'clean'
    assert __name__ == '__mp_main__'
    assert sys.modules['__main__'] is sys.modules['__mp_main__']
    assert mp.parent_process().pid != os.getppid()
    assert mp.get_start_method() == 'forkserver'
    value = rx.recv()
    q.put(Record(value.name + '/done'))
    values[1] += 7
    counter.value += 3
    event.set()
    tx.send((__name__, token, mp.current_process().name, len(sys.argv)))
    tx.close()

def child():
    print('worker', __name__, token, mp.get_start_method())

def die():
    raise SystemExit(9)

def main():
    global token
    token = 'parent'
    ctx = mp.get_context('forkserver')
    for proxy in (ValueProxy, ListProxy, DictProxy, SetProxy):
        assert proxy[int].__origin__ is proxy
    c = ctx.Process(target=child)
    c.start()
    c.join(12)
    print('exit',c.exitcode)
    c.close()
    q = ctx.Queue(2)
    a, b = ctx.Pipe()
    v = ctx.Array('i',[5,6,7])
    n = ctx.Value('i',12)
    flag = ctx.Event()
    c = ctx.Process(target=sender,args=(b,b,q,v,n,flag),name="new")
    c.start()
    b.close()
    a.send(Record('data'))
    assert flag.wait(12)
    print(a.recv())
    print(q.get(timeout=3).name, v[:], n.value, token)
    c.join(10)
    print(c.exitcode, c.is_alive(), mp.active_children())
    c.close()
    q.close()
    a.close()
    d = ctx.Process(target=die)
    d.start()
    d.join(10)
    print('system exit', d.exitcode)
    d.close()

if __name__=='__main__':
    main()
