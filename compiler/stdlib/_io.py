"""Public stream types. Delay importing the layered streams until requested."""
from _native_io import (BytesIO, StringIO, UnsupportedOperation, DEFAULT_BUFFER_SIZE,
                        SEEK_SET, SEEK_CUR, SEEK_END, _IOBase, _RawIOBase,
                        _TextIOBase, _BufferedIOBase)

_layered = ('FileIO', 'TextIOWrapper', 'BufferedReader', 'BufferedWriter', 'BufferedRandom',
            'BufferedRWPair', 'IncrementalNewlineDecoder', 'open', 'open_code', 'text_encoding')


def __getattr__(name):
    if name in _layered:
        import io
        return getattr(io, name)
    raise AttributeError(name)


def __dir__():
    return sorted(set(globals()).union(_layered))
