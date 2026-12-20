"""One-use descriptor transfers after a POSIX worker has started.

The sender can be busy or blocked in application code when the receiver
unpickles a socket. A small copy of this native executable holds the
descriptors until a peer with the family's authkey redeems its token.
"""
import os
import signal
import time

from . import connection, context, process, reduction, spawn, util

__all__ = ['DupFd', 'stop']


class DupFd:
    def __init__(self, fd):
        self._id = _resource_sharer.register(fd)

    def detach(self):
        address, token = self._id
        with connection.Client(address, authkey=process.current_process().authkey) as peer:
            peer.send_bytes(token)
            return reduction.recv_handle(peer)


class _ResourceSharer:
    def __init__(self):
        self._socket = None
        self._pid = None
        self._address = None

    def _clear(self):
        # A forked process starts its own service on demand. Keeping a
        # duplicate writer open would delay the original service's EOF.
        if self._socket is not None:
            self._socket.close()
            self._socket = None
            self._address = None
            self._pid = None
            self._finalizer.cancel()

    def register(self, fd):
        fresh = self._socket is None
        if fresh:
            self._pid, self._socket = spawn._start_helper(spawn._SHARER, [fd])
            self._finalizer = util.Finalize(None, self.stop, (3,), exitpriority=-20)
        try:
            if not fresh:
                reduction.sendfds(self._socket, [fd])
            with connection.Connection(os.dup(self._socket.fileno())) as conn:
                if fresh:
                    conn.send_bytes(bytes(process.current_process().authkey))
                    self._address = conn.recv()
                token = conn.recv_bytes(32)
                return self._address, token
        except BaseException:
            self.stop(1)
            raise

    def stop(self, timeout=None):
        pid = self._pid
        if pid is None:
            return
        self._clear()
        try:
            if timeout is not None:
                deadline = time.monotonic() + timeout
                while time.monotonic() < deadline:
                    if os.waitpid(pid, os.WNOHANG)[0]:
                        return
                    time.sleep(.005)
                os.kill(pid, signal.SIGTERM)
            os.waitpid(pid, 0)
        except ChildProcessError:
            pass


_resource_sharer = _ResourceSharer()
os.register_at_fork(after_in_child=_resource_sharer._clear)
stop = _resource_sharer.stop


def main(sock, conn):
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    held = {}

    def receive():
        fd, = reduction.recvfds(sock, 1)
        token = os.urandom(32)
        held[token] = fd
        return token

    try:
        token = receive()
        key = conn.recv_bytes()
        with connection.Listener(family='AF_UNIX', backlog=128, authkey=key) as listener:
            incoming = listener._listener._socket
            conn.send(listener.address)
            conn.send_bytes(token)
            while True:
                ready = connection.wait([sock, incoming])
                if sock in ready:
                    try:
                        conn.send_bytes(receive())
                    except (EOFError, OSError):
                        return
                if incoming in ready:
                    try:
                        with listener.accept() as peer:
                            token = peer.recv_bytes(32)
                            fd = held.pop(token, None)
                            if fd is not None:
                                try:
                                    reduction.send_handle(peer, fd, None)
                                finally:
                                    os.close(fd)
                    except (context.AuthenticationError, EOFError, OSError):
                        continue
    finally:
        for fd in held.values():
            os.close(fd)
