"""Uncontended synchronization for single-threaded standard library code.

No worker-thread entry point is exported. Detect deadlock instead of hanging
the only native execution thread.
"""


from _clock import _lock_timeout, _wait_locked
from _posixrecords import Entry as _Entry


TIMEOUT_MAX = 9223372036.0
error = RuntimeError


def _timeout(blocking, seconds):
    # Convert even on an uncontended lock or a recursive acquisition.
    if type(seconds) is int and seconds == -1:
        return -1
    ns = _lock_timeout(seconds)
    if ns == -1_000_000_000:
        return -1
    if not blocking:
        raise ValueError("can't specify a timeout for a non-blocking call")
    if ns < 0:
        raise ValueError("timeout value must be a non-negative number")
    return ns


class lock:
    __slots__ = ('_locked', '__weakref__')

    def __init__(self):
        self._locked = False

    def _at_fork_reinit(self):
        self._locked = False

    def acquire(self, blocking=True, timeout=-1):
        blocking = bool(blocking)
        ns = _timeout(blocking, timeout)
        if self._locked:
            if not blocking or ns == 0:
                return False
            if ns < 0:
                raise RuntimeError("lock would block the single execution thread")
            _wait_locked(self.locked, ns)
            if self._locked:
                return False
        self._locked = True
        return True

    def __enter__(self):
        return self.acquire()

    def __exit__(self, exc_type, exc_value, traceback, /):
        self.release()

    def release(self):
        if not self._locked:
            raise RuntimeError("release unlocked lock")
        self._locked = False

    def locked(self):
        return self._locked

    acquire_lock = acquire
    release_lock = release
    locked_lock = locked


LockType = lock


class RLock:
    __slots__ = ('_depth', '__weakref__')

    def __init__(self):
        self._depth = 0

    def acquire(self, blocking=True, timeout=-1):
        _timeout(bool(blocking), timeout)
        self._depth += 1
        return True

    def __enter__(self):
        return self.acquire()

    def __exit__(self, exc_type, exc_value, traceback, /):
        self.release()

    def release(self):
        if self._depth == 0:
            raise RuntimeError("cannot release un-acquired lock")
        self._depth -= 1

    def locked(self):
        return self._depth != 0

    def _is_owned(self):
        return self._depth != 0

    def _recursion_count(self):
        return self._depth

    def _release_save(self):
        if not self._depth:
            raise RuntimeError("cannot release un-acquired lock")
        state = self._depth, get_ident()
        self._depth = 0
        return state

    def _acquire_restore(self, state):
        self._depth, _ = state

    def _at_fork_reinit(self):
        self._depth = 0


def allocate_lock():
    return LockType()


allocate = allocate_lock


class _local:
    """One attribute dictionary suffices for the sole Python execution thread."""


def get_ident():
    from _clock import _thread_id
    return _thread_id()


get_native_id = get_ident
_get_main_thread_ident = get_ident


def _is_main_interpreter():
    return True


def stack_size(size=0, /):
    from operator import index
    if index(size):
        raise RuntimeError("setting the thread stack size is not supported")
    return 0


class _ExceptHookArgs(_Entry):
    __slots__ = ()
    n_fields = n_sequence_fields = 4
    _fields = __match_args__ = ('exc_type', 'exc_value', 'exc_traceback', 'thread')
    exc_type = property(lambda self: self[0])
    exc_value = property(lambda self: self[1])
    exc_traceback = property(lambda self: self[2])
    thread = property(lambda self: self[3])


def _excepthook(args, /):
    import sys
    if not isinstance(args, _ExceptHookArgs):
        raise TypeError("_thread.excepthook argument type must be ExceptHookArgs")
    if args.exc_type is SystemExit:
        return
    stream = sys.stderr
    if stream is None:
        stream = getattr(args.thread, '_stderr', None)
    if stream is not None:
        import traceback
        thread = get_ident() if args.thread is None else args.thread.name
        print(f"Exception in thread {thread}:", file=stream)
        traceback.print_exception(args.exc_type, args.exc_value, args.exc_traceback, file=stream)


def _count():
    # The main thread isn't part of the worker count.
    return 0


def interrupt_main(signum=2, /):
    from _signal import _interrupt_main
    _interrupt_main(signum)
