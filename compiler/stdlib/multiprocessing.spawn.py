"""Reconstruct a multiprocessing child in a newly started native image."""
import io
import os
import socket
import sys
import types

from . import context, process, reduction
from .connection import Connection

__all__ = ['freeze_support', 'set_executable', 'get_executable',
           'get_preparation_data', 'prepare', 'spawn_main']

# Descriptors passed by the kernel are indexed only while unpickling the
# Process. Each detach transfers exactly one handle to its receiving object.
_received = []
# Frame globals and weak references may still belong to an earlier main
# module after the linked entry is rebound to __mp_main__.
old_main_modules = []
_CHUNK = 128


def get_executable():
    return os.fsencode(sys.executable)


def set_executable(exe):
    if os.fsdecode(exe) != sys.executable:
        raise ValueError("multiprocessing workers must use the linked executable")


def freeze_support():
    # The native entry point consumes the private worker protocol.
    pass


def get_preparation_data(name):
    if getattr(process.current_process(), '_inheriting', False):
        raise RuntimeError(
            "An attempt has been made to start a new process before the "
            "current process has finished its bootstrapping phase. "
            "Protect process creation with if __name__ == '__main__':"
        )
    from . import util
    paths = list(sys.path)
    if '' in paths:
        paths[paths.index('')] = process.ORIGINAL_DIR
    data = dict(name=name, authkey=process.current_process().authkey,
                sys_path=paths, sys_argv=list(sys.argv),
                orig_dir=process.ORIGINAL_DIR, directory=os.getcwd(),
                log_to_stderr=util._log_to_stderr,
                start_method=context._default_context.get_start_method(allow_none=True))
    if util._logger is not None:
        data['log_level'] = util._logger.getEffectiveLevel()
    return data


def prepare(data):
    if 'tracker_fd' in data:
        from .resource_tracker import _resource_tracker
        _resource_tracker._fd = data['tracker_fd'].detach()
    proc = process.current_process()
    proc.name = data['name']
    proc.authkey = data['authkey']
    sys.path[:] = data['sys_path']
    sys.argv[:] = data['sys_argv']
    os.chdir(data['directory'])
    process.ORIGINAL_DIR = data['orig_dir']
    context._default_context.set_start_method(data['start_method'], force=True)
    from . import util
    if data['log_to_stderr'] and not util._log_to_stderr:
        util.log_to_stderr()
    if 'log_level' in data:
        util.get_logger().setLevel(data['log_level'])


def _init_main():
    from importlib import _find_spec, _run_linked
    from _native_importlib import _entry_module
    spec = _find_spec('__main__')
    current = sys.modules.get('__main__')
    if current is not None:
        old_main_modules.append(current)
    module = types.ModuleType('__mp_main__')
    sys.modules['__main__'] = sys.modules['__mp_main__'] = module
    # A package's __main__ is often an unconditional application launcher.
    # Workers import their targets from the defining modules instead.
    if _entry_module == '__main__' or spec.name.endswith('.__main__'):
        return
    if spec.name == '__main__':
        module.__package__ = module.__spec__ = None
    else:
        if spec.parent:
            __import__(spec.parent)
        module.__package__ = spec.parent
        module.__spec__ = spec
        module.__cached__ = None
    module.__loader__ = spec.loader
    module.__file__ = spec.origin
    _run_linked(spec.loader.get_code(spec.name), vars(module))


def _detach(index):
    fd = _received[index]
    if fd is None:
        raise ValueError("descriptor already detached")
    _received[index] = None
    return fd


def _load(data, descriptors, initialized):
    _received[:] = descriptors
    proc = process.current_process()
    proc._inheriting = True
    try:
        buf = io.BytesIO(data)
        prepare(reduction.pickle.load(buf))
        if not initialized:
            _init_main()
        return reduction.pickle.load(buf)
    finally:
        del proc._inheriting
        for fd in _received:
            if fd is not None:
                os.close(fd)
        _received.clear()


_FORKSERVER = 0xffff_ffff
_TRACKER = 0xffff_fffe
_SHARER = 0xffff_fffd


def _start_helper(kind, fds):
    """Hand a clean native helper its private descriptors before returning."""
    import _posixsubprocess
    pid, fd = _posixsubprocess.spawn_native(kind == _FORKSERVER)
    sock = None
    try:
        sock = socket.socket(fileno=fd)
        # Private process channels have the same blocking contract as Pipe.
        # The application may have changed socket.setdefaulttimeout().
        sock.setblocking(True)
        if sock.recv(1) != b'R':
            raise RuntimeError('multiprocessing helper startup failed')
        with Connection(os.dup(fd)) as conn:
            conn.send_bytes(kind.to_bytes(4, 'big'))
        if fds:
            reduction.sendfds(sock, fds)
        return pid, sock
    except BaseException:
        if sock is None:
            os.close(fd)
        else:
            sock.close()
        os.waitpid(pid, 0)
        raise


def send_payload(fd, fds, data):
    with socket.fromfd(fd, socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.setblocking(True)
        if sock.recv(1) != b'R':
            raise RuntimeError('worker failed to initialize')
        with Connection(os.dup(fd)) as conn:
            conn.send_bytes(len(fds).to_bytes(4, 'big'))
            for i in range(0, len(fds), _CHUNK):
                reduction.sendfds(sock, fds[i:i + _CHUNK])
            conn.send_bytes(data)


def spawn_main(fd, *, initialized=False):
    with socket.fromfd(fd, socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.setblocking(True)
        sock.sendall(b'R')
        with Connection(os.dup(fd)) as conn:
            count = int.from_bytes(conn.recv_bytes(4), 'big')
            if count == _SHARER:
                from . import resource_sharer
                return resource_sharer.main(sock, conn)
            if count == _TRACKER:
                from . import resource_tracker
                pipe, = reduction.recvfds(sock, 1)
                return resource_tracker.main(pipe, ready=sock)
            if count == _FORKSERVER:
                from . import forkserver
                return forkserver.main(fd, sock, conn)
            descriptors = []
            while len(descriptors) < count:
                descriptors.extend(reduction.recvfds(sock, min(_CHUNK, count - len(descriptors))))
            payload = conn.recv_bytes()
    obj = _load(payload, descriptors, initialized)
    raise SystemExit(obj._bootstrap(parent_sentinel=fd))
