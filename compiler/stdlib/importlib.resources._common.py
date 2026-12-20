"""Read-only resource trees linked into the application."""
from contextlib import contextmanager
from importlib import import_module, _resource_names, _resource
from io import BytesIO, TextIOWrapper
from pathlib import Path, PurePosixPath
from types import ModuleType
from .abc import TraversableResources
import os
import sys
import tempfile

Anchor = Package = ModuleType | str
_NAMES = frozenset(_resource_names())


class _Resource:
    def __init__(self, path):
        self._name = path

    @property
    def name(self):
        return self._name.rpartition('/')[2]

    def __repr__(self):
        return f'CompiledResource({self._name!r})'

    def is_file(self):
        return self._name in _NAMES

    def is_dir(self):
        return any(key.startswith(self._prefix()) for key in _NAMES)

    def _prefix(self):
        return self._name + '/' if self._name else ''

    def iterdir(self):
        prefix = self._prefix()
        parts = {k[len(prefix):].partition('/')[0] for k in _NAMES if k.startswith(prefix)}
        if not parts:
            if self.is_file():
                raise NotADirectoryError(self._name)
            raise FileNotFoundError(self._name)
        for name in sorted(parts):
            yield self.joinpath(name)

    def joinpath(self, *names):
        parts = []
        for name in names:
            path = PurePosixPath(name)
            if path.is_absolute() or '..' in path.parts:
                raise ValueError('resource paths must stay inside their package')
            parts.extend(path.parts)
        return _Resource(self._prefix()+'/'.join(parts)) if parts else self

    def __truediv__(self, other):
        return self.joinpath(other)

    def read_bytes(self):
        if self.is_dir():
            raise IsADirectoryError(self._name)
        return _resource(self._name)

    def read_text(self, encoding=None, errors=None):
        with self.open('r',encoding=encoding,errors=errors) as f:
            return f.read()

    def open(self, mode='r', *args, **kwargs):
        if mode not in ('r','rt','rb'):
            raise ValueError('resources support read-only modes')
        raw = BytesIO(self.read_bytes())
        if mode == 'rb':
            if args or kwargs:
                raise ValueError('binary mode has no encoding')
            return raw
        return TextIOWrapper(raw,*args,**kwargs)


class _CompiledReader(TraversableResources):
    def __init__(self, name, package):
        self._base = name if package else name.rpartition('.')[0]

    def files(self):
        return _Resource(self._base.replace('.', '/'))


def get_resource_reader(package):
    spec = package.__spec__
    getter = getattr(spec.loader, 'get_resource_reader', None)
    return getter(spec.name) if getter is not None else None


def from_package(package):
    from ._adapters import wrap_spec
    if getattr(package, '__spec__', None) is None:
        raise TypeError(f"Cannot access resources for '{package.__name__}' as it does not "
                        "appear to correspond to an importable module (its __spec__ is None).")
    spec = wrap_spec(package)
    return spec.loader.get_resource_reader(spec.name).files()


def resolve(anchor):
    if anchor is None:
        caller = sys._getframe(1)
        while caller is not None and caller.f_globals is globals():
            caller = caller.f_back
        anchor = caller.f_globals['__name__']
    if isinstance(anchor, str):
        return import_module(anchor)
    return anchor


def files(anchor=None):
    return from_package(resolve(anchor))


def _copy(path, dest):
    # An in-memory ResourceReader may only support open_resource().
    try:
        directory = path.is_dir()
    except FileNotFoundError:
        directory = False
    if directory:
        dest.mkdir()
        for child in path.iterdir():
            if child.name in ('.','..') or os.path.basename(child.name) != child.name:
                raise ValueError('invalid child name')
            _copy(child,dest/child.name)
    else:
        dest.write_bytes(path.read_bytes())


@contextmanager
def as_file(path):
    if isinstance(path, Path):
        yield path
        return
    with tempfile.TemporaryDirectory() as directory:
        name = path.name or 'resources'
        if name in ('.','..') or os.path.basename(name) != name:
            raise ValueError('invalid child name')
        target = Path(directory)/name
        _copy(path,target)
        yield target

