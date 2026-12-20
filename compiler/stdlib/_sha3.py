"""Typed constructors for the linked RustCrypto digest implementations."""
from _digest import Digest, _GIL_MINSIZE, _freeze_type
import _native_hashlib as _native

implementation = "RustCrypto"


@_freeze_type
class _SHA3(Digest):
    __slots__ = ()

    @property
    def _capacity_bits(self):
        return self._state._capacity_bits

    @property
    def _rate_bits(self):
        return self._state._rate_bits

    @property
    def _suffix(self):
        return self._state._suffix


@_freeze_type
class sha3_224(_SHA3):
    __slots__ = ()
    _constructor = staticmethod(_native.sha3_224)


@_freeze_type
class sha3_256(_SHA3):
    __slots__ = ()
    _constructor = staticmethod(_native.sha3_256)


@_freeze_type
class sha3_384(_SHA3):
    __slots__ = ()
    _constructor = staticmethod(_native.sha3_384)


@_freeze_type
class sha3_512(_SHA3):
    __slots__ = ()
    _constructor = staticmethod(_native.sha3_512)


@_freeze_type
class shake_128(_SHA3):
    __slots__ = ()
    _constructor = staticmethod(_native.shake_128)


@_freeze_type
class shake_256(_SHA3):
    __slots__ = ()
    _constructor = staticmethod(_native.shake_256)
