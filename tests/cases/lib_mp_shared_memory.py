from multiprocessing import get_context
from multiprocessing.shared_memory import SharedMemory, ShareableList

def child(name, listname):
    part = SharedMemory(name, track=False)
    arr = ShareableList(name=listname)
    try:
        part.buf[:5] = b'HELLO'
        arr[0] += 1
        arr[1] = '中'
        arr[-1] = False
    finally:
        part.close()
        arr.shm.close()

if __name__ == '__main__':
    block = SharedMemory(create=True, size=128)
    arr = ShareableList([3, 'abc', b'foo', 2.5, None])
    try:
        block.buf[:6] = b'hello!'
        try:
            SharedMemory(block.name, create=True, size=16)
        except FileExistsError:
            print('exclusive')
        p = get_context('fork').Process(target=child, args=(block.name, arr.shm.name))
        p.start()
        p.join(8)
        print(p.exitcode, block.size, bytes(block.buf[:6]))
        print(list(arr),arr.count(False),arr.index(2.5))
        peer = SharedMemory(block.name, track=False)
        peer.buf[5] = 63
        block.unlink()
        print(bytes(block.buf[:6]), bytes(peer.buf[:6]))
        peer.close()
        try:
            SharedMemory(block.name, track=False)
        except FileNotFoundError:
            print('unlinked')
    finally:
        block.close()
        try:
            block.unlink()
        except FileNotFoundError:
            pass
        arr.shm.close()
        arr.shm.unlink()
