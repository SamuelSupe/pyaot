#
# Module implementing queues
#
# multiprocessing/queues.py
#
# Copyright (c) 2006-2008, R Oudkerk
# Licensed to PSF under a Contributor Agreement.
#

__all__ = ['Queue', 'SimpleQueue', 'JoinableQueue']

import _process_sem
import errno
import fcntl
import math
import mmap
import operator
import os
import select
import struct
import sys
import time
import types

from contextlib import contextmanager
from queue import Empty, Full
from . import connection, context

_ForkingPickler = context.reduction.ForkingPickler
_header = struct.Struct('=QQQQ')
_state_size = 1 + 2 * _header.size
_files = ('_file', '_cursors', '_readable', '_writable')
_size = struct.Struct('=Q')


def _write(fd, offset, data):
    while data:
        count = os.pwrite(fd, data, offset)
        if not count:
            raise OSError('short write to process queue')
        offset += count
        data = data[count:]


def _read(fd, offset, size):
    parts = []
    while size:
        part = os.pread(fd, size, offset)
        if not part:
            raise EOFError('truncated process queue record')
        parts.append(part)
        size -= len(part)
        offset += len(part)
    return b''.join(parts)


def _event():
    fd = os.eventfd(0, os.EFD_NONBLOCK | os.EFD_CLOEXEC)
    return os.fdopen(fd, 'r+b', buffering=0)


def _get_deadline(block, timeout):
    if not block:
        # The reader lock still converts an explicit timeout on a try-lock.
        if timeout is not None:
            _process_sem.timeout(timeout)
        return 0
    if timeout is None:
        return None
    now = time.monotonic()
    end = now + timeout
    _process_sem.timeout(timeout)
    # NaN would make every expiry comparison false during lock contention.
    if math.isnan(end):
        raise ValueError("cannot convert float NaN to integer")
    if end == math.inf:
        raise OverflowError("cannot convert float infinity to integer")
    if end - now >= (1 << 63) / 1e9:
        raise OverflowError("timestamp out of range for C PyTime_t")
    return end


def _put_deadline(block, timeout):
    # CPython reserves capacity with SemLock.acquire(). Even an immediate
    # attempt converts a supplied timeout, before pickling the item.
    blocking = bool(block)
    seconds = None if timeout is None else _process_sem.timeout(timeout)
    if not blocking or seconds == 0:
        return 0
    if seconds is None:
        return None
    return time.monotonic() + seconds


def _remaining(deadline):
    # A semaphore's absolute time_t limit only matters if it has to wait.
    if deadline >= 1 << 63:
        raise OSError(errno.EINVAL, os.strerror(errno.EINVAL))
    return deadline - time.monotonic()


def _lock(fd, deadline, unavailable):
    # POSIX record locks are per process, including on an inherited memfd.
    # The kernel releases the lock if a pool terminates the owner.
    if deadline is None:
        fcntl.lockf(fd, fcntl.LOCK_EX)
        return
    while True:
        try:
            fcntl.lockf(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return
        except (BlockingIOError, PermissionError):
            remaining = _remaining(deadline)
            if remaining <= 0:
                raise unavailable from None
            time.sleep(min(0.001, remaining))


class Queue:
    """FIFO shared by processes.

    A memfd holds length-prefixed records in a ring. A separate shared
    mapping holds the cursor, occupied bytes, capacity and count. Processes
    may be forked before or after a put, including a put larger than a pipe.
    No feeder thread executes Python or owns references to queued objects.
    """

    def __init__(self, maxsize=0, *, ctx):
        from .synchronize import SEM_VALUE_MAX
        self._maxsize = operator.index(maxsize) if maxsize > 0 else SEM_VALUE_MAX
        if self._maxsize > SEM_VALUE_MAX:
            raise OverflowError("Python int too large to convert to C int")
        self._fork_context = ctx.get_start_method() == 'fork'
        self._owner = None
        self._readable = _event()
        self._writable = _event()
        # A second anonymous file allows spawn to attach to the same header.
        # The records file can grow without invalidating this fixed mapping.
        fd = os.memfd_create('pyaot-cursors', os.MFD_CLOEXEC)
        self._cursors = os.fdopen(fd, 'r+b', buffering=0)
        os.ftruncate(fd, _state_size)
        self._state = mmap.mmap(fd, _state_size)
        fd = os.memfd_create('pyaot-queue', os.MFD_CLOEXEC)
        self._file = os.fdopen(fd, 'r+b', buffering=0)
        self._closed = False
        self._writer_pid = None
        self._raise_pickle_error = False

    def __getstate__(self):
        context.assert_spawning(self)
        self._check_open()
        from .synchronize import _check_spawn_context
        _check_spawn_context(self._fork_context)
        state = vars(self).copy()
        del state['_state']
        for key in _files:
            state[key] = context.reduction.DupFd(state[key].fileno())
        return state

    def __setstate__(self, state):
        for key in _files:
            state[key] = os.fdopen(state[key].detach(), 'r+b', buffering=0)
        self.__dict__.update(state)
        self._state = mmap.mmap(self._cursors.fileno(), _state_size)

    __class_getitem__ = classmethod(types.GenericAlias)

    def _check_open(self):
        if self._closed:
            raise ValueError(f'Queue {self!r} is closed')

    def _snapshot(self):
        start = 1 + self._state[0] * _header.size
        return _header.unpack(self._state[start:start + _header.size])

    def _commit(self, head, used, capacity, count, signal):
        # An interrupted writer must leave the previous header readable.
        # Notify before switching the active copy. A spurious wake is safe
        # because waiters must check the count again under the same lock.
        slot = 1 - self._state[0]
        start = 1 + slot * _header.size
        self._state[start:start + _header.size] = _header.pack(head, used, capacity, count)
        if signal is not None:
            os.eventfd_write(signal.fileno(), 1)
        self._state[0] = slot

    @contextmanager
    def _locked(self, deadline, unavailable):
        # A signal handler runs in the same process and could otherwise
        # acquire and then release the lock belonging to an outer operation.
        pid = os.getpid()
        if self._owner == pid:
            raise unavailable
        fd = self._cursors.fileno()
        self._owner = pid
        try:
            _lock(fd, deadline, unavailable)
            try:
                yield
            finally:
                fcntl.lockf(fd, fcntl.LOCK_UN)
        finally:
            self._owner = None

    @contextmanager
    def _access(self, writing, deadline):
        event = (self._writable if writing else self._readable).fileno()
        unavailable = Full if writing else Empty
        while True:
            with self._locked(deadline, unavailable):
                count = self._snapshot()[3]
                available = count < self._maxsize if writing else count > 0
                if available:
                    yield
                    return
                if deadline is not None and _remaining(deadline) <= 0:
                    raise unavailable
                # Only drain an obsolete notification while the predicate
                # is false and no peer can publish a new transition.
                try:
                    os.eventfd_read(event)
                except BlockingIOError:
                    pass
            waiter = select.poll()
            waiter.register(event, select.POLLIN)
            remaining = None if deadline is None else _remaining(deadline) * 1000
            if remaining is not None and remaining <= 0:
                raise unavailable
            if remaining is not None and remaining > 2147483647:
                # poll takes a signed 32-bit millisecond count. Recheck the
                # queue and original deadline between long waits.
                waiter.poll(2147483647)
            elif not waiter.poll(remaining):
                raise unavailable

    def _append(self, record):
        fd = self._file.fileno()
        head, used, capacity, count = self._snapshot()
        if used + len(record) > capacity:
            new_size = max(65536, capacity * 2, used + len(record))
            os.ftruncate(fd, new_size)
            # Copy the wrapped prefix and commit the new modulus before
            # reusing any byte of the old prefix for the new record.
            wrapped = head + used - capacity
            offset = 0
            while offset < wrapped:
                chunk = _read(fd, offset, min(1 << 20, wrapped - offset))
                _write(fd, capacity + offset, chunk)
                offset += len(chunk)
            capacity = new_size
            self._commit(head, used, capacity, count, None)
        start = (head + used) % capacity
        first = min(capacity - start, len(record))
        _write(fd, start, record[:first])
        _write(fd, 0, record[first:])
        self._commit(head, used + len(record), capacity, count + 1,
                     self._readable if count == 0 else None)

    def _pop(self):
        fd = self._file.fileno()
        head, used, capacity, count = self._snapshot()

        def read_at(start, length):
            first = min(capacity - start, length)
            return _read(fd, start, first) + _read(fd, 0, length - first)

        size, = _size.unpack(read_at(head, _size.size))
        if size + _size.size > used:
            raise EOFError('invalid process queue record length')
        data = read_at((head + _size.size) % capacity, size)
        consumed = size + _size.size
        head = (head + consumed) % capacity if used > consumed else 0
        self._commit(head, used - consumed, capacity, count - 1,
                     self._writable if count == self._maxsize else None)
        return data

    def put(self, obj, block=True, timeout=None):
        self._check_open()
        deadline = _put_deadline(block, timeout)
        if self.full():
            with self._access(True, deadline):
                pass
        self._writer_pid = os.getpid()
        try:
            data = bytes(_ForkingPickler.dumps(obj))
        except BaseException as exc:
            if self._raise_pickle_error or not isinstance(exc, Exception):
                raise
            self._on_queue_feeder_error(exc, obj)
            return
        # Pickling can invoke application code, so recheck capacity after it.
        with self._access(True, deadline):
            self._append(_size.pack(len(data)) + data)
            self._published()

    @staticmethod
    def _on_queue_feeder_error(exc, obj):
        import traceback
        traceback.print_exc()

    def _published(self):
        pass

    def get(self, block=True, timeout=None):
        self._check_open()
        with self._access(False, _get_deadline(block, timeout)):
            data = self._pop()
        return _ForkingPickler.loads(data)

    def put_nowait(self, obj):
        self.put(obj, False)

    def get_nowait(self):
        return self.get(False)

    def qsize(self):
        return self._closed_count if self._closed else self._snapshot()[3]

    def empty(self):
        if self._closed and self._writer_pid == os.getpid():
            raise OSError('handle is closed')
        return self.qsize() == 0

    def full(self):
        return self.qsize() >= self._maxsize

    def close(self):
        if not self._closed:
            self._closed_count = self.qsize()
            self._closed = True
            self._state.close()
            for key in _files:
                getattr(self, key).close()

    def join_thread(self):
        if not self._closed:
            raise AssertionError(f'Queue {self!r} not closed')

    def cancel_join_thread(self):
        # Records are fully written when put() returns.
        return None

    _terminate_broken = close


class JoinableQueue(Queue):
    def __init__(self, maxsize=0, *, ctx):
        super().__init__(maxsize, ctx=ctx)
        self._unfinished_tasks = ctx.Semaphore(0)
        self._cond = ctx.Condition()

    def _published(self):
        with self._cond:
            self._unfinished_tasks.release()

    def task_done(self):
        with self._cond:
            if not self._unfinished_tasks.acquire(False):
                raise ValueError('task_done() called too many times')
            if self._unfinished_tasks.get_value() == 0:
                self._cond.notify_all()

    def join(self):
        with self._cond:
            while self._unfinished_tasks.get_value() != 0:
                self._cond.wait()


class SimpleQueue(object):

    def __init__(self, *, ctx):
        self._reader, self._writer = connection.Pipe(duplex=False)
        self._rlock = ctx.Lock()
        self._poll = self._reader.poll
        if sys.platform == 'win32':
            self._wlock = None
        else:
            self._wlock = ctx.Lock()

    def close(self):
        self._reader.close()
        self._writer.close()

    def empty(self):
        return not self._poll()

    def __getstate__(self):
        context.assert_spawning(self)
        return (self._reader, self._writer, self._rlock, self._wlock)

    def __setstate__(self, state):
        (self._reader, self._writer, self._rlock, self._wlock) = state
        self._poll = self._reader.poll

    def get(self):
        with self._rlock:
            res = self._reader.recv_bytes()
        # unserialize the data after having released the lock
        return _ForkingPickler.loads(res)

    def put(self, obj):
        # serialize the data before acquiring the lock
        obj = _ForkingPickler.dumps(obj)
        if self._wlock is None:
            # writes to a message oriented win32 pipe are atomic
            self._writer.send_bytes(obj)
        else:
            with self._wlock:
                self._writer.send_bytes(obj)

    __class_getitem__ = classmethod(types.GenericAlias)
