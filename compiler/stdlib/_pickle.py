"""Buffer object used by the portable protocol 5/6 pickle implementation."""


class PickleBuffer:
    __slots__ = ('_view', '__weakref__')
    __module__ = 'pickle'

    def __init__(self, buffer, /):
        self._view = memoryview(buffer)

    def __buffer__(self, flags, /):
        if self._view is None:
            raise ValueError('operation forbidden on released PickleBuffer object')
        if flags & 1 and self._view.readonly:
            raise BufferError("underlying buffer is not writable")
        return memoryview(self._view)

    def __bytes__(self):
        with self.__buffer__(0x11c) as view:
            return view.tobytes()

    def raw(self):
        with self.__buffer__(0x11c) as view:
            if not view.contiguous:
                raise BufferError("cannot extract raw buffer from non-contiguous buffer")
            return view.cast('B')

    def release(self):
        if self._view is not None:
            self._view.release()
            self._view = None



def __getattr__(name):
    # pickle imports PickleBuffer while it is still initializing. Keep the
    # portable codec as the implementation and bind the extension interface
    # lazily, after the codec has created its private base classes.
    if name not in ('Pickler', 'Unpickler', 'dump', 'dumps', 'load', 'loads',
                    'PickleError', 'PicklingError', 'UnpicklingError'):
        raise AttributeError(name)
    import pickle
    if not hasattr(pickle, 'Pickler'):
        raise AttributeError(name)
    if name == 'Pickler':
        class Pickler(pickle._Pickler):
            def __init__(self, file, protocol=None, fix_imports=True,
                         buffer_callback=None):
                super().__init__(file, protocol, fix_imports=fix_imports,
                                 buffer_callback=buffer_callback)

            def dump(self, obj, /):
                return super().dump(obj)
        Pickler.__qualname__ = 'Pickler'
        globals()[name] = Pickler
        return Pickler
    return getattr(pickle, name)
