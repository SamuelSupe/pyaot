import multiprocessing as mp
from concurrent.futures import ProcessPoolExecutor
from multiprocessing import resource_tracker, forkserver
from multiprocessing.managers import SharedMemoryManager
from multiprocessing.shared_memory import SharedMemory
import os

def method():
    return mp.get_start_method(), __name__, os.getpid()

def transform(block):
    block[0] += 6
    block[1] = 'beta'
    info = resource_tracker._resource_tracker
    assert info._pid is None and info.getfd() >= 0

def run():
    mp.freeze_support()
    print(mp.get_start_method(allow_none=True))
    print(mp.get_all_start_methods(), mp.get_start_method())
    with ProcessPoolExecutor(1) as workers:
        print(workers.submit(method).result(timeout=12)[:2])
    with ProcessPoolExecutor(1, max_tasks_per_child=1) as workers:
        a = workers.submit(method).result(timeout=12)
        b = workers.submit(method).result(timeout=12)
        print(a[:2], b[:2], a[2] != b[2])
    with SharedMemoryManager() as mgr:
        block = mgr.ShareableList([1, 'alpha'])
        name = block.shm.name
        p = mp.Process(target=transform, args=(block,))
        p.start()
        p.join(12)
        print(p.exitcode, list(block))
        p.close()
        block.shm.close()
    try:
        SharedMemory(name=name, track=False)
    except FileNotFoundError:
        print('released')
    forkserver._forkserver._stop()
    tracker = resource_tracker._resource_tracker
    tracker._stop(wait_timeout=5)
    print(tracker._exitcode, tracker._waitpid_timed_out)

if __name__ == '__main__':
    run()
