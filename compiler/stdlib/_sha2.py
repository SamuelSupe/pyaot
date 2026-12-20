"""Typed constructors for the linked RustCrypto digest implementations."""
from _digest import Digest, _GIL_MINSIZE, _freeze_type
import _native_hashlib as _native


@_freeze_type
class SHA224Type(Digest):
    __slots__ = ()
    _constructor = staticmethod(_native.sha224)


def sha224(*args, **kwargs):
    return SHA224Type(*args, **kwargs)


@_freeze_type
class SHA256Type(Digest):
    __slots__ = ()
    _constructor = staticmethod(_native.sha256)


def sha256(*args, **kwargs):
    return SHA256Type(*args, **kwargs)


@_freeze_type
class SHA384Type(Digest):
    __slots__ = ()
    _constructor = staticmethod(_native.sha384)


def sha384(*args, **kwargs):
    return SHA384Type(*args, **kwargs)


@_freeze_type
class SHA512Type(Digest):
    __slots__ = ()
    _constructor = staticmethod(_native.sha512)


def sha512(*args, **kwargs):
    return SHA512Type(*args, **kwargs)
