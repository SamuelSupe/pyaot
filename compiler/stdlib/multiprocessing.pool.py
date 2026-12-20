#
# Module providing the `Pool` class for managing a process pool
#
# multiprocessing/pool.py
#
# Copyright (c) 2006-2008, R Oudkerk
# Licensed to PSF under a Contributor Agreement.
#

__all__ = ['Pool']

#
# Imports
#

import collections
import itertools
import os
import queue
import time
import traceback
import types
import warnings

# If threading is available then ThreadPool should be provided.  Therefore
# we avoid top-level imports which are liable to fail on some systems.
from . import util
from . import get_context, TimeoutError, ProcessError

#
# Constants representing the state of a pool
#

INIT = "INIT"
RUN = "RUN"
CLOSE = "CLOSE"
TERMINATE = "TERMINATE"

#
# Miscellaneous
#

job_counter = itertools.count()

def mapstar(args):
    return list(map(*args))

def starmapstar(args):
    return list(itertools.starmap(args[0], args[1]))

#
# Hack to embed stringification of remote traceback in local traceback
#

class RemoteTraceback(Exception):
    def __init__(self, tb):
        self.tb = tb
    def __str__(self):
        return self.tb

class ExceptionWithTraceback:
    def __init__(self, exc, tb):
        tb = traceback.format_exception(type(exc), exc, tb)
        tb = ''.join(tb)
        self.exc = exc
        self.tb = '\n"""\n%s"""' % tb
    def __reduce__(self):
        return rebuild_exc, (self.exc, self.tb)

def rebuild_exc(exc, tb):
    exc.__cause__ = RemoteTraceback(tb)
    return exc

#
# Code run by worker processes
#

class MaybeEncodingError(Exception):
    """Wraps possible unpickleable errors, so they can be
    safely sent through the socket."""

    def __init__(self, exc, value):
        self.exc = repr(exc)
        self.value = repr(value)
        super(MaybeEncodingError, self).__init__(self.exc, self.value)

    def __str__(self):
        return "Error sending result: '%s'. Reason: '%s'" % (self.value,
                                                             self.exc)

    def __repr__(self):
        return "<%s: %s>" % (self.__class__.__name__, self)


class _Wakeup:
    def __init__(self, fd):
        self.fd = fd

    def __getstate__(self):
        from .reduction import DupFd
        return DupFd(self.fd)

    def __setstate__(self, state):
        self.fd = state.detach()


def worker(inbox, outbox, initializer, initargs, limit, wakeup, executor=False):
    wakeup = wakeup.fd
    if initializer is not None:
        initializer(*initargs)
    completed = 0
    while limit is None or completed < limit:
        item = inbox.get()
        if item is None:
            return
        job, index, function, args, kwds = item
        try:
            result = True, function(*args, **kwds)
        except Exception as exc:
            result = False, ExceptionWithTraceback(exc, exc.__traceback__)
        try:
            outbox.put((job, index, result))
        except Exception as exc:
            failure = (ExceptionWithTraceback(exc, exc.__traceback__) if executor
                       else MaybeEncodingError(exc, result[1]))
            outbox.put((job, index, (False, failure)))
        os.eventfd_write(wakeup, 1)
        item = function = args = kwds = result = None
        completed += 1
    outbox.put((None, os.getpid(), None))
    os.eventfd_write(wakeup, 1)


def _terminate(processes, inbox, outbox, wakeup):
    for child in processes:
        if child.is_alive():
            child.terminate()
    for child in processes:
        if hasattr(child, 'kill'):
            child.join(1)
            if not child.is_alive():
                continue
            child.kill()
        child.join()
    processes.clear()
    inbox.close()
    outbox.close()
    os.close(wakeup)


class Pool:
    """Process worker pool. Only the caller executes Python result callbacks.

    The workers make independent progress. The owner dispatches completions
    when it submits, polls, waits, consumes an iterator, or joins the pool.
    Both queues can hold results larger than a pipe without a feeder thread.
    """
    def __init__(self, processes=None, initializer=None, initargs=(),
                 maxtasksperchild=None, context=None, *, _daemon=True, _lazy=False):
        self._state = INIT
        self._ctx = context or get_context()
        if processes is None:
            processes = os.process_cpu_count() or 1
        if processes < 1:
            raise ValueError('Number of processes must be at least 1')
        if maxtasksperchild is not None and (
                not isinstance(maxtasksperchild, int) or maxtasksperchild <= 0):
            raise ValueError('maxtasksperchild must be a positive int or None')
        if initializer is not None and not callable(initializer):
            raise TypeError('initializer must be a callable')
        self._processes = processes
        self._daemon = _daemon
        self._initializer = initializer
        self._initargs = initargs
        self._maxtasksperchild = maxtasksperchild
        self._inqueue = self._ctx.Queue()
        self._outqueue = self._ctx.Queue()
        # Jobs and results must resolve their waiting AsyncResult on a
        # serialization failure. Ordinary public queues use the feeder hook.
        self._inqueue._raise_pickle_error = self._outqueue._raise_pickle_error = True
        self._pool = []
        self._cache = {}
        self._owner = os.getpid()
        self._failure = None
        self._wakeup = os.eventfd(0, os.EFD_NONBLOCK | os.EFD_CLOEXEC)
        self._joined = False
        self._terminate = util.Finalize(self, _terminate,
            (self._pool, self._inqueue, self._outqueue, self._wakeup), exitpriority=15)
        try:
            for _ in range(1 if _lazy else processes):
                self._start()
        except BaseException:
            self.terminate()
            raise
        self._state = RUN

    def __del__(self):
        if getattr(self, '_state', INIT) == RUN and self._owner == os.getpid():
            warnings.warn(f'unclosed running multiprocessing pool {self!r}',
                          ResourceWarning, source=self)

    def _repopulate_pool(self):
        self._check_running()
        self._poll()
        for _ in range(self._processes - len(self._pool)):
            self._start()

    def _start(self):
        p = self._ctx.Process(target=worker, args=(
            self._inqueue, self._outqueue, self._initializer,
            self._initargs, self._maxtasksperchild, _Wakeup(self._wakeup),
            not self._daemon))
        p.name = p.name.replace('Process', 'PoolWorker')
        p.daemon = self._daemon
        p.start()
        self._pool.append(p)

    def _check_running(self):
        if self._state != RUN:
            raise ValueError('Pool not running')
        if self._owner != os.getpid():
            raise RuntimeError('pool belongs to its creating process')

    def _submit(self, job, index, function, args, kwds):
        try:
            self._inqueue.put((job._job, index, function, args, kwds))
        except Exception as exc:
            job._set(index, (False, exc))

    def _retire(self, pid):
        for child in self._pool:
            if child.pid == pid:
                self._pool.remove(child)
                child.join()
                child.close()
                if self._state == RUN or self._cache:
                    try:
                        self._start()
                    except Exception as exc:
                        self._fail(f'Could not replace worker: {exc}')
                return

    def _fail(self, message):
        self._failure = message
        self.terminate()
        raise ProcessError(message)

    def _pump(self, timeout):
        if self._state == TERMINATE:
            raise ValueError('Pool not running')
        try:
            if timeout is not None and timeout <= 0:
                message = self._outqueue.get_nowait()
            else:
                message = self._outqueue.get(timeout=0.1 if timeout is None else min(0.1, timeout))
        except queue.Empty:
            for p in self._pool:
                if (p.exitcode is not None and (p.exitcode or self._state == RUN)
                        and self._outqueue.empty()):
                    self._fail(f'Process {p.pid} terminated abruptly with exit code {p.exitcode}')
            return False
        except (Exception, SystemExit) as exc:
            self._fail(f'Could not read result from worker: {exc!r}')
        job, index, result = message
        if job is None:
            self._retire(index)
        elif job in self._cache:
            self._cache[job]._set(index, result)
        return True

    def _descriptors(self):
        if self._joined or self._state == TERMINATE:
            return []
        return [self._wakeup] + [p.sentinel for p in self._pool
                                 if self._state == RUN or p.exitcode is None]

    def _poll(self):
        if self._joined or self._state == TERMINATE:
            return
        # Drain the event counter before the queue. A concurrent completion
        # is then either consumed here or leaves a new readiness notification.
        try:
            os.eventfd_read(self._wakeup)
        except BlockingIOError:
            pass
        while self._cache and not self._joined and self._pump(0):
            pass

    def apply(self, func, args=(), kwds=None):
        return self.apply_async(func, args, kwds).get()

    def apply_async(self, func, args=(), kwds=None, callback=None,
                    error_callback=None):
        self._check_running()
        self._poll()
        result = ApplyResult(self, callback, error_callback)
        self._submit(result, 0, func, args, {} if kwds is None else kwds)
        return result

    def map(self, func, iterable, chunksize=None):
        return self.map_async(func, iterable, chunksize).get()

    def starmap(self, func, iterable, chunksize=None):
        return self.starmap_async(func, iterable, chunksize).get()

    def map_async(self, func, iterable, chunksize=None, callback=None,
                  error_callback=None):
        return self._map_async(func, iterable, mapstar, chunksize, callback, error_callback)

    def starmap_async(self, func, iterable, chunksize=None, callback=None,
                      error_callback=None):
        return self._map_async(func, iterable, starmapstar, chunksize, callback, error_callback)

    def _map_async(self, func, iterable, mapper, chunksize, callback, error_callback):
        self._check_running()
        self._poll()
        values = list(iterable)
        if chunksize is None:
            chunksize = max(1, (len(values) + 4*self._processes - 1) // (4*self._processes))
        if chunksize < 1:
            raise ValueError('chunksize must be positive')
        chunks = range(0, len(values), chunksize)
        result = MapResult(self, callback, error_callback, len(chunks))
        for i, start in enumerate(chunks):
            self._submit(result, i, mapper, ((func, values[start:start+chunksize]),), {})
        return result

    def imap(self, func, iterable, chunksize=1):
        return IMapIterator(self, func, iterable, chunksize)

    def imap_unordered(self, func, iterable, chunksize=1):
        return IMapUnorderedIterator(self, func, iterable, chunksize)

    def close(self):
        if self._state == RUN:
            self._state = CLOSE
            for _ in self._pool:
                self._inqueue.put(None)

    def terminate(self):
        self._state = TERMINATE
        self._terminate()
        self._inqueue = self._outqueue = None
        self._joined = True
        for result in list(self._cache.values()):
            result._finish(False, ProcessError('pool terminated'))

    def join(self):
        if self._state == RUN:
            raise ValueError('Pool is still running')
        if self._state == TERMINATE or self._joined:
            return
        while self._cache:
            self._pump(None)
        for child in self._pool:
            child.join()
            child.close()
        self._pool.clear()
        self._terminate.cancel()
        self._inqueue.close()
        self._outqueue.close()
        # Queue.close ends I/O. Drop the remaining references to its
        # locks as well, even if the closed executor stays reachable.
        self._inqueue = self._outqueue = None
        os.close(self._wakeup)
        self._joined = True

    def __enter__(self):
        self._check_running()
        return self

    def __exit__(self, *exc):
        self.terminate()

    def __reduce__(self):
        raise NotImplementedError('pool objects cannot be passed between processes or pickled')

    def __repr__(self):
        return f'<{self.__class__.__module__}.{self.__class__.__qualname__} state={self._state} pool_size={len(self._pool)}>'

    __class_getitem__ = classmethod(types.GenericAlias)


class ApplyResult:
    def __init__(self, pool, callback, error_callback):
        self._pool = pool
        self._callback = callback
        self._error_callback = error_callback
        self._job = next(job_counter)
        pool._cache[self._job] = self

    def _set(self, index, result):
        self._finish(*result)

    def _finish(self, success, value):
        self._success = success
        self._value = value
        self._pool._cache.pop(self._job, None)
        self._pool = None
        handler = self._callback if success else self._error_callback
        if handler is not None:
            handler(value)

    def ready(self):
        if self._pool is not None:
            self._pool._poll()
        return self._pool is None

    def successful(self):
        if not self.ready():
            raise ValueError(f'{self!r} not ready')
        return self._success

    def wait(self, timeout=None):
        if timeout is not None:
            deadline = time.monotonic() + timeout
        while not self.ready():
            left = None if timeout is None else deadline - time.monotonic()
            if left is not None and left <= 0:
                break
            self._pool._pump(left)

    def get(self, timeout=None):
        self.wait(timeout)
        if self._pool is not None:
            raise TimeoutError
        if self._success:
            return self._value
        raise self._value

    __class_getitem__ = classmethod(types.GenericAlias)


AsyncResult = ApplyResult


class MapResult(ApplyResult):
    def __init__(self, pool, callback, error_callback, count):
        super().__init__(pool, callback, error_callback)
        self._remaining = count
        self._chunks = [None] * count
        self._error = None
        if not count:
            self._finish(True, [])

    def _set(self, index, result):
        success, value = result
        if success:
            self._chunks[index] = value
        elif self._error is None:
            self._error = value
        self._remaining -= 1
        if self._remaining == 0:
            if self._error is None:
                self._finish(True, list(itertools.chain.from_iterable(self._chunks)))
            else:
                self._finish(False, self._error)
            self._chunks.clear()


class IMapIterator:
    _unordered = False

    def __init__(self, pool, func, iterable, chunksize):
        pool._check_running()
        if chunksize < 1:
            raise ValueError('chunksize must be positive')
        self._pool = pool
        self._func = func
        self._it = iter(iterable)
        self._size = chunksize
        self._pending = collections.deque()
        self._results = collections.deque()
        self._error = None
        self._fill()

    def _fill(self):
        # Bounded prefetch lets an infinite source feed a finite result stream.
        while self._it is not None and len(self._pending) < 2*self._pool._processes:
            try:
                group = tuple(itertools.islice(self._it, self._size))
            except Exception as exc:
                self._it = None
                self._error = exc
                break
            if not group:
                self._it = None
                break
            self._pending.append(self._pool.apply_async(mapstar, ((self._func, group),)))

    def __iter__(self):
        return self

    def __next__(self):
        return self.next()

    def next(self, timeout=None):
        if not self._results:
            if not self._pending:
                if self._error is not None:
                    error, self._error = self._error, None
                    raise error
                raise StopIteration
            deadline = None if timeout is None else time.monotonic() + timeout
            while True:
                if self._unordered:
                    completed = next((job for job in self._pending if job.ready()), None)
                else:
                    completed = self._pending[0] if self._pending[0].ready() else None
                if completed is not None:
                    break
                left = None if deadline is None else deadline - time.monotonic()
                if left is not None and left <= 0:
                    raise TimeoutError
                self._pool._pump(left)
            self._pending.remove(completed)
            self._fill()
            self._results.extend(completed.get())
        return self._results.popleft()


class IMapUnorderedIterator(IMapIterator):
    _unordered = True
