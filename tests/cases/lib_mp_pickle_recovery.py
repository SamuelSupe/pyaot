import concurrent.futures as futures
import mmap
import multiprocessing as mp
import pickle
import random

def fail_in_worker():
    problem = OSError(2, 'missing', 'input', None, 'output')
    problem.task = 9
    raise problem

if __name__ == "__main__":
    ctx = mp.get_context("spawn")
    gate = ctx.Semaphore(0)
    with mmap.mmap(-1, 64) as region:
        for value in (gate.acquire, gate._semlock, region):
            for protocol in (0, 2, pickle.HIGHEST_PROTOCOL):
                try:
                    pickle.dumps(value, protocol)
                except TypeError as exc:
                    print(type(exc).__name__)
                else:
                    raise AssertionError("serialized a process-local handle")
    rng = random.Random(42)
    print(pickle.loads(pickle.dumps(rng)).random() == rng.random())
    with futures.ProcessPoolExecutor(3, mp_context=ctx) as pool:
        failed = [pool.submit(gate.acquire) for _ in range(9)]
        for _ in failed:
            gate.release()
        print([type(job.exception(timeout=20)).__name__ for job in failed])
        problem = pool.submit(fail_in_worker).exception(timeout=20)
        print(type(problem).__name__, problem.args, problem.filename, problem.filename2, vars(problem))
        print(pool.submit(sum, [2, 3, 4]).result(timeout=20))
    print(len(mp.active_children()))
