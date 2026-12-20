"""Typed constructors for the linked RustCrypto digest implementations."""
from _digest import Digest, _GIL_MINSIZE, _freeze_type
import _native_hashlib as _native


@_freeze_type
class SHA1Type(Digest):
    __slots__ = ()
    _constructor = staticmethod(_native.sha1)


def sha1(*args, **kwargs):
    return SHA1Type(*args, **kwargs)
