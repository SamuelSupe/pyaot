"""Readiness-driven service loop for multiprocessing.managers.

A blocked proxy request keeps its own generator frame. Other connections can
release the lock, publish a value or signal the event that it is waiting on.
The identity of an RLock owner is the client connection, not the server thread.
"""
import queue
import threading
import time
from traceback import format_exc
from . import connection, process


def serve(server):
    listener = server.listener._listener._socket
    clients = server._clients
    pending = {}
    active = set()

    def drop(client):
        clients.discard(client)
        job = pending.pop(client, None)
        if job is not None:
            job.close()
        client.close()

    def step(nested=False):
        # A custom server method may call another proxy on this manager.
        # While that call waits, continue accepting its producer's requests
        # without resuming the generator already on the stack.
        others = clients - active
        ready = connection.wait([listener, *others],
                                .01 if pending or nested else None)
        for client in ready:
            if client is listener:
                try:
                    c = server.listener.accept()
                except OSError:
                    continue
                server.handle_request(c)
                continue
            if client not in clients:
                continue
            try:
                request = client.recv()
            except (EOFError, OSError):
                drop(client)
                continue
            if client in pending:
                # The protocol has exactly one outstanding call per client.
                drop(client)
                continue
            pending[client] = server.serve_client(client, request)

        for client, job in list(pending.items()):
            if client in active or pending.get(client) is not job:
                continue
            active.add(client)
            try:
                next(job)
                continue
            except StopIteration as done:
                reply = done.value
            except Exception:
                reply = '#TRACEBACK', format_exc()
            finally:
                active.remove(client)
            del pending[client]
            try:
                try:
                    client.send(reply)
                except (TypeError, ValueError, AttributeError):
                    client.send(('#UNSERIALIZABLE', format_exc()))
            except (OSError, EOFError):
                drop(client)

    def local(client, request):
        job = server.serve_client(client, request)
        try:
            while not server.stop_event.is_set():
                try:
                    next(job)
                except StopIteration as done:
                    return done.value
                step(nested=True)
            raise EOFError('manager stopped during a nested request')
        finally:
            job.close()

    server._local_request = local
    try:
        while not server.stop_event.is_set():
            step()
    finally:
        del server._local_request
        for job in pending.values():
            job.close()


def _until(timeout):
    return None if timeout is None else time.monotonic() + timeout


def _expired(deadline):
    return deadline is not None and time.monotonic() >= deadline


class Lock:
    recursive = False

    def __init__(self):
        self.owner = None
        self.depth = 0

    def locked(self):
        return bool(self.depth)

    def acquire(self, client, blocking=True, timeout=-1):
        if timeout != -1 and not blocking:
            raise ValueError("can't specify a timeout for a non-blocking call")
        if timeout < 0 and timeout != -1:
            raise ValueError("timeout value must be positive")
        deadline = _until(None if timeout == -1 else timeout)
        while self.depth and not (self.recursive and self.owner is client):
            if not blocking or _expired(deadline):
                return False
            yield
        self.owner = client
        self.depth += 1
        return True

    def release(self, client):
        if not self.depth or self.recursive and self.owner is not client:
            raise RuntimeError("cannot release un-acquired lock")
        self.depth -= 1
        if not self.depth:
            self.owner = None


class RLock(Lock):
    recursive = True


class Event:
    def __init__(self):
        self.flag = False
        self.generation = 0

    def is_set(self):
        return self.flag

    def set(self):
        self.flag = True
        self.generation += 1

    def clear(self):
        self.flag = False

    def wait(self, timeout=None):
        deadline = _until(timeout)
        start = self.generation
        while not self.flag and start == self.generation:
            if _expired(deadline):
                return False
            yield
        return True


class Condition:
    def __init__(self, lock=None):
        if lock is not None and getattr(lock, '_owned_by_manager', False):
            server = process.current_process()._manager_server
            lock = server.id_to_obj[lock._id][0]
        self.lock = RLock() if lock is None else lock
        self.waiters = []

    def locked(self):
        return self.lock.locked()

    def acquire(self, client, *args, **kwargs):
        return self.lock.acquire(client, *args, **kwargs)

    def release(self, client):
        return self.lock.release(client)

    def _check(self, client):
        if self.lock.owner is not client:
            raise RuntimeError("cannot use condition on un-acquired lock")

    def wait(self, client, timeout=None):
        self._check(client)
        deadline = _until(timeout)
        depth = self.lock.depth
        self.lock.depth = 0
        self.lock.owner = None
        self.waiters.append(client)
        try:
            while client in self.waiters and not _expired(deadline):
                yield
            notified = client not in self.waiters
        finally:
            if client in self.waiters:
                self.waiters.remove(client)
        yield from self.lock.acquire(client)
        self.lock.depth = depth
        return notified

    def notify(self, client, n=1):
        self._check(client)
        del self.waiters[:max(0, n)]

    def notify_all(self, client):
        self.notify(client, len(self.waiters))


class Barrier:
    def __init__(self, parties, action=None, timeout=None):
        if parties < 1:
            raise ValueError("parties must be a positive integer")
        self.parties = parties
        self.action = action
        self.timeout = timeout
        self.reset()

    def _cycle(self, broken):
        self.generation[0] = broken
        self.generation = [None]
        self.n_waiting = 0

    def reset(self):
        self.generation = getattr(self, 'generation', [None])
        self._cycle(True)
        self.broken = False

    def abort(self):
        self._cycle(True)
        self.broken = True

    def wait(self, timeout=None):
        if self.broken:
            raise threading.BrokenBarrierError
        deadline = _until(self.timeout if timeout is None else timeout)
        generation = self.generation
        index = self.n_waiting
        self.n_waiting += 1
        if self.n_waiting == self.parties:
            try:
                if self.action is not None:
                    self.action()
            except BaseException:
                self.abort()
                raise
            self._cycle(False)
        while generation[0] is None:
            if _expired(deadline):
                self.abort()
                break
            yield
        if generation[0]:
            raise threading.BrokenBarrierError
        return index


def _queue(obj, method, item=None, block=True, timeout=None):
    if block and timeout is not None and timeout < 0:
        raise ValueError("'timeout' must be a non-negative number")
    deadline = _until(timeout)
    while True:
        try:
            if method == 'get':
                return obj.get_nowait()
            return obj.put_nowait(item)
        except (queue.Empty, queue.Full):
            if not block or _expired(deadline):
                raise
        yield


def _semaphore(obj, blocking=True, timeout=None):
    if not blocking and timeout is not None:
        raise ValueError("can't specify timeout for non-blocking acquire")
    deadline = _until(timeout)
    while not obj.acquire(False):
        if not blocking or _expired(deadline):
            return False
        yield
    return True


def _join(queue):
    while queue.unfinished_tasks:
        yield


def invoke(client, obj, method, args, kwargs):
    """Return (needs_polling, result). Ordinary calls stay out of generators.

    In particular an iterator proxy must send the original StopIteration
    across the connection. Escaping a generator would turn it into RuntimeError.
    """
    if isinstance(obj, (Lock, Condition)) and method != 'locked':
        result = getattr(obj, method)(client, *args, **kwargs)
        return method in ('acquire', 'wait'), result
    if isinstance(obj, (Event, Barrier)) and method == 'wait':
        return True, obj.wait(*args, **kwargs)
    if isinstance(obj, threading.Semaphore) and method == 'acquire':
        return True, _semaphore(obj, *args, **kwargs)
    if isinstance(obj, queue.Queue):
        if method == 'get':
            return True, _queue(obj, method, None, *args, **kwargs)
        if method == 'put':
            return True, _queue(obj, method, *args, **kwargs)
        if method == 'join':
            return True, _join(obj)
    return False, getattr(obj, method)(*args, **kwargs)
