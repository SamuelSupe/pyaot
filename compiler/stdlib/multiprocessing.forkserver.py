"""A private native fork server for each launching process.

The broker is a clean execution of this ELF. The original parent sends worker
handles over the authenticated startup channel, then sends arguments directly
to each worker. Only the broker reaps or signals the children it created.
"""
import atexit
import os
import signal
import sys
import warnings

from . import connection, context, process, reduction, spawn, util


__all__ = ['ensure_running', 'get_inherited_fds', 'set_forkserver_preload']


class ForkServer:
    def __init__(self):
        self._preload_modules = ['__main__']
        self._preload_on_error = 'ignore'
        self._forkserver_pid = None
        self._owner = None
        self._socket = None
        self._inherited_fds = None

    def set_forkserver_preload(self, module_names, *, on_error='ignore'):
        names = list(module_names)
        if not all(type(name) is str for name in names):
            raise TypeError('module_names must be a list of strings')
        if on_error not in ('ignore', 'warn', 'fail'):
            raise ValueError(f"on_error must be 'ignore', 'warn', or 'fail', not {on_error!r}")
        self._preload_modules = names
        self._preload_on_error = on_error

    def get_inherited_fds(self):
        return self._inherited_fds

    def _stop(self):
        pid = self._forkserver_pid
        if pid is None:
            return
        self._socket.close()
        self._socket = None
        self._forkserver_pid = None
        self._finalizer.cancel()
        if self._owner == os.getpid():
            try:
                os.waitpid(pid, 0)
            except ChildProcessError:
                pass

    def ensure_running(self):
        if self._forkserver_pid is not None:
            if self._owner != os.getpid():
                self._stop()
            else:
                try:
                    if not os.waitpid(self._forkserver_pid, os.WNOHANG)[0]:
                        return
                except ChildProcessError:
                    pass
                self._socket.close()
                self._finalizer.cancel()
                self._forkserver_pid = None
        # Worker payloads carry their own writer. Keeping a copy in the
        # broker itself would prevent the parent's tracker from stopping.
        data = spawn.get_preparation_data('ForkServer')
        pid, sock = spawn._start_helper(spawn._FORKSERVER, [])
        try:
            with connection.Connection(os.dup(sock.fileno())) as conn:
                data['authkey'] = bytes(data['authkey'])
                conn.send((data, self._preload_modules, self._preload_on_error))
                failure = conn.recv()
                if failure is not None:
                    raise failure
        except BaseException:
            sock.close()
            os.waitpid(pid, 0)
            raise
        self._forkserver_pid = pid
        self._owner = os.getpid()
        self._socket = sock
        self._finalizer = util.Finalize(None, self._stop, exitpriority=-10)

    def connect(self):
        self.ensure_running()
        parent, child = connection.Pipe()
        watcher, reporter = connection.Pipe()
        try:
            reduction.sendfds(self._socket, [child.fileno(), reporter.fileno()])
            pid = watcher.recv()
            if isinstance(pid, BaseException):
                raise pid
            return pid, parent, watcher
        except BaseException:
            parent.close()
            watcher.close()
            raise
        finally:
            child.close()
            reporter.close()


_forkserver = ForkServer()
os.register_at_fork(after_in_child=_forkserver._stop)
ensure_running = _forkserver.ensure_running
get_inherited_fds = _forkserver.get_inherited_fds
set_forkserver_preload = _forkserver.set_forkserver_preload


def _handle_preload(preload, main_path=None, sys_path=None, sys_argv=None,
                    on_error='ignore'):
    if not preload:
        return
    if sys_argv is not None:
        sys.argv[:] = sys_argv
    if sys_path is not None:
        sys.path[:] = sys_path
    for name in preload:
        try:
            # The worker initializes its linked main entry in _preload.
            # A new source file cannot replace it after compilation.
            if name == '__main__' and main_path is not None:
                raise ImportError('cannot preload an unlinked main file')
            __import__(name)
        except ImportError as exc:
            if on_error == 'fail':
                raise
            if on_error == 'warn':
                warnings.warn(f'Failed to preload module {name!r}: {exc}',
                              ImportWarning, stacklevel=2)
    util._flush_std_streams()


def _preload(data, names, on_error):
    spawn.prepare(data)
    current = process.current_process()
    current._inheriting = True
    initialized = False
    try:
        if '__main__' in names:
            try:
                spawn._init_main()
                initialized = True
            except Exception as exc:
                if on_error == 'fail':
                    raise
                if on_error == 'warn':
                    warnings.warn(f'Failed to preload __main__: {exc}', ImportWarning)
        _handle_preload(names, on_error=on_error)
    finally:
        del current._inheriting
    return initialized


def main(fd, sock, conn):
    try:
        initialized = _preload(*conn.recv())
    except Exception as exc:
        conn.send(exc)
        return
    previous_int = signal.signal(signal.SIGINT, signal.SIG_IGN)
    conn.send(None)
    children = {}
    running = True
    while running or children:
        watched = [sock] if running else []
        watched.extend(c for c in children.values() if c is not None)
        ready = connection.wait(watched, .02 if children else None)
        if running and sock in ready:
            try:
                worker, control = reduction.recvfds(sock, 2)
            except (EOFError, ConnectionResetError):
                running = False
            else:
                reporter = connection.Connection(control)
                util._flush_std_streams()
                try:
                    pid = os.fork()
                except OSError as exc:
                    reporter.send(exc)
                    reporter.close()
                else:
                    if pid == 0:
                        signal.signal(signal.SIGINT, previous_int)
                        reporter.close()
                        for inherited in children.values():
                            if inherited is not None:
                                inherited.close()
                        conn.close()
                        sock.close()
                        os.close(fd)
                        atexit._clear()
                        atexit.register(util._exit_function)
                        return spawn.spawn_main(worker, initialized=initialized)
                    children[pid] = reporter
                    try:
                        reporter.send(pid)
                    except OSError:
                        reporter.close()
                        children[pid] = None
                os.close(worker)
        for pid, channel in list(children.items()):
            if channel is not None and channel in ready:
                try:
                    sig = channel.recv()
                    if sig in (signal.SIGTERM, signal.SIGKILL, signal.SIGINT):
                        os.kill(pid, sig)
                except ProcessLookupError:
                    pass
                except (OSError, EOFError):
                    channel.close()
                    children[pid] = channel = None
            done, status = os.waitpid(pid, os.WNOHANG)
            if done:
                if channel is not None:
                    try:
                        channel.send(os.waitstatus_to_exitcode(status))
                    except OSError:
                        pass
                    channel.close()
                del children[pid]
