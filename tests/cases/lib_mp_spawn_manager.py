import multiprocessing as mp
from multiprocessing.managers import BaseManager, SharedMemoryManager
from multiprocessing.shared_memory import SharedMemory
ctx=mp.get_context('spawn')

def edit(k, n, rows, d, value, gate, ready):
    with gate:
        value.value += k
        n.last = 'changed'
        rows.append(k*2)
        d[k] = str(k)
        d['nested'].append(k)
    ready.set()

class Counter:
    def __init__(self, start):
        self.value = start
    def add(self, n):
        self.value += n
        return self.value

class Custom(BaseManager):
    pass

if __name__=='__main__':
    with ctx.Manager() as m:
        n=m.Namespace(label='中文')
        vals=m.list([0])
        d=m.dict(nested=m.list())
        total=m.Value('i',5)
        gate=m.Lock()
        ready=m.Event()
        jobs=[ctx.Process(target=edit,args=(k,n,vals,d,total,gate,ready)) for k in range(1,4)]
        for p in jobs:p.start()
        print(ready.wait(5))
        for p in jobs:p.join(5)
        print([p.exitcode for p in jobs],n.last,n.label,total.get())
        print(sorted(vals),sorted(d['nested']), d[2], 1 in d, len(d))
        print(sorted(d.keys(),key=str))
        try:
            print(d[42])
        except KeyError:
            print('missing key')
        mset=m.set([2,3])
        mset.add(4)
        print(sorted(mset))
        a=m.Array('i',[1,2])
        a[1]=5
        print(a[0],a[1])
    Custom.register('Counter',Counter)
    with Custom(ctx=ctx) as m:
        c=m.Counter(42)
        print(c.add(2))
    with SharedMemoryManager(ctx=ctx) as m:
        data=m.ShareableList([42,'test'])
        name=data.shm.name
        print(list(data))
        data.shm.close()
    try:
        SharedMemory(name)
    except FileNotFoundError:
        print('released')
