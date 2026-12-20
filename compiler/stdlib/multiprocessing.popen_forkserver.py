"""Child lifecycle and exit status relayed by the native fork server."""
import os
from . import forkserver, popen_spawn_posix, spawn, util


__all__ = ['Popen']


def _close(parent, watcher):
    parent.close()
    watcher.close()


class Popen(popen_spawn_posix.Popen):
    method = 'forkserver'

    def _launch(self, obj):
        payload = self._serialize(obj)
        self.pid, parent, self._watcher = forkserver._forkserver.connect()
        self.sentinel = self._watcher.fileno()
        self.finalizer = util.Finalize(self, _close, (parent, self._watcher))
        try:
            spawn.send_payload(parent.fileno(), self._fds, payload)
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
        if self.returncode is None:
            if flag & os.WNOHANG and not self._watcher.poll():
                return None
            try:
                self.returncode = self._watcher.recv()
            except (OSError, EOFError):
                self.returncode = 255
            self._retained.clear()
        return self.returncode

    def _send_signal(self, sig):
        if self.returncode is None:
            try:
                self._watcher.send(int(sig))
            except OSError:
                if self.wait(.1) is None:
                    raise
