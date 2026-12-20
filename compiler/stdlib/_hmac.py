"""Python 3.15 built-in HMAC interface backed by the linked EVP provider."""
import _native_hashlib as _native
from _digest import Mac as _Mac, _freeze_type, _GIL_MINSIZE, _wrap

_missing = object()
_names = ("md5", "sha1", "sha224", "sha256", "sha384", "sha512",
          "sha3_224", "sha3_256", "sha3_384", "sha3_512", "blake2b", "blake2s")
_aliases = {"blake2b_32": "blake2b", "blake2s_32": "blake2s"}


class UnknownHashError(ValueError):
    """No matching built-in digest method."""


@_freeze_type
class HMAC(_Mac):
    __slots__ = ()


def new(key, msg=None, digestmod=_missing):
    if digestmod is _missing:
        raise TypeError("new() missing 1 required argument 'digestmod'")
    name = str.lower(digestmod) if isinstance(digestmod, str) else None
    name = _aliases.get(name, name)
    if name in _names:
        state = _native._hmac_new(name, key, msg)
        if state is not None:
            return _wrap(state, HMAC)
    raise UnknownHashError(f"unsupported hash algorithm {digestmod}")


def compute_digest(key, msg, digest):
    if msg is None:
        raise TypeError("a bytes-like object is required, not 'NoneType'")
    return new(key, msg, digest).digest()


def _one_shot(name):
    def compute(key, msg, /):
        return compute_digest(key, msg, name)
    compute.__name__ = compute.__qualname__ = "compute_" + name
    return compute


for _name in _names[:-2] + tuple(_aliases):
    globals()["compute_" + _name] = _one_shot(_name)
del _name
