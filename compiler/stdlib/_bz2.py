import _pack
import operator
from _packtools import Encoder, Decoder


class BZ2Compressor(Encoder):
    __slots__ = ()

    def __init__(self, compresslevel=9, /):
        self._init(_pack.bzip(True, operator.index(compresslevel)))


class BZ2Decompressor(Decoder):
    __slots__ = ('_failed',)

    def __init__(self):
        self._init(_pack.bzip(False, 0))
        self._failed = False

    def decompress(self, /, data, max_length=-1):
        if not hasattr(self, '_handle'):
            self.__init__()
        if self._failed:
            raise ValueError("Decompressor is unusable after a previous error")
        try:
            return super().decompress(data, max_length)
        except OSError:
            self._input = False
            self._failed = True
            raise
