"""Bindings to PyAOT's statically linked OpenSSL EVP implementation."""
import _native_hashlib as _native
from _digest import Digest, Mac as _Mac, _GIL_MINSIZE, _freeze_type, _wrap
from _operator import _compare_digest as compare_digest

get_fips_mode = _native.get_fips_mode
openssl_md_meth_names = frozenset(_native.openssl_md_meth_names)
_constructors = {}
_missing = object()


class UnsupportedDigestmodError(ValueError):
    """An algorithm requested from the digest provider is unavailable."""


def pbkdf2_hmac(hash_name, password, salt, iterations, dklen=None):
    key = _native.pbkdf2_hmac(hash_name, password, salt, iterations, dklen)
    if key is None:
        raise UnsupportedDigestmodError(
            f'[digital envelope routines] unsupported hash algorithm {hash_name}')
    return key


def scrypt(password, *, salt, n, r, p, maxmem=0, dklen=64):
    return _native.scrypt(password, salt, n, r, p, maxmem, dklen)


@_freeze_type
class HASH(Digest):
    __slots__ = ()

    def __new__(cls, *args, **kwargs):
        raise TypeError(f"cannot create '_hashlib.{cls.__name__}' instances")


@_freeze_type
class HASHXOF(HASH):
    __slots__ = ()


@_freeze_type
class HMAC(_Mac):
    __slots__ = ()


def new(name, *args, **kwargs):
    if not isinstance(name, str):
        raise TypeError(f"new() argument 'name' must be str, not {type(name).__name__}")
    state = _native._evp_new(name, *args, **kwargs)
    if state is None:
        raise UnsupportedDigestmodError(f"unsupported hash algorithm {name}")
    return _wrap(state, HASHXOF if state.digest_size == 0 else HASH)


def _constructor(name):
    def digest(*args, **kwargs):
        return new(name, *args, **kwargs)
    digest.__name__ = digest.__qualname__ = "openssl_" + name
    _constructors[digest] = name
    return digest


for _name in _native.algorithms_guaranteed:
    if not _name.startswith("blake2") and _name in openssl_md_meth_names:
        globals()["openssl_" + _name] = _constructor(_name)
del _name


def hmac_new(key, msg=None, digestmod=_missing):
    if digestmod is _missing:
        raise TypeError("Missing required parameter 'digestmod'.")
    if isinstance(digestmod, str):
        name = digestmod
    else:
        try:
            name = _constructors.get(digestmod)
        except TypeError:
            name = None
        if name is None:
            raise UnsupportedDigestmodError(f"unsupported hash algorithm {digestmod}")
    state = _native._hmac_new(name, key, msg)
    if state is None:
        raise UnsupportedDigestmodError(f"unsupported hash algorithm {name}")
    return _wrap(state, HMAC)


def hmac_digest(key, msg, digest):
    if msg is None:
        raise TypeError("a bytes-like object is required, not 'NoneType'")
    return hmac_new(key, msg, digest).digest()
