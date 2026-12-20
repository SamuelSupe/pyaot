"""Module specifications for statically linked import targets."""
SOURCE_SUFFIXES = ['.py']
BYTECODE_SUFFIXES = []
EXTENSION_SUFFIXES = []


def all_suffixes():
    return list(SOURCE_SUFFIXES)


class ModuleSpec:
    def __init__(self, name, loader, *, origin=None, loader_state=None, is_package=None):
        self.name = name
        self.loader = loader
        self.origin = origin
        self.loader_state = loader_state
        self.submodule_search_locations = [] if is_package else None
        self.cached = None
        self.has_location = False

    @property
    def parent(self):
        if self.submodule_search_locations is None:
            return self.name.rpartition('.')[0]
        return self.name

    def __eq__(self, other):
        try:
            return (self.name == other.name and self.loader == other.loader
                    and self.origin == other.origin and self.cached == other.cached
                    and self.has_location == other.has_location and
                    self.submodule_search_locations == other.submodule_search_locations)
        except AttributeError:
            return NotImplemented

    def __repr__(self):
        fields = [f'name={self.name!r}', f'loader={self.loader!r}']
        if self.origin is not None:
            fields.append(f'origin={self.origin!r}')
        if self.submodule_search_locations is not None:
            fields.append(f'submodule_search_locations={self.submodule_search_locations!r}')
        return 'ModuleSpec(' + ', '.join(fields) + ')'


class BuiltinImporter:
    _ORIGIN = 'built-in'

    @classmethod
    def find_spec(cls, fullname, path=None, target=None):
        from importlib import _find_spec
        spec = _find_spec(fullname)
        if spec and spec.origin == cls._ORIGIN:
            return spec

    @classmethod
    def create_module(cls, spec):
        from importlib import import_module
        if cls.find_spec(spec.name) is None:
            raise ImportError(f'{spec.name!r} is not a built-in module', name=spec.name)
        return import_module(spec.name)

    @staticmethod
    def exec_module(module):
        pass

    @classmethod
    def get_code(cls, fullname):
        if cls.find_spec(fullname) is None:
            raise ImportError(f'{fullname!r} is not a built-in module', name=fullname)
        return None

    get_source = get_code

    @classmethod
    def is_package(cls, fullname):
        cls.get_code(fullname)
        return False


class SourceFileLoader:
    """Inspect source files, executing only already-linked native initializers."""

    def __init__(self, fullname, path):
        self.name, self.path = fullname, path

    def __eq__(self, other):
        return (type(self) is type(other) and self.name == other.name
                and self.path == other.path)

    def __hash__(self):
        return hash(self.name) ^ hash(self.path)

    def get_filename(self, fullname=None):
        if fullname is not None and fullname != self.name:
            raise ImportError(f'loader for {self.name} cannot handle {fullname}', name=fullname)
        return self.path

    def is_package(self, fullname):
        import os
        return (os.path.basename(self.get_filename(fullname)) == '__init__.py'
                and fullname.rpartition('.')[2] != '__init__')

    def path_stats(self, path):
        import os
        st = os.stat(path)
        return {'mtime': st.st_mtime, 'size': st.st_size}

    def path_mtime(self, path):
        return self.path_stats(path)['mtime']

    def get_data(self, path):
        with open(path, 'rb') as f:
            return f.read()

    def get_source(self, fullname):
        from importlib.util import decode_source
        try:
            return decode_source(self.get_data(self.get_filename(fullname)))
        except OSError as exc:
            raise ImportError(f'source not available for {fullname}', name=fullname) from exc

    def get_resource_reader(self, fullname):
        from importlib.resources.readers import FileReader
        self.get_filename(fullname)
        return FileReader(self)

    def get_code(self, fullname):
        import os
        from _native_importlib import _find_spec_file
        path = os.path.abspath(self.get_filename(fullname))
        linked = _find_spec_file(path)
        if linked is None:
            raise ImportError(f'no native initializer linked for {path!r}', name=fullname, path=path)
        return linked.loader.get_code(linked.name)

    def create_module(self, spec):
        return None

    def exec_module(self, module):
        from importlib import _run_linked
        _run_linked(self.get_code(module.__name__), module.__dict__)


class NamespaceLoader:
    def __init__(self, name, path, path_finder):
        self._path = path

    def is_package(self, fullname):
        return True

    def get_source(self, fullname):
        return ''

    def get_code(self, fullname):
        return None

    def create_module(self, spec):
        return None

    def exec_module(self, module):
        pass

    def get_resource_reader(self, fullname):
        from importlib.resources.readers import NamespaceReader
        return NamespaceReader(self._path)


def _search_directory(spec):
    import os
    if spec.submodule_search_locations is not None:
        return os.path.dirname(spec.submodule_search_locations[0])
    return os.path.dirname(spec.origin)


def _linked_children(parent):
    from importlib import _module_names, _find_spec
    if parent is not None and parent.submodule_search_locations is None:
        raise ValueError(f'{parent} is not a package module')
    name = parent.name if parent is not None else ''
    for fullname, _ in _module_names():
        if fullname != '__main__' and fullname.rpartition('.')[0] == name:
            yield _find_spec(fullname)


_directories = None


def _linked_directory(path):
    global _directories
    if _directories is None:
        import os, sys
        from importlib import _module_names
        directories = {}
        # Linked packages have one merged, relocatable search root, including
        # namespace packages whose portions came from separate build inputs.
        for fullname, package in sorted(_module_names()):
            if fullname == '__main__':
                continue
            parent, _, name = fullname.rpartition('.')
            folder = os.path.join(sys._path0, *parent.split('.')) if parent else sys._path0
            directories.setdefault(folder, []).append((name, package))
        _directories = directories
    return _directories.get(path, ())


class FileFinder:
    """A path entry finder for modules present in the executable."""

    def __init__(self, path, *loader_details):
        import os
        self.path = os.path.abspath(path or '.')
        self._loaders = [(suffix, factory) for factory, suffixes in loader_details
                         for suffix in suffixes]

    @classmethod
    def path_hook(cls, *loader_details):
        def hook(path):
            import os
            if not os.path.isdir(path) and not _linked_directory(os.path.abspath(path)):
                raise ImportError('only directories are supported', path=path)
            return cls(path, *loader_details)
        return hook

    def find_spec(self, fullname, target=None):
        from importlib import _find_spec
        from importlib.util import spec_from_file_location
        spec = _find_spec(fullname)
        if (not spec or spec.origin == 'built-in'
                or _search_directory(spec) != self.path):
            return None
        if spec.origin is None or not self._loaders:
            return spec
        for suffix, loader in self._loaders:
            if spec.origin.endswith(suffix):
                return spec_from_file_location(fullname, spec.origin,
                                                loader=loader(fullname, spec.origin))

    def invalidate_caches(self):
        pass

    def discover(self, parent=None):
        for spec in _linked_children(parent):
            if _search_directory(spec) == self.path:
                found = self.find_spec(spec.name)
                if found is not None:
                    yield found

    def __repr__(self):
        return f'FileFinder({self.path!r})'


class PathFinder:
    @classmethod
    def find_spec(cls, fullname, path=None, target=None):
        import sys
        for entry in list(sys.path if path is None else path):
            if not isinstance(entry, str):
                continue
            finder = cls._path_importer_cache(entry)
            if finder is None:
                continue
            method = getattr(finder, 'find_spec', None)
            if method is not None:
                spec = method(fullname, target)
                if spec is not None:
                    return spec

    @classmethod
    def _path_importer_cache(cls, path):
        import os, sys
        if not hasattr(os, 'path'):
            return None
        if not path:
            try:
                path = os.getcwd()
            except (FileNotFoundError, PermissionError):
                return None
        if path in sys.path_importer_cache:
            return sys.path_importer_cache[path]
        for hook in list(sys.path_hooks):
            try:
                finder = hook(path)
            except ImportError:
                continue
            break
        else:
            finder = None
        sys.path_importer_cache[path] = finder
        return finder

    @classmethod
    def invalidate_caches(cls):
        import os, sys
        for path, finder in list(sys.path_importer_cache.items()):
            if finder is None or not os.path.isabs(path):
                del sys.path_importer_cache[path]
            elif hasattr(finder, 'invalidate_caches'):
                finder.invalidate_caches()

    @classmethod
    def discover(cls, parent=None):
        yield from _linked_children(parent)

    @staticmethod
    def find_distributions(*args, **kwargs):
        from importlib.metadata import MetadataPathFinder
        return MetadataPathFinder.find_distributions(*args, **kwargs)


def _install():
    # The hook itself needs os.path. Finish its imports before adding the
    # hook, so optional accelerators imported by stat do not re-enter it.
    import os, sys
    sys.path_hooks.append(FileFinder.path_hook((SourceFileLoader, SOURCE_SUFFIXES)))
    sys.meta_path.extend((BuiltinImporter, PathFinder))


_install()
