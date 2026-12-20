import multiprocessing as mp
from multiprocessing.managers import SyncManager

class Catalog:
    def apply(self, rows, counter, lookup):
        rows.append('item')
        counter.value += len(rows)
        lookup['count'] = counter.value
        tmp = lookup['data']
        tmp.append(99)
        return list(rows), sorted(lookup.keys()), lookup['data'], counter.value
    def take(self, gate, queue):
        gate.set()
        return queue.get(timeout=5)
    def missing(self, lookup):
        return lookup['not-found']

class Manager(SyncManager):
    pass

Manager.register('Catalog', Catalog)

def take(catalog, gate, queue, reply):
    reply.send(catalog.take(gate, queue))
    reply.close()

if __name__ == '__main__':
    with Manager() as m:
        api = m.Catalog()
        data = m.list(['alpha'])
        counter = m.Value('i', 3)
        d = m.dict({'data':[1,2]})
        print(api.apply(data, counter, d))
        print(list(data), counter.value, sorted(d.items()))
        try:
            api.missing(d)
        except KeyError as exc:
            print(exc.args)
        q = m.Queue(1)
        gate = m.Event()
        a,b = mp.Pipe()
        child = mp.Process(target=take, args=(api,gate,q,b))
        child.start()
        b.close()
        assert gate.wait(8)
        q.put([12,13])
        print(a.recv())
        a.close()
        child.join(8)
        print(child.exitcode)
        child.close()
