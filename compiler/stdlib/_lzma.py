import _pack
from operator import index as _index
from _packtools import Encoder as _Encoder, Decoder as _Decoder, _invoke

FORMAT_AUTO, FORMAT_XZ, FORMAT_ALONE, FORMAT_RAW = range(4)
CHECK_NONE = 0
CHECK_CRC32 = 1
CHECK_CRC64 = 4
CHECK_SHA256 = 10
CHECK_ID_MAX = 15
CHECK_UNKNOWN = 16
FILTER_DELTA = 3
FILTER_X86 = 4
FILTER_POWERPC = 5
FILTER_IA64 = 6
FILTER_ARM = 7
FILTER_ARMTHUMB = 8
FILTER_SPARC = 9
FILTER_LZMA1 = 0x4000000000000001
FILTER_LZMA2 = 0x21
MF_HC3, MF_HC4, MF_BT2, MF_BT3, MF_BT4 = 3, 4, 18, 19, 20
MODE_FAST, MODE_NORMAL = 1, 2
PRESET_DEFAULT = 6
PRESET_EXTREME = 1 << 31


class LZMAError(Exception):
    pass


def _filter(spec):
    if not isinstance(spec, dict):
        raise TypeError('Filter specifier must be a dict')
    if 'id' not in spec:
        raise ValueError('Filter specifier must have an id')
    kind = _index(spec['id'])
    if kind in (FILTER_LZMA1, FILTER_LZMA2):
        keys = ('id', 'preset', 'dict_size', 'lc', 'lp', 'pb', 'mode', 'nice_len', 'mf', 'depth')
    elif kind == FILTER_DELTA:
        keys = ('id', 'dist')
    elif FILTER_X86 <= kind <= FILTER_SPARC:
        keys = ('id', 'start_offset')
    else:
        raise ValueError('Invalid filter ID')
    if not all(k in keys for k in spec):
        raise ValueError('Invalid filter specifier')
    return {k: _index(v) for k, v in spec.items()}


def _chain(filters):
    if filters is None:
        return ()
    if isinstance(filters, dict):
        raise TypeError("Filters must be a sequence of dicts")
    result = tuple(_filter(item) for item in filters)
    if not result:
        raise LZMAError('Internal error')
    return result


def _encode_filter_properties(filter, /):
    return _invoke(LZMAError, _pack.encode_filter, _filter(filter))


def _decode_filter_properties(filter_id, encoded_props, /):
    return _invoke(LZMAError, _pack.decode_filter, _index(filter_id), encoded_props)


def is_check_supported(check_id, /):
    return _pack.check(_index(check_id))


class LZMACompressor(_Encoder):
    __slots__ = ()
    _error = LZMAError

    def __init__(self, format=FORMAT_XZ, check=-1, preset=None, filters=None):
        format, check = _index(format), _index(check)
        if format not in (FORMAT_XZ, FORMAT_ALONE, FORMAT_RAW):
            raise ValueError('Invalid container format')
        if preset is not None and filters is not None:
            raise ValueError('Cannot specify both preset and filter chain')
        if format != FORMAT_XZ and check not in (-1, CHECK_NONE):
            raise ValueError('Integrity checks are only supported by FORMAT_XZ')
        if check == -1:
            check = CHECK_CRC64 if format == FORMAT_XZ else CHECK_NONE
        if preset is None:
            preset = PRESET_DEFAULT
        preset = _index(preset)
        if -(1<<63) <= preset < 0:
            raise ValueError("Invalid compression preset")
        handle = _invoke(LZMAError, _pack.xz, True, format, check, preset, _chain(filters), None)
        self._init(handle)


class LZMADecompressor(_Decoder):
    __slots__ = ()
    _error = LZMAError

    def __init__(self, format=FORMAT_AUTO, memlimit=None, filters=None):
        format = _index(format)
        if format not in (FORMAT_AUTO, FORMAT_XZ, FORMAT_ALONE, FORMAT_RAW):
            raise ValueError('Invalid container format')
        if format == FORMAT_RAW and memlimit is not None:
            raise ValueError('Cannot specify memory limit with FORMAT_RAW')
        if format != FORMAT_RAW and filters is not None:
            raise ValueError('Cannot specify filters except with FORMAT_RAW')
        if memlimit is not None:
            memlimit = _index(memlimit)
        handle = _invoke(LZMAError, _pack.xz, False, format, 0, 0, _chain(filters), memlimit)
        self._init(handle, CHECK_UNKNOWN if format in (FORMAT_XZ, FORMAT_AUTO) else CHECK_NONE)

    @property
    def check(self):
        return self._check

