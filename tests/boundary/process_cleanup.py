import multiprocessing as mp
from multiprocessing import resource_tracker as rt, forkserver
from multiprocessing.shared_memory import SharedMemory
import os
import signal
import time

def create(c):
    block = SharedMemory(create=True, size=16)
    lock = mp.get_context('spawn').Lock()
    c.send((block.name, lock._semlock.name, rt._resource_tracker._pid))
    time.sleep(25)

def run():
    rt.ensure_running()
    tracker = rt._resource_tracker
    pids = set()
    for name in ['spawn', 'forkserver', 'fork']:
        ctx = mp.get_context(name)
        a,b = ctx.Pipe()
        p = ctx.Process(target=create, args=(b,))
        p.start()
        b.close()
        shmname,semname,pid = a.recv()
        assert pid is None
        paths = ('/dev/shm/'+shmname, '/dev/shm/sem.'+semname.lstrip('/'))
        p.kill()
        p.join(5)
        assert p.exitcode == -signal.SIGKILL
        p.close()
        a.close()
        assert all(os.path.exists(path) for path in paths)
        pids.update(paths)
        print(name, len(pids), flush=True)
    forkserver._forkserver._stop()
    os.kill(tracker._pid, signal.SIGTERM)
    tracker._stop(wait_timeout=3)
    assert not tracker._waitpid_timed_out and tracker._exitcode == 1
    print('stopped', len(pids))
    assert not any(os.path.exists(path) for path in pids)
    # Drop a tracked object without an unregister and reuse the same name.
    first = SharedMemory(create=True, size=5)
    os.unlink('/dev/shm/' + first.name)
    second = SharedMemory(first.name, create=True, size=7, track=False)
    try:
        tracker._stop(wait_timeout=3)
        assert tracker._exitcode == 0
        assert os.path.getsize('/dev/shm/' + first.name) == 7
        print('preserved replacement')
    finally:
        first.close()
        second.close()
        second.unlink()

if __name__ == '__main__':
    run()
