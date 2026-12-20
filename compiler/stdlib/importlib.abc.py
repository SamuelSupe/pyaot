"""Finder and loader protocols for linked modules and data providers."""
import abc
from . import machinery, _find_spec, _run_linked
from ._abc import Loader

__all__ = ['Loader', 'MetaPathFinder', 'PathEntryFinder', 'ResourceLoader',
           'InspectLoader', 'ExecutionLoader', 'FileLoader', 'SourceLoader']


class MetaPathFinder(metaclass=abc.ABCMeta):
    def invalidate_caches(self):
        pass

    def discover(self, parent=None):
        return ()


class PathEntryFinder(metaclass=abc.ABCMeta):
    def invalidate_caches(self):
        pass

    def discover(self, parent=None):
        return ()


class ResourceLoader(Loader):
    @abc.abstractmethod
    def get_data(self, path):
        raise OSError


class InspectLoader(Loader):
    def is_package(self, fullname):
        raise ImportError

    def get_code(self, fullname):
        spec = _find_spec(fullname)
        if spec is not None:
            return spec.loader.get_code(fullname)
        if self.get_source(fullname) is None:
            return None
        raise ImportError(f'{fullname!r} is not linked into this program', name=fullname)

    @abc.abstractmethod
    def get_source(self, fullname):
        raise ImportError

    @staticmethod
    def source_to_code(data, path='<string>', fullname=None):
        raise NotImplementedError('native code can only be built ahead of time')

    def exec_module(self, module):
        code = self.get_code(module.__name__)
        if code is None:
            raise ImportError(f'no linked code for {module.__name__!r}')
        _run_linked(code, module.__dict__)


class ExecutionLoader(InspectLoader):
    @abc.abstractmethod
    def get_filename(self, fullname):
        raise ImportError


class FileLoader(ResourceLoader, ExecutionLoader):
    def __init__(self, fullname, path):
        self.name, self.path = fullname, path

    def get_filename(self, fullname):
        if self.name != fullname:
            raise ImportError(f'loader for {self.name} cannot handle {fullname}', name=fullname)
        return self.path

    def get_data(self, path):
        with open(path, 'rb') as stream:
            return stream.read()


class SourceLoader(ResourceLoader, ExecutionLoader):
    def get_source(self, fullname):
        from importlib.util import decode_source
        filename = self.get_filename(fullname)
        try:
            return decode_source(self.get_data(filename))
        except OSError as exc:
            raise ImportError(f'source not available for {fullname}', name=fullname) from exc

    def path_mtime(self, path):
        if type(self).path_stats is SourceLoader.path_stats:
            raise OSError
        return self.path_stats(path)['mtime']

    def path_stats(self, path):
        if type(self).path_mtime is SourceLoader.path_mtime:
            raise OSError
        return {'mtime': self.path_mtime(path)}

    def set_data(self, path, data):
        pass


MetaPathFinder.register(machinery.BuiltinImporter)
MetaPathFinder.register(machinery.PathFinder)
InspectLoader.register(machinery.BuiltinImporter)
PathEntryFinder.register(machinery.FileFinder)
FileLoader.register(machinery.SourceFileLoader)
SourceLoader.register(machinery.SourceFileLoader)
InspectLoader.register(machinery.NamespaceLoader)
