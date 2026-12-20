import multiprocessing as mp
import os
import sys

marker = "fresh"

def worker(tx, parent):
    try:
        tx.send((os.getpid() != parent, mp.parent_process().pid == parent,
                 __name__, sys.modules["__main__"] is sys.modules["__mp_main__"],
                 marker, mp.get_start_method()))
    finally:
        tx.close()

if __name__ == "__main__":
    marker = "changed"
    ctx = mp.get_context("spawn")
    rx, tx = ctx.Pipe(duplex=False)
    child = ctx.Process(target=worker, args=(tx, os.getpid()))
    child.start()
    tx.close()
    try:
        if not rx.poll(20):
            raise TimeoutError("worker did not answer")
        print(rx.recv())
        child.join(20)
        print(child.exitcode, marker)
    finally:
        rx.close()
        if child.is_alive():
            child.terminate()
            child.join()
        child.close()
