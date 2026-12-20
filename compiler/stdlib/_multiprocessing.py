"""Process synchronization over the platform's POSIX semaphores."""
import operator
import os
import _process_sem

sem_unlink = _process_sem.unlink
flags = {'HAVE_SEM_OPEN': 1, 'HAVE_SEM_TIMEDWAIT': 1}


class SemLock:
    SEM_VALUE_MAX = 2147483647

    def __init__(self, kind, value, maxvalue, name, unlink):
        self._configure(kind, maxvalue)
        self._sem = _process_sem.create(name, operator.index(value), bool(unlink))
        self.name = None if unlink else name

    def __reduce__(self):
        # Only the synchronize wrapper may rebuild this during process startup.
        # A raw handle is meaningful solely in the process which opened it.
        raise TypeError("cannot pickle '_multiprocessing.SemLock' object")

    def _configure(self, kind, maxvalue):
        self.kind = operator.index(kind)
        self.maxvalue = operator.index(maxvalue)
        if self.kind not in (0, 1):
            raise ValueError('unrecognized kind')
        self._after_fork()

    @classmethod
    def _rebuild(cls, handle, kind, maxvalue, name):
        # Never turn an integer supplied by application code into a pointer.
        if name is None:
            raise ValueError('unnamed semaphores must be inherited through fork')
        obj = cls.__new__(cls)
        obj._configure(kind, maxvalue)
        obj._sem = _process_sem.reopen(name)
        obj.name = name
        return obj

    @property
    def handle(self):
        return id(self._sem)

    def _after_fork(self):
        self._owner = None
        self._depth = 0

    def _count(self):
        return self._depth

    def _is_mine(self):
        return self._depth > 0 and self._owner == os.getpid()

    def _is_zero(self):
        return self._get_value() == 0

    def _get_value(self):
        return _process_sem.value(self._sem)

    def acquire(self, block=True, timeout=None):
        if self.kind == 0 and self._is_mine():
            self._depth += 1
            return True
        if not _process_sem.acquire(self._sem, block, timeout):
            return False
        self._owner = os.getpid()
        self._depth += 1
        return True

    def release(self):
        if self.kind == 0:
            if not self._is_mine():
                raise AssertionError('attempt to release recursive lock not owned by thread')
            if self._depth > 1:
                self._depth -= 1
                return
        _process_sem.release(self._sem, self.maxvalue)
        self._depth -= 1

    def __enter__(self):
        return self.acquire()

    def __exit__(self, *exc):
        self.release()
