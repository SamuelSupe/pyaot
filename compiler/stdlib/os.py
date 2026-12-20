"""Linux operating system layer for statically linked native programs."""
import sys as _sys
import builtins as _builtins
import stat as _stat
from posix import *
import posix as _posix
from posix import _exit
import posixpath as path
from abc import ABC as _ABC, abstractmethod as _abstractmethod

_sys.modules['os.path'] = path
extsep = '.'
supports_fd = {execve, stat, statvfs, listdir, chmod, chown, utime, pathconf, chdir, truncate, statx}
supports_dir_fd = {open, stat, statx, lstat, mkdir, mkfifo, mknod, unlink, rmdir, rename, readlink, chmod, chown,
                   link, symlink, utime, access}
supports_effective_ids = {access}
supports_follow_symlinks = {stat, statx, access, utime, link, chown}
supports_bytes_environ = True
from _collections_abc import Mapping as _Mapping, MutableMapping as _MutableMapping


# Adapted from CPython 3.15.3 Lib/os.py. Both views share the original bytes.
class _Environ(_MutableMapping):
    def __init__(self, data, encodekey, decodekey, encodevalue, decodevalue):
        self.encodekey = encodekey
        self.decodekey = decodekey
        self.encodevalue = encodevalue
        self.decodevalue = decodevalue
        self._data = data

    def __getitem__(self, key):
        try:
            value = self._data[self.encodekey(key)]
        except KeyError:
            # raise KeyError with the original key value
            raise KeyError(key) from None
        return self.decodevalue(value)

    def __setitem__(self, key, value):
        key = self.encodekey(key)
        value = self.encodevalue(value)
        putenv(key, value)
        self._data[key] = value

    def __delitem__(self, key):
        encodedkey = self.encodekey(key)
        unsetenv(encodedkey)
        try:
            del self._data[encodedkey]
        except KeyError:
            # raise KeyError with the original key value
            raise KeyError(key) from None

    def __iter__(self):
        # list() from dict object is an atomic operation
        keys = list(self._data)
        for key in keys:
            yield self.decodekey(key)

    def __len__(self):
        return len(self._data)

    def __repr__(self):
        formatted_items = ", ".join(
            f"{self.decodekey(key)!r}: {self.decodevalue(value)!r}"
            for key, value in self._data.items()
        )
        return f"environ({{{formatted_items}}})"

    def copy(self):
        return dict(self)

    def setdefault(self, key, value):
        if key not in self:
            self[key] = value
        return self[key]

    def __ior__(self, other):
        self.update(other)
        return self

    def __or__(self, other):
        if not isinstance(other, _Mapping):
            return NotImplemented
        new = dict(self)
        new.update(other)
        return new

    def __ror__(self, other):
        if not isinstance(other, _Mapping):
            return NotImplemented
        new = dict(other)
        new.update(self)
        return new


def _env_encode(value):
    if not isinstance(value, str):
        raise TypeError("str expected, not %s" % type(value).__name__)
    return value.encode("utf-8", "surrogateescape")


def _env_bytes(value):
    if not isinstance(value, bytes):
        raise TypeError("bytes expected, not %s" % type(value).__name__)
    return value


environb = _Environ(environ, _env_bytes, bytes, _env_bytes, bytes)
environ = _Environ(environb._data, _env_encode, fsdecode, _env_encode, fsdecode)


def reload_environ():
    new_data = _posix._create_environ()
    environ._data.clear()
    environ._data.update(new_data)


def _fspath(path):
    """Return the path representation of a path-like object.

    If str or bytes is passed in, it is returned unchanged. Otherwise the
    os.PathLike interface is used to get the path representation. If the
    path representation is not str or bytes, TypeError is raised. If the
    provided path is not str, bytes, or os.PathLike, TypeError is raised.
    """
    if isinstance(path, (str, bytes)):
        return path

    # Work from the object's type to match method resolution of other magic
    # methods.
    path_type = type(path)
    try:
        path_repr = path_type.__fspath__(path)
    except AttributeError:
        if hasattr(path_type, '__fspath__'):
            raise
        else:
            raise TypeError("expected str, bytes or os.PathLike object, "
                            "not " + path_type.__name__)
    except TypeError:
        if path_type.__fspath__ is None:
            raise TypeError("expected str, bytes or os.PathLike object, "
                            "not " + path_type.__name__) from None
        else:
            raise
    if isinstance(path_repr, (str, bytes)):
        return path_repr
    else:
        raise TypeError("expected {}.__fspath__() to return str or bytes, "
                        "not {}".format(path_type.__name__,
                                        type(path_repr).__name__))


class PathLike(_ABC):
    __slots__ = ()

    def __class_getitem__(cls, key):
        from types import GenericAlias
        return GenericAlias(cls, key)

    @_abstractmethod
    def __fspath__(self):
        raise NotImplementedError

    @classmethod
    def __subclasshook__(cls, candidate):
        if cls is PathLike and hasattr(candidate, '__fspath__'):
            return True
        return NotImplemented



class DirEntry(PathLike):
    __slots__ = ('name', 'path', '_fd', '_inode', '_cache')

    def __init__(self, root, entry, inode):
        self._inode = inode
        self.name = entry
        self._fd = root if isinstance(root, int) else None
        self.path = entry if self._fd is not None else path.join(root, entry)
        self._cache = {}

    def __fspath__(self):
        return self.path

    def __repr__(self):
        return f'<DirEntry {self.name!r}>'

    def stat(self, *, follow_symlinks=True):
        if follow_symlinks not in self._cache:
            self._cache[follow_symlinks] = stat(self.path, dir_fd=self._fd,
                                               follow_symlinks=follow_symlinks)
        return self._cache[follow_symlinks]

    def _type(self, predicate, follow_symlinks):
        try:
            return predicate(self.stat(follow_symlinks=follow_symlinks).st_mode)
        except FileNotFoundError:
            return False

    def is_dir(self, *, follow_symlinks=True):
        return self._type(_stat.S_ISDIR, follow_symlinks)

    def is_file(self, *, follow_symlinks=True):
        return self._type(_stat.S_ISREG, follow_symlinks)

    def is_symlink(self):
        return self._type(_stat.S_ISLNK, False)

    def is_junction(self):
        return False

    def inode(self):
        if self._inode is not None:
            return self._inode
        return self.stat(follow_symlinks=False).st_ino

    def __reduce__(self):
        raise TypeError("cannot pickle 'posix.DirEntry' object")


class ScandirIterator:
    def __init__(self, root):
        self._root = root
        self._names = iter(_posix.scandir_names(root))

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def close(self):
        self._names = None

    def __iter__(self):
        return self

    def __next__(self):
        if self._names is None:
            raise StopIteration
        try:
            name, inode = next(self._names)
        except StopIteration:
            self.close()
            raise
        return DirEntry(self._root, name, inode)

    def __del__(self):
        if getattr(self, '_names', None) is not None:
            self.close()
            import warnings
            warnings.warn(f'unclosed scandir iterator {self!r}', ResourceWarning, source=self)

    def __reduce__(self):
        raise TypeError("cannot pickle 'posix.ScandirIterator' object")


def scandir(path=None):
    if path is None:
        path = '.'
    if not isinstance(path, int):
        path = fspath(path)
    return ScandirIterator(path)


supports_fd.add(scandir)
_walk_symlinks_as_files = object()


def walk(top, topdown=True, onerror=None, followlinks=False):
    _sys.audit('os.walk', top, topdown, onerror, followlinks)
    stack = [fspath(top)]
    while stack:
        root = stack.pop()
        if isinstance(root, tuple):
            yield root
            continue
        dirs, files = [], []
        try:
            with scandir(root) as entries:
                for entry in entries:
                    try:
                        isdir = entry.is_dir(follow_symlinks=followlinks is not _walk_symlinks_as_files)
                    except OSError:
                        isdir = False
                    (dirs if isdir else files).append(entry.name)
        except OSError as exc:
            if onerror is not None:
                onerror(exc)
            continue
        if topdown:
            yield root, dirs, files
        else:
            stack.append((root, dirs, files))
        for item in reversed(dirs):
            dest = path.join(root, item)
            if followlinks or not path.islink(dest):
                stack.append(dest)


def makedirs(name, mode=0o777, exist_ok=False, *, parent_mode=None):
    head, tail = path.split(name)
    if not tail:
        head, tail = path.split(head)
    if head and tail and not path.exists(head):
        try:
            makedirs(head, 0o777 if parent_mode is None else parent_mode, exist_ok, parent_mode=parent_mode)
        except FileExistsError:
            pass
        if tail in ('.', b'.'):
            return
    try:
        mkdir(name, mode)
    except OSError:
        if not exist_ok or not path.isdir(name):
            raise


def removedirs(name):
    rmdir(name)
    head, tail = path.split(name)
    if not tail:
        head, tail = path.split(head)
    while head and tail:
        try:
            rmdir(head)
        except OSError:
            break
        head, tail = path.split(head)


def renames(old, new):
    head, tail = path.split(new)
    if head and tail and not path.exists(head):
        makedirs(head)
    rename(old, new)
    head, tail = path.split(old)
    if head and tail:
        try:
            removedirs(head)
        except OSError:
            pass


def fdopen(fd, mode='r', buffering=-1, encoding=None, *args, **kwargs):
    if not isinstance(fd, int):
        raise TypeError("invalid fd type")
    return _builtins.open(fd, mode, buffering, encoding, *args, **kwargs)


def getenv(key, default=None):
    return environ.get(key,default)


def getenvb(key, default=None):
    return environb.get(key, default)


def get_exec_path(env=None):
    values = environ if env is None else env
    try:
        value = values.get('PATH')
    except TypeError:
        value = None
    try:
        binary = values[b'PATH']
    except (KeyError, TypeError):
        pass
    else:
        if value is not None:
            raise ValueError("env cannot contain 'PATH' and b'PATH' keys")
        value = binary
    return (defpath if value is None else fsdecode(value)).split(pathsep)


# exec* path search follows CPython 3.15.3 Lib/os.py.
def execl(file, *args):
    """execl(file, *args)

    Execute the executable file with argument list args, replacing the
    current process. """
    execv(file, args)

def execle(file, *args):
    """execle(file, *args, env)

    Execute the executable file with argument list args and
    environment env, replacing the current process. """
    env = args[-1]
    execve(file, args[:-1], env)

def execlp(file, *args):
    """execlp(file, *args)

    Execute the executable file (which is searched for along $PATH)
    with argument list args, replacing the current process. """
    execvp(file, args)

def execlpe(file, *args):
    """execlpe(file, *args, env)

    Execute the executable file (which is searched for along $PATH)
    with argument list args and environment env, replacing the current
    process. """
    env = args[-1]
    execvpe(file, args[:-1], env)

def execvp(file, args):
    """execvp(file, args)

    Execute the executable file (which is searched for along $PATH)
    with argument list args, replacing the current process.
    args may be a list or tuple of strings. """
    _execvpe(file, args)

def execvpe(file, args, env):
    """execvpe(file, args, env)

    Execute the executable file (which is searched for along $PATH)
    with argument list args and environment env, replacing the
    current process.
    args may be a list or tuple of strings. """
    _execvpe(file, args, env)


def _execvpe(file, args, env=None):
    if env is not None:
        exec_func = execve
        argrest = (args, env)
    else:
        exec_func = execv
        argrest = (args,)
        env = environ

    if path.dirname(file):
        exec_func(file, *argrest)
        return
    saved_exc = None
    path_list = get_exec_path(env)
    if name != 'nt':
        file = fsencode(file)
        path_list = map(fsencode, path_list)
    for dir in path_list:
        fullname = path.join(dir, file)
        try:
            exec_func(fullname, *argrest)
        except (FileNotFoundError, NotADirectoryError) as e:
            last_exc = e
        except OSError as e:
            last_exc = e
            if saved_exc is None:
                saved_exc = e
    if saved_exc is not None:
        raise saved_exc
    raise last_exc


P_WAIT = 0
P_NOWAIT = P_NOWAITO = 1


def _spawn(mode, file, args, env, search, *, terminal=None):
    if not isinstance(args, (tuple, list)):
        raise TypeError('argv must be a tuple or a list')
    if not args or not args[0]:
        raise ValueError('argv first element cannot be empty')
    if search and not path.dirname(file):
        name = fsencode(file)
        candidates = [path.join(fsencode(d), name) for d in get_exec_path(env)]
    else:
        candidates = [file]
    pid = _posix._spawn_exec(candidates, args, env, terminal)
    if mode == P_NOWAIT:
        return pid
    while True:
        _, status = waitpid(pid, 0)
        if not WIFSTOPPED(status):
            return waitstatus_to_exitcode(status)


def spawnv(mode, file, args):
    return _spawn(mode, file, args, None, False)


def spawnve(mode, file, args, env):
    return _spawn(mode, file, args, env, False)


def spawnvp(mode, file, args):
    return _spawn(mode, file, args, None, True)


def spawnvpe(mode, file, args, env):
    return _spawn(mode, file, args, env, True)


def spawnl(mode, file, *args):
    return spawnv(mode, file, args)


def spawnle(mode, file, *args):
    return spawnve(mode, file, args[:-1], args[-1])


def spawnlp(mode, file, *args):
    return spawnvp(mode, file, args)


def spawnlpe(mode, file, *args):
    return spawnvpe(mode, file, args[:-1], args[-1])


class terminal_size(tuple):
    __slots__ = ()
    columns = property(lambda self:self[0])
    lines = property(lambda self:self[1])

    def __new__(cls, sequence, dict=None):
        values = tuple(sequence)
        if len(values) != 2:
            raise TypeError(f'os.terminal_size() takes a 2-sequence ({len(values)}-sequence given)')
        return tuple.__new__(cls, values)

    def __repr__(self):
        return f'os.terminal_size(columns={self.columns}, lines={self.lines})'


def get_terminal_size(fd=1):
    lines, columns = _posix._terminal(fd, 'getsize', 0, None)
    return terminal_size((columns, lines))


def process_cpu_count():
    return len(sched_getaffinity(0)) or None


def _get_exports_list(module):
    if hasattr(module, '__all__'):
        return list(module.__all__)
    return [name for name in dir(module) if not name.startswith('_')]



# fwalk and popen adapted from CPython 3.15.3 Lib/os.py (PSF License).
def fwalk(top=".", topdown=True, onerror=None, *, follow_symlinks=False, dir_fd=None):
    """Directory tree generator.

    This behaves exactly like walk(), except that it yields a 4-tuple

        dirpath, dirnames, filenames, dirfd

    `dirpath`, `dirnames` and `filenames` are identical to walk() output,
    and `dirfd` is a file descriptor referring to the directory `dirpath`.

    The advantage of fwalk() over walk() is that it's safe against symlink
    races (when follow_symlinks is False).

    If dir_fd is not None, it should be a file descriptor open to
    a directory, and top should be relative; top will then be relative to
    that directory.  (dir_fd is always supported for fwalk.)

    Caution:
    Since fwalk() yields file descriptors, those are only valid until the
    next iteration step, so you should dup() them if you want to keep them
    for a longer period.

    Example:

    import os
    for root, dirs, files, rootfd in os.fwalk('python/Lib/xml'):
        print(root, "consumes", end="")
        print(sum(os.stat(name, dir_fd=rootfd).st_size for name in files),
              end="")
        print("bytes in", len(files), "non-directory files")
        if '__pycache__' in dirs:
            dirs.remove('__pycache__')  # don't visit __pycache__ directories
    """
    _sys.audit("os.fwalk", top, topdown, onerror, follow_symlinks, dir_fd)
    top = fspath(top)
    stack = [(_fwalk_walk, (True, dir_fd, top, top, None))]
    isbytes = isinstance(top, bytes)
    try:
        while stack:
            yield from _fwalk(stack, isbytes, topdown, onerror, follow_symlinks)
    finally:
        # Close any file descriptors still on the stack.
        while stack:
            action, value = stack.pop()
            if action == _fwalk_close:
                close(value)

# Each item in the _fwalk() stack is a pair (action, args).
_fwalk_walk = 0  # args: (isroot, dirfd, toppath, topname, entry)
_fwalk_yield = 1  # args: (toppath, dirnames, filenames, topfd)
_fwalk_close = 2  # args: dirfd

def _fwalk(stack, isbytes, topdown, onerror, follow_symlinks):
    # Note: This uses O(depth of the directory tree) file descriptors: if
    # necessary, it can be adapted to only require O(1) FDs, see issue
    # #13734.

    action, value = stack.pop()
    if action == _fwalk_close:
        close(value)
        return
    elif action == _fwalk_yield:
        yield value
        return
    assert action == _fwalk_walk
    isroot, dirfd, toppath, topname, entry = value
    try:
        if not follow_symlinks:
            # Note: To guard against symlink races, we use the standard
            # lstat()/open()/fstat() trick.
            if entry is None:
                orig_st = stat(topname, follow_symlinks=False, dir_fd=dirfd)
            else:
                orig_st = entry.stat(follow_symlinks=False)
        topfd = open(topname, O_RDONLY | O_NONBLOCK, dir_fd=dirfd)
    except OSError as err:
        if isroot:
            raise
        if onerror is not None:
            onerror(err)
        return
    stack.append((_fwalk_close, topfd))
    if not follow_symlinks:
        if isroot and not _stat.S_ISDIR(orig_st.st_mode):
            return
        if not path.samestat(orig_st, stat(topfd)):
            return

    scandir_it = scandir(topfd)
    dirs = []
    nondirs = []
    entries = None if topdown or follow_symlinks else []
    for entry in scandir_it:
        name = entry.name
        if isbytes:
            name = fsencode(name)
        try:
            if entry.is_dir():
                dirs.append(name)
                if entries is not None:
                    entries.append(entry)
            else:
                nondirs.append(name)
        except OSError:
            try:
                # Add dangling symlinks, ignore disappeared files
                if entry.is_symlink():
                    nondirs.append(name)
            except OSError:
                pass

    if topdown:
        yield toppath, dirs, nondirs, topfd
    else:
        stack.append((_fwalk_yield, (toppath, dirs, nondirs, topfd)))

    toppath = path.join(toppath, toppath[:0])  # Add trailing slash.
    if entries is None:
        stack.extend(
            (_fwalk_walk, (False, topfd, toppath + name, name, None))
            for name in dirs[::-1])
    else:
        stack.extend(
            (_fwalk_walk, (False, topfd, toppath + name, name, entry))
            for name, entry in zip(dirs[::-1], entries[::-1]))


def popen(cmd, mode="r", buffering=-1):
    if not isinstance(cmd, str):
        raise TypeError("invalid cmd type (%s, expected string)" % type(cmd))
    if mode not in ("r", "w"):
        raise ValueError("invalid mode %r" % mode)
    if buffering == 0 or buffering is None:
        raise ValueError("popen() does not support unbuffered streams")
    import subprocess
    if mode == "r":
        proc = subprocess.Popen(cmd,
                                shell=True, text=True,
                                stdout=subprocess.PIPE,
                                bufsize=buffering)
        return _wrap_close(proc.stdout, proc)
    else:
        proc = subprocess.Popen(cmd,
                                shell=True, text=True,
                                stdin=subprocess.PIPE,
                                bufsize=buffering)
        return _wrap_close(proc.stdin, proc)

# Helper for popen() -- a proxy for a file whose close waits for the process
class _wrap_close:
    def __init__(self, stream, proc):
        self._stream = stream
        self._proc = proc
    def close(self):
        self._stream.close()
        returncode = self._proc.wait()
        if returncode == 0:
            return None
        if name == 'nt':
            return returncode
        else:
            return returncode << 8  # Shift left to match old behavior
    def __enter__(self):
        return self
    def __exit__(self, *args):
        self.close()
    def __getattr__(self, name):
        return getattr(self._stream, name)
    def __iter__(self):
        return iter(self._stream)


__all__ = [key for key in globals() if not key.startswith('_') and key not in ('scandir_names', 'ScandirIterator')]
