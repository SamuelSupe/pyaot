"""Inspect ZIP archives as data without executing source or bytecode from them."""
import os
import sys

__all__ = ['ZipImportError', 'zipimporter']
_zip_directory_cache = {}


class ZipImportError(ImportError):
    pass


class zipimporter:
    def __init__(self, path):
        if not isinstance(path, str):
            raise TypeError('expected str, not ' + type(path).__name__)
        if not path:
            raise ZipImportError('archive path is empty', path=path)
        archive = path.rstrip('/')
        while archive and not os.path.isfile(archive):
            parent = os.path.dirname(archive)
            if archive == parent or os.path.isdir(archive):
                raise ZipImportError('not a ZIP file', path=path)
            archive = parent
        if not archive:
            raise ZipImportError('not a ZIP file', path=path)
        self.archive = archive
        self.prefix = path[len(archive):].strip('/')
        if self.prefix:
            self.prefix += '/'
        if archive not in _zip_directory_cache:
            self._read_directory()

    def _read_directory(self):
        from zipfile import BadZipFile, ZipFile
        try:
            with ZipFile(self.archive) as data:
                names = dict.fromkeys(data.namelist())
        except (OSError, BadZipFile) as exc:
            raise ZipImportError('not a ZIP file', path=self.archive) from exc
        _zip_directory_cache[self.archive] = names

    def invalidate_caches(self):
        _zip_directory_cache.pop(self.archive, None)
        try:
            self._read_directory()
        except ZipImportError:
            pass

    def __repr__(self):
        return f'<zipimporter object "{self.archive}/{self.prefix}">'

    def get_data(self, pathname):
        from zipfile import ZipFile
        member = pathname.removeprefix(self.archive + '/')
        with ZipFile(self.archive) as data:
            try:
                return data.read(member)
            except KeyError:
                raise OSError(0, '', member) from None

    def _member(self, fullname):
        stem = self.prefix + fullname.rpartition('.')[2]
        for suffix in ('/__init__.py', '.py', '/__init__.pyc', '.pyc'):
            if stem + suffix in _zip_directory_cache.get(self.archive, {}):
                return stem + suffix
        raise ZipImportError(f"can't find module {fullname!r}", name=fullname)

    def get_filename(self, fullname):
        return self.archive + '/' + self._member(fullname)

    def is_package(self, fullname):
        return self._member(fullname).endswith(('/__init__.py', '/__init__.pyc'))

    def get_source(self, fullname):
        from importlib.util import decode_source
        member = self._member(fullname)
        if member.endswith('.py'):
            return decode_source(self.get_data(member))

    def get_resource_reader(self, fullname):
        if self.is_package(fullname):
            from importlib.resources.readers import ZipReader
            return ZipReader(self, fullname)

    def find_spec(self, fullname, target=None):
        # Only the link table can supply an executable initializer. In
        # particular adding a ZIP to sys.path cannot introduce new code.
        return None

    def get_code(self, fullname):
        raise ZipImportError('runtime loading of source and bytecode is unavailable',
                             name=fullname, path=self.archive)


sys.path_hooks.insert(0, zipimporter)
