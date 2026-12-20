import _pack
import operator
from _packtools import Decoder, Stream, _invoke

zstd_version, zstd_version_number, ZSTD_CLEVEL_DEFAULT, ZSTD_DStreamOutSize = _pack.version()
ZSTD_c_compressionLevel = 100
ZSTD_c_windowLog = 101
ZSTD_c_hashLog = 102
ZSTD_c_chainLog = 103
ZSTD_c_searchLog = 104
ZSTD_c_minMatch = 105
ZSTD_c_targetLength = 106
ZSTD_c_strategy = 107
ZSTD_c_enableLongDistanceMatching = 160
ZSTD_c_ldmHashLog = 161
ZSTD_c_ldmMinMatch = 162
ZSTD_c_ldmBucketSizeLog = 163
ZSTD_c_ldmHashRateLog = 164
ZSTD_c_contentSizeFlag = 200
ZSTD_c_checksumFlag = 201
ZSTD_c_dictIDFlag = 202
ZSTD_c_nbWorkers = 400
ZSTD_c_jobSize = 401
ZSTD_c_overlapLog = 402
ZSTD_d_windowLogMax = 100
ZSTD_fast = 1
ZSTD_dfast = 2
ZSTD_greedy = 3
ZSTD_lazy = 4
ZSTD_lazy2 = 5
ZSTD_btlazy2 = 6
ZSTD_btopt = 7
ZSTD_btultra = 8
ZSTD_btultra2 = 9

_compression = _decompression = None


class ZstdError(Exception):
    __module__ = 'compression.zstd'


def set_parameter_types(compression, decompression):
    global _compression, _decompression
    _compression, _decompression = compression, decompression


def get_param_bounds(parameter, is_compress):
    try:
        return _pack.bounds(operator.index(parameter), bool(is_compress))
    except OSError as exc:
        raise ValueError(*exc.args) from None


def get_frame_size(frame_buffer):
    try:
        return _pack.frame_size(frame_buffer)
    except OSError as exc:
        raise ZstdError(f'{exc}. The buffer size must be not less than this complete frame') from None


def get_frame_info(frame_buffer):
    try:
        return _pack.frame(frame_buffer)
    except OSError as exc:
        raise ZstdError(f'{exc}. The buffer size must be not less than the frame header') from None


def _samples(data, sizes, width, content=b'', level=0, finalize=False):
    if not isinstance(data, bytes) or not isinstance(content, bytes):
        raise TypeError('the samples and dictionary content must be bytes')
    if not isinstance(sizes, tuple):
        raise TypeError("sample sizes should be a tuple")
    width = operator.index(width)
    if not -(2**63) <= width < 2**63:
        raise OverflowError("dictionary size out of range")
    if width <= 0 or width > 0xffffffff:
        raise ValueError("invalid dictionary size")
    sizes = tuple(operator.index(n) for n in sizes)
    if any(n < 0 or n > 2**64-1 for n in sizes):
        raise ValueError("invalid sample size")
    if not -2**31 <= level < 2**31:
        raise OverflowError('invalid compression level')
    return _invoke(ZstdError, _pack.dictionary, data, sizes, width, content, level, finalize)


def train_dict(samples_bytes, samples_sizes, dict_size, /):
    return _samples(samples_bytes, samples_sizes, dict_size)


def finalize_dict(custom_dict_bytes, samples_bytes, samples_sizes, dict_size, level, /):
    return _samples(samples_bytes, samples_sizes, dict_size, custom_dict_bytes, operator.index(level), True)


class ZstdDict:
    __module__ = 'compression.zstd'
    __slots__ = ('_dict_id', '_content', '_raw')

    def __init__(self, dict_content, /, *, is_raw=False):
        with memoryview(dict_content) as view:
            content = view.tobytes()
        if len(content) < 8:
            raise ValueError("Zstandard dictionary content too short (must have at least eight bytes)")
        self._content = content
        self._raw = bool(is_raw)
        self._dict_id = _pack.dict_id(content)
        if not self._dict_id and not self._raw:
            raise ValueError("invalid Zstandard dictionary")

    def __len__(self):
        return len(self._content)

    def __repr__(self):
        return f"<ZstdDict dict_id={self._dict_id} dict_size={len(self)}>"

    def __reduce__(self):
        raise TypeError("cannot pickle 'ZstdDict' object")

    @property
    def dict_content(self):
        return self._content

    @property
    def dict_id(self):
        return self._dict_id

    @property
    def as_digested_dict(self):
        return self, 0

    @property
    def as_undigested_dict(self):
        return self, 1

    @property
    def as_prefix(self):
        return self, 2


def _parameters(options, encode):
    if options is None:
        return ()
    kind = 'compression' if encode else 'decompression'
    param_type = _compression if encode else _decompression
    wrong_type = _decompression if encode else _compression
    if not isinstance(options, dict):
        raise TypeError('options argument should be a dict object')
    result = []
    for key, value in options.items():
        if wrong_type is not None and isinstance(key, wrong_type):
            raise TypeError(f'option key should not be a {wrong_type.__name__}')
        code = operator.index(key)
        number = operator.index(value)
        if not -(2**31) <= code < 2**31 or not -(2**31) <= number < 2**31:
            raise OverflowError('Python int too large to convert to C int')
        try:
            param = param_type(code) if param_type is not None else None
            low, high = get_param_bounds(code, encode)
        except (ValueError, OverflowError):
            raise ValueError(f"invalid {kind} parameter 'unknown parameter (key {code})'") from None
        if not low <= number <= high:
            label = param.name if param is not None else str(code)
            raise ValueError(f"{kind} parameter '{label}' received an illegal value {number}; the valid range is [{low}, {high}]")
        result.append((code, number))
    return tuple(result)


def _create(encode, level, options, dictionary):
    if level is not None:
        if options is not None:
            raise TypeError('Only one of level or options should be used.')
        level = operator.index(level)
        low, high = get_param_bounds(ZSTD_c_compressionLevel, True)
        if not low <= level <= high:
            val = f' {level}' if -2**31 <= level < 2**31 else ''
            raise ValueError(f'illegal compression level{val}; the valid range is [{low}, {high}]')
    options = _parameters(options, encode)
    content, raw = b'', False
    mode = 1 if encode else 0
    if dictionary is not None:
        if isinstance(dictionary, tuple) and len(dictionary) == 2:
            dictionary, mode = dictionary
            if isinstance(mode, int) and not -2**31 <= mode < 2**31:
                raise OverflowError("Zstandard dictionary mode out of range")
            if not isinstance(mode, int) or mode not in (0, 1, 2):
                raise TypeError('zstd_dict argument should be a ZstdDict object')
        if not isinstance(dictionary, ZstdDict):
            raise TypeError('zstd_dict argument should be a ZstdDict object')
        content, raw = dictionary.dict_content, not dictionary.dict_id
    return _invoke(ZstdError, _pack.zstd, encode, level, options, content, raw, mode)


class ZstdCompressor(Stream):
    __module__ = 'compression.zstd'
    __slots__ = ('_mode',)
    CONTINUE, FLUSH_BLOCK, FLUSH_FRAME = 0, 1, 2

    def __init__(self, level=None, options=None, zstd_dict=None):
        self._handle = _create(True, level, options, zstd_dict)
        self._mode = self.FLUSH_FRAME

    @property
    def last_mode(self):
        return self._mode

    def compress(self, data, mode=CONTINUE):
        mode = operator.index(mode)
        if mode not in (0, 1, 2):
            raise ValueError('Invalid compression mode')
        try:
            result = _invoke(ZstdError, _pack.run, self._handle, data, -1, mode)
        except ZstdError:
            self._mode = self.FLUSH_FRAME
            raise
        self._mode = mode
        return result[0]

    def flush(self, mode=FLUSH_FRAME):
        if operator.index(mode) == 0:
            raise ValueError('Invalid flush mode')
        return self.compress(b'', mode)

    def set_pledged_input_size(self, size):
        if size is not None:
            size = operator.index(size)
            if not 0 <= size < 2**64-2:
                raise ValueError(f'size should be a positive int less than {2**64-2}')
        if self._mode != self.FLUSH_FRAME:
            raise ValueError('set_pledged_input_size requires last_mode == FLUSH_FRAME')
        _invoke(ZstdError, _pack.pledge, self._handle, size)


class ZstdDecompressor(Decoder):
    __module__ = 'compression.zstd'
    __slots__ = ()
    _error = ZstdError

    def __init__(self, zstd_dict=None, options=None):
        self._init(_create(False, None, options, zstd_dict))

