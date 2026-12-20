"""Process-based futures driven by readiness events on the owning thread."""
import collections
import itertools
import multiprocessing as mp
import os
from concurrent.futures import _base
from multiprocessing import pool, util


_system_limits_checked = False
_system_limited = None


def _check_system_limits():
    global _system_limits_checked, _system_limited
    if _system_limits_checked:
        if _system_limited:
            raise NotImplementedError(_system_limited)
    _system_limits_checked = True
    try:
        import multiprocessing.synchronize  # noqa: F401
    except ImportError:
        _system_limited = (
            "This Python build lacks multiprocessing.synchronize, usually due "
            "to named semaphores being unavailable on this platform."
        )
        raise NotImplementedError(_system_limited)
    try:
        nsems_max = os.sysconf("SC_SEM_NSEMS_MAX")
    except (AttributeError, ValueError):
        # sysconf not available or setting not available
        return
    if nsems_max == -1:
        # indetermined limit, assume that limit is determined
        # by available memory only
        return
    if nsems_max >= 256:
        # minimum number of semaphores available
        # according to POSIX
        return
    _system_limited = ("system provides too few semaphores (%d"
                       " available, 256 necessary)" % nsems_max)
    raise NotImplementedError(_system_limited)


_TERMINATE = 'terminate'
_KILL = 'kill'
_RemoteTraceback = pool.RemoteTraceback


class BrokenProcessPool(_base.BrokenExecutor):
    """A worker exited unexpectedly and the executor cannot accept tasks."""


def _initialize(fn, args):
    try:
        fn(*args)
    except BaseException:
        _base.LOGGER.critical('Exception in initializer:', exc_info=True)
        raise SystemExit(1) from None


def _invoke(fn, args, kwargs):
    # multiprocessing.Pool treats SystemExit and KeyboardInterrupt as worker
    # exits. Executors instead deliver exceptions raised by the task itself.
    try:
        return True, fn(*args, **kwargs)
    except BaseException as exc:
        return False, pool.ExceptionWithTraceback(exc, exc.__traceback__)


def _chunk(fn, batch):
    return [fn(*args) for args in batch]


def _flatten(batches):
    # The caller can drop each result before requesting the next one.
    # chain.from_iterable would keep the whole completed batch alive.
    for batch in batches:
        batch.reverse()
        while batch:
            yield batch.pop()


class _ProcessFuture(_base.Future):
    _process_future = True

    def __init__(self, owner):
        super().__init__()
        self._owner = owner

    def _attach_loop(self, loop):
        if self._owner is not None:
            self._owner._watch(loop)

    def done(self):
        if self._owner is not None:
            self._owner._poll()
        return super().done()

    def running(self):
        if self._owner is not None:
            self._owner._poll()
        return super().running()

    def result(self, timeout=None):
        if self._owner is not None:
            _base.wait([self], timeout)
        return super().result(0)

    def exception(self, timeout=None):
        if self._owner is not None:
            _base.wait([self], timeout)
        return super().exception(0)

    def cancel(self):
        if not super().cancel():
            return False
        if self._state == _base.CANCELLED:
            self._owner = None
            self.set_running_or_notify_cancel()
        return True


class ProcessPoolExecutor(_base.Executor):
    def __init__(self, max_workers=None, mp_context=None, initializer=None,
                 initargs=(), *, max_tasks_per_child=None):
        _check_system_limits()
        if max_workers is None:
            max_workers = os.process_cpu_count() or 1
        if max_workers <= 0:
            raise ValueError("max_workers must be greater than 0")
        if initializer is not None and not callable(initializer):
            raise TypeError("initializer must be a callable")
        if max_tasks_per_child is not None:
            if not isinstance(max_tasks_per_child, int):
                raise TypeError("max_tasks_per_child must be an integer")
            if max_tasks_per_child <= 0:
                raise ValueError("max_tasks_per_child must be >= 1")
            if mp_context is not None and mp_context.get_start_method() == 'fork':
                raise ValueError("max_tasks_per_child is incompatible with an explicit fork context")
        if mp_context is None:
            mp_context = mp.get_context('spawn' if max_tasks_per_child is not None else None)
        self._mp_context = mp_context
        self._max_workers = max_workers
        self._max_tasks_per_child = max_tasks_per_child
        self._initializer = _initialize if initializer is not None else None
        self._initargs = (initializer, initargs) if initializer is not None else ()
        self._pending = collections.deque()
        self._active = set()
        self._idle_workers = 0
        self._readers = {}
        self._pool = None
        self._exiting = None
        self._broken = None
        self._shutdown = False

    @property
    def _processes(self):
        if self._pool is None:
            return {}
        return {child.pid: child for child in self._pool._pool}

    def _failure(self):
        exc = BrokenProcessPool(self._broken)
        if self._pool is not None and self._pool._failure:
            exc.__cause__ = _RemoteTraceback(self._pool._failure)
        return exc

    def submit(self, fn, /, *args, **kwargs):
        self._poll()
        if self._broken:
            raise BrokenProcessPool(self._broken)
        if self._shutdown:
            raise RuntimeError('cannot schedule new futures after shutdown')
        if self._pool is None:
            self._pool = pool.Pool(self._max_workers, self._initializer,
                                   self._initargs, self._max_tasks_per_child,
                                   self._mp_context, _daemon=False,
                                   _lazy=self._mp_context.get_start_method() != 'fork')
            self._idle_workers = len(self._pool._pool)
        future = _ProcessFuture(self)
        self._pending.append((future, fn, args, kwargs))
        self._dispatch()
        return future

    def _dispatch(self):
        # Keep unsent calls cancellable. Once shutdown(wait=False) returns,
        # all non-cancelled work must progress even without further calls.
        while self._pending and (self._shutdown or len(self._active) <= self._max_workers):
            future, fn, args, kwargs = self._pending.popleft()
            if future.cancelled() or not future.set_running_or_notify_cancel():
                continue
            # A worker advertises availability by sending back a result.
            # Rejecting a call locally (e.g. a pickle failure) sends no work
            # to a worker and must not be mistaken for a worker completion.
            if self._idle_workers and self._pool._pool:
                self._idle_workers -= 1
            elif len(self._pool._pool) < self._max_workers:
                try:
                    self._pool._start()
                except Exception as exc:
                    self._broken = f'Could not start worker: {exc}'
                    self._pool._failure = self._broken
                    self._pool.terminate()
                    future._owner = None
                    future.set_exception(self._failure())
                    self._fail_pending()
                    break
            self._active.add(future)
            result = pool.ApplyResult(self._pool,
                lambda pair, f=future: self._returned(f, pair),
                lambda exc, f=future: self._finish(f, False, exc))
            self._pool._submit(result, 0, _invoke, (fn, args, kwargs), {})
        if self._active:
            if self._exiting is None:
                self._exiting = util.Finalize(None, self.shutdown, exitpriority=20)
        elif self._exiting is not None:
            self._exiting.cancel()
            self._exiting = None

    def _returned(self, future, pair):
        self._idle_workers = min(len(self._pool._pool), self._idle_workers + 1)
        self._finish(future, *pair)

    def _finish(self, future, ok, value):
        self._active.discard(future)
        future._owner = None
        if self._pool._state == pool.TERMINATE:
            self._broken = self._broken or 'A process in the process pool terminated abruptly'
            future.set_exception(self._failure())
        elif ok:
            future.set_result(value)
        else:
            future.set_exception(value)

    def _descriptors(self):
        if self._active and not self._broken:
            return self._pool._descriptors()
        return []

    def _watch(self, loop):
        old = self._readers.get(loop, set())
        if loop.is_closed():
            self._readers.pop(loop, None)
            return
        current = set(self._descriptors())
        for fd in old - current:
            loop.remove_reader(fd)
        for fd in current - old:
            loop.add_reader(fd, self._poll)
        if current:
            self._readers[loop] = current
        else:
            self._readers.pop(loop, None)

    def _fail_pending(self):
        while self._pending:
            future = self._pending.popleft()[0]
            if not future.cancelled():
                future._owner = None
                future.set_exception(self._failure())

    def _poll(self):
        if self._pool is None:
            return
        if self._active and not self._broken:
            try:
                self._pool._poll()
            except mp.ProcessError as exc:
                self._broken = str(exc)
        if self._broken:
            self._fail_pending()
        self._dispatch()
        for loop in list(self._readers):
            self._watch(loop)
        if self._shutdown and not self._active:
            self._pool.close()
            self._pool.join()

    def map(self, fn, *iterables, timeout=None, chunksize=1, buffersize=None):
        if chunksize < 1:
            raise ValueError("chunksize must be >= 1")
        batches = itertools.batched(zip(*iterables), chunksize)
        groups = super().map(_chunk, itertools.repeat(fn), batches,
                             timeout=timeout, buffersize=buffersize)
        return _flatten(groups)

    def shutdown(self, wait=True, *, cancel_futures=False):
        self._shutdown = True
        if cancel_futures:
            while self._pending:
                self._pending.popleft()[0].cancel()
        self._poll()
        if wait and self._active:
            _base.wait(self._active.copy())
            self._poll()

    def _force_shutdown(self, operation):
        if operation not in (_TERMINATE, _KILL):
            raise ValueError(f'Invalid shutdown operation: {operation}')
        self._shutdown = True
        if self._pool is not None and not self._pool._joined:
            self._broken = 'The process pool has been stopped'
            if operation == _KILL:
                for child in self._pool._pool:
                    if child.is_alive():
                        child.kill()
            self._pool.terminate()
            self._poll()

    def terminate_workers(self):
        self._force_shutdown(operation=_TERMINATE)

    def kill_workers(self):
        self._force_shutdown(operation=_KILL)
