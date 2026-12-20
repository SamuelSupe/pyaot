"""Launch a fresh copy of the linked ELF, passing only selected handles."""
import io
import os
import _posixsubprocess

from . import popen_fork, spawn, util
from .context import reduction, set_spawning_popen


__all__ = ['Popen']


class _DupFd:
    def __init__(self, index):
        self.index = index

    def detach(self):
        return spawn._detach(self.index)


class Popen(popen_fork.Popen):
    method = 'spawn'
    DupFd = _DupFd

    def duplicate_for_child(self, fd):
        self._fds.append(fd)
        return len(self._fds) - 1

    def retain(self, obj):
        # Named semaphores must remain reopenable even if the caller passed
        # an otherwise temporary object as a process argument.
        self._retained.append(obj)

    def _serialize(self, obj):
        self._fds = []
        self._retained = []
        buf = io.BytesIO()
        data = spawn.get_preparation_data(obj.name)
        set_spawning_popen(self)
        try:
            from . import resource_tracker
            data['tracker_fd'] = reduction.DupFd(resource_tracker.getfd())
            reduction.dump(data, buf)
            reduction.dump(obj, buf)
        finally:
            set_spawning_popen(None)
        return buf.getvalue()

    def _launch(self, obj):
        payload = self._serialize(obj)
        self.pid, fd = _posixsubprocess.spawn_native()
        self.sentinel = fd
        self.finalizer = util.Finalize(self, os.close, (fd,))
        try:
            spawn.send_payload(fd, self._fds, payload)
        except BaseException:
            try:
                self.kill()
                self.wait()
            finally:
                self.close()
            raise
        finally:
            self._fds.clear()

    def poll(self, flag=os.WNOHANG):
        result = super().poll(flag)
        if result is not None:
            self._retained.clear()
        return result
