"""Codec registry and incremental bridges to the native Unicode primitives."""
import _native_io as _io

_search = []
_cache = {}
_handlers = {}
_custom = {}


def _normalize_encoding(encoding, /):
    if not isinstance(encoding, str):
        raise TypeError(f"_normalize_encoding() argument 'encoding' must be str, not {type(encoding).__name__}")
    chars = []
    separator = False
    for ch in encoding:
        if ch == '.' or (ch.isascii() and ch.isalnum()):
            if separator and chars:
                chars.append('_')
            chars.append(ch)
            separator = False
        else:
            separator = True
    return ''.join(chars)


def register(search_function, /):
    if not callable(search_function):
        raise TypeError("argument must be callable")
    _search.append(search_function)


def unregister(search_function, /):
    if search_function in _search:
        _search.remove(search_function)
        _cache.clear()


def register_error(name, handler, /):
    if not isinstance(name, str) or not callable(handler):
        raise TypeError("handler must be callable and name must be str")
    _handlers[name] = handler
    _custom[name] = handler


def _unregister_error(name, /):
    if name in _standard:
        raise ValueError("cannot unregister a built-in error handler")
    _custom.pop(name, None)
    return _handlers.pop(name, None) is not None


def lookup_error(name, /):
    if not isinstance(name,str):
        raise TypeError("name must be a str")
    if name not in _handlers:
        raise LookupError(f"unknown error handler name '{name}'")
    return _handlers[name]


def _escape_char(ch):
    n = ord(ch)
    if n < 256:
        return f'\\x{n:02x}'
    if n < 65536:
        return f'\\u{n:04x}'
    return f'\\U{n:08x}'


def _named_escape(ch):
    import unicodedata
    name = unicodedata.name(ch, None)
    return '\\N{' + name + '}' if name is not None else _escape_char(ch)


def _surrogatepass(exc, data, start, end, decode):
    spelling = exc.encoding.lower().replace('_','-')
    if spelling != 'cp65001':
        if not spelling.startswith('utf'):
            raise exc
        width = spelling[3:].removeprefix('-')
        if width not in ('8','16','32','16le','16be','32le','32be','16-le','16-be','32-le','32-be'):
            raise exc
    try:
        enc = _io._canonical(spelling)
    except LookupError:
        enc = None
    if enc in ('utf-16','utf-32'):
        enc += '-le'
    if enc not in ('utf-8','utf-16-le','utf-16-be','utf-32-le','utf-32-be'):
        raise exc
    if decode:
        count = 3 if enc == 'utf-8' else 2 if enc.startswith('utf-16') else 4
        chunk = exc.object[start:start+count]
        if len(chunk) == count:
            try:
                value = _io._raw_codec(chunk, enc, 'surrogatepass', True)
            except UnicodeError:
                value = ''
            if len(value) == 1 and 0xd800 <= ord(value) <= 0xdfff:
                return value, start + count
    elif all(0xd800 <= ord(ch) <= 0xdfff for ch in data):
        return _io._raw_codec(data, enc, 'surrogatepass', False), end
    raise exc


def _policy(name):
    def handle(exc, /):
        cls = type(exc)
        if name == 'strict' and issubclass(cls, BaseException):
            raise exc
        decode = issubclass(cls, UnicodeDecodeError)
        encode = issubclass(cls, UnicodeEncodeError)
        translate = issubclass(cls, UnicodeTranslateError)
        if not (decode or encode or translate):
            raise TypeError('codec error handler expects a Unicode conversion error')
        obj = getattr(exc, 'object', None)
        if not isinstance(obj, bytes if decode else str):
            raise TypeError('invalid exception object')
        end = min(max(1, exc.end), len(obj))
        start = max(0, min(exc.start, len(obj)-1))
        data = obj[start:end]
        if name == 'ignore':
            return '', end
        if name == 'replace':
            return ('?' * len(data) if encode else '\ufffd' * (1 if decode else len(data))), end
        if name == 'backslashreplace':
            if decode:
                return ''.join(f'\\x{b:02x}' for b in data), end
            return ''.join(_escape_char(ch) for ch in data), end
        if name == 'xmlcharrefreplace' and encode:
            return ''.join(f'&#{ord(ch)};' for ch in data), end
        if name == 'namereplace' and encode:
            return ''.join(_named_escape(ch) for ch in data), end
        if name == 'surrogateescape' and not translate:
            if decode:
                chars = []
                for byte in data[:4]:
                    if byte < 128:
                        break
                    chars.append(chr(0xdc00 + byte))
                if chars:
                    return ''.join(chars), start+len(chars)
            elif all(0xdc80 <= ord(ch) <= 0xdcff for ch in data):
                return bytes(ord(ch)-0xdc00 for ch in data), end
            raise exc
        if name == 'surrogatepass' and not translate:
            return _surrogatepass(exc, data, start, end, decode)
        raise TypeError(f"don't know how to handle {name} in error callback")
    return handle


for _name in ('strict', 'ignore', 'replace', 'backslashreplace', 'xmlcharrefreplace',
              'namereplace', 'surrogatepass', 'surrogateescape'):
    _handlers[_name] = _policy(_name)
_standard = _handlers.copy()


def _partial(raw, name, errors, final):
    end = len(raw)
    if not final:
        if name in ('utf-7','raw-unicode-escape','unicode-escape','gbk','gb18030','gb2312','big5','cp950','euc_kr','cp949','euc_jp','shift_jis','cp932'):
            return _io._partial_multibyte(raw, name, errors)
        if name in ('utf-8', 'utf-8-sig'):
            if name == 'utf-8-sig' and end < 3 and b'\xef\xbb\xbf'.startswith(raw):
                return '', 0
            j = end - 1
            while j >= 0 and end-j <= 3 and 128 <= raw[j] < 192:
                j -= 1
            if j >= 0:
                lead = raw[j]
                n = 2 if 194 <= lead <= 223 else 3 if 224 <= lead <= 239 else 4 if 240 <= lead <= 244 else 0
                if 0 < end - j < n:
                    part = raw[j:]
                    if (len(part) == 1 or not ((lead == 224 and part[1] < 160) or
                                              (lead == 237 and part[1] >= 160 and errors != 'surrogatepass') or
                                              (lead == 240 and part[1] < 144) or
                                              (lead == 244 and part[1] >= 144))):
                        end = j
        elif name.startswith('utf-16'):
            end -= end % 2
            if end >= 2:
                big = name.endswith('-be') or name == 'utf-16' and raw.startswith(b'\xfe\xff')
                if 216 <= raw[end-2 if big else end-1] < 220:
                    end -= 2
        elif name.startswith('utf-32'):
            end -= end % 4
    return raw[:end].decode(name, errors), end


def _text(name):
    import codecs
    advertised = {'latin-1':'iso8859-1'}.get(name,name)
    bom = {'utf-8-sig': (codecs.BOM_UTF8,None,'utf-8'),
           'utf-16': (codecs.BOM_UTF16_LE,codecs.BOM_UTF16_BE,'utf-16-le'),
           'utf-32': (codecs.BOM_UTF32_LE,codecs.BOM_UTF32_BE,'utf-32-le')}.get(name)

    def enc(text, errors='strict'):
        return text.encode(name,errors),len(text)

    def dec(source, errors='strict'):
        raw = memoryview(source).tobytes()
        return raw.decode(name,errors),len(raw)

    class Encoder(codecs.IncrementalEncoder):
        def __init__(self, errors='strict'):
            super().__init__(errors)
            self.reset()

        def encode(self, input, final=False):
            codec = name if self.first or not bom else bom[2]
            result = input.encode(codec, self.errors)
            self.first = False
            return result

        def reset(self):
            self.first = True

        def getstate(self):
            return (1 if name == 'utf-8-sig' else 2) if self.first and bom else 0

        def setstate(self, state):
            self.first = bool(state)

    class Decoder(codecs.IncrementalDecoder):
        def __init__(self, errors='strict'):
            super().__init__(errors)
            self.reset()

        def reset(self):
            self.pending = b''
            self.codec = name

        def decode(self, input, final=False):
            raw = self.pending + memoryview(input).tobytes()
            if bom and self.codec == name:
                little, big, plain = bom
                if len(raw) < len(little) and not final and (big or little.startswith(raw)):
                    self.pending = raw
                    return ''
                if raw.startswith(little):
                    self.codec = plain
                    raw = raw[len(little):]
                elif big and raw.startswith(big):
                    self.codec = plain[:-2] + 'be'
                    raw = raw[len(big):]
                elif not big:
                    self.codec = plain
                elif len(raw) >= len(little):
                    raise UnicodeError(name.upper() + ' stream does not start with BOM')
            out, consumed = _partial(raw, self.codec, self.errors, final)
            self.pending = raw[consumed:]
            return out

        def getstate(self):
            flag = 0
            if bom and self.codec == name:
                flag = 1 if not bom[1] else 2
            elif bom and self.codec.endswith('-be'):
                flag = 1
            return self.pending, flag

        def setstate(self, state):
            self.pending, flag = state
            self.codec = name
            if bom:
                if flag == 0:
                    self.codec = bom[2]
                elif flag == 1 and bom[1]:
                    self.codec = bom[2][:-2] + 'be'

    class Reader(codecs.StreamReader):
        def decode(self, data, errors='strict'):
            return _partial(data, name, errors, False)

    class Writer(codecs.StreamWriter):
        def encode(self, text, errors='strict'):
            return enc(text, errors)

    return codecs.CodecInfo(enc, dec, Reader, Writer, Encoder, Decoder, advertised)


def lookup(encoding, /):
    if not isinstance(encoding, str):
        raise TypeError('encoding must be a str')
    if '\0' in encoding:
        raise ValueError('embedded null character')
    if not encoding.isascii():
        encoding.encode('utf-8', 'strict')
    key = encoding.lower().replace(' ', '-')
    if key in _cache:
        return _cache[key]
    # Search the statically linked modules first, using Python's alias table.
    # Legacy maps compiled into the native library have no module dependency.
    import encodings
    result = encodings.search_function(key)
    if result is None:
        try:
            canonical = _io._canonical(encoding)
        except LookupError:
            for search in _search:
                if search is not encodings.search_function:
                    result = search(key)
                    if result is not None:
                        break
            if result is None:
                raise
        else:
            result = _text(canonical)
    if not isinstance(result, tuple) or len(result) != 4:
        raise TypeError('codec search functions must return 4-tuples')
    _cache[key] = result
    return result


_missing = object()


def _invoke(func, obj, encoding, errors, decoding):
    try:
        answer = func(obj) if errors is _missing else func(obj, errors)
    except BaseException as exc:
        action = "decoding" if decoding else "encoding"
        exc.add_note(f"{action} with {encoding!r} codec failed")
        raise
    if not isinstance(answer, tuple) or len(answer) != 2:
        raise TypeError("codec must return a tuple (object, integer)")
    return answer[0]


def encode(obj, encoding='utf-8', errors=_missing):
    return _invoke(lookup(encoding)[0], obj, encoding, errors, False)


def decode(obj, encoding='utf-8', errors=_missing):
    return _invoke(lookup(encoding)[1], obj, encoding, errors, True)


def _primitive(operation, input, errors=None, *args):
    import operator
    if errors is None:
        errors = "strict"
    if not isinstance(errors, str):
        raise TypeError("codec error handler must be str or None")
    if '\0' in errors:
        raise ValueError("embedded null character")
    name, _, action = operation.rpartition('_')
    extended = name.endswith('_ex')
    name = name.removesuffix('_ex').replace('_', '-')
    byteorder = 0
    if extended or (action == 'encode' and name in ('utf-16', 'utf-32')):
        if args:
            byteorder = operator.index(args[0])
            if not -2147483648 <= byteorder <= 2147483647:
                raise OverflowError("byteorder out of range")
            args = args[1:]
        if byteorder:
            name += '-le' if byteorder < 0 else '-be'
    if action == 'encode' and name != 'readbuffer':
        if args or not isinstance(input, str):
            raise TypeError(f"{operation} expects a string")
        return str.encode(input, name, errors), len(input)
    if isinstance(input, str) and name in ('readbuffer', 'unicode-escape', 'raw-unicode-escape'):
        raw = input.encode("utf-8")
    else:
        with memoryview(input) as view:
            if not view.c_contiguous:
                raise BufferError("underlying buffer is not C-contiguous")
            raw = view.tobytes()
    if len(args) > 1 or args and name in ('readbuffer', 'ascii', 'latin-1'):
        raise TypeError(f"too many arguments for {operation}")
    if name == 'readbuffer':
        return raw, len(raw)
    final = bool(args[0]) if args else not name.startswith('utf-')
    value, consumed = _partial(raw, name, errors, final)
    if name == 'unicode-escape' and errors not in _custom:
        _warn_escape(raw[:consumed])
    if extended:
        if not byteorder:
            big = b'\xfe\xff' if name == 'utf-16' else b'\0\0\xfe\xff'
            if raw.startswith(big):
                byteorder = 1
            elif raw.startswith(big[::-1]):
                byteorder = -1
        return value, consumed, byteorder
    return value, consumed


globals().update(_io._codec_functions)


def _open(*args, **kwargs):
    import _pyio
    return _pyio.open(*args, **kwargs)


def _convert(obj, encoding, errors, decoding):
    """Dispatch str/bytes methods, keeping implicit strict distinct from explicit."""
    try:
        name = _io._canonical(encoding)
    except LookupError:
        name = None
    if name is not None:
        return _recover(obj, name, 'strict' if errors is None else errors, decoding)
    codec = lookup(encoding)
    action = 'decode' if decoding else 'encode'
    if not getattr(codec, '_is_text_encoding', True):
        raise LookupError(f"{encoding!r} is not a text encoding; use codecs.{action}() to handle arbitrary codecs")
    source = memoryview(obj) if decoding else obj
    value = _invoke(codec[1 if decoding else 0], source, encoding,
                    _missing if errors is None else errors, decoding)
    expected = str if decoding else bytes
    if not isinstance(value, expected):
        raise TypeError(f"{encoding!r} {action}r returned '{type(value).__name__}' instead of "
                        f"'{expected.__name__}'; use codecs.{action}() to {action} to arbitrary types")
    return value


def _recover(source, name, policy, decoding):
    # Handle the BOM once. All callback indices are in the original byte
    # sequence or in Unicode code points. A handler is allowed to seek back.
    empty = '' if decoding else b''
    parts = []
    start = 0
    encoding = name
    if name == 'utf-8-sig':
        name = encoding = 'utf-8'
        if decoding:
            source = source.removeprefix(b'\xef\xbb\xbf')
        else:
            parts.append(b'\xef\xbb\xbf')
    width = 2 if name.startswith('utf-16') else 4 if name.startswith('utf-32') else 1
    if name in ('utf-16', 'utf-32'):
        little, big = ((b'\xff\xfe', b'\xfe\xff') if width == 2 else
                       (b'\xff\xfe\x00\x00', b'\x00\x00\xfe\xff'))
        if decoding:
            name += '-be' if source.startswith(big) else '-le'
            if source.startswith((big, little)):
                start = width
        else:
            parts.append(little)
            name += '-le'
    handler = None
    while start < len(source):
        try:
            parts.append(_io._raw_codec(source[start:], name, 'strict', decoding))
            if decoding and name == 'unicode-escape':
                _warn_escape(source[start:])
        except (UnicodeDecodeError, UnicodeEncodeError) as err:
            left, right = start + err.start, start + err.end
            kind = UnicodeDecodeError if decoding else UnicodeEncodeError
            label = encoding if width > 1 and not decoding else err.encoding
            error = kind(label, source, left, right, err.reason)
        else:
            break
        if left > start:
            parts.append(_io._raw_codec(source[start:left], name, 'strict', decoding))
        if handler is None:
            handler = lookup_error(policy)
        answer = handler(error)
        if not isinstance(answer, tuple) or len(answer) != 2:
            raise TypeError("error handler must return a (replacement, integer) tuple")
        replacement, position = answer
        if decoding:
            if not isinstance(replacement, str):
                raise TypeError("decoding error handler must return (str, int) tuple")
            if not isinstance(error.object, bytes):
                raise TypeError("object attribute must be bytes")
            source = error.object
        elif isinstance(replacement, str):
            if name.startswith('utf-') and not replacement.isascii():
                raise error
            try:
                replacement = _io._raw_codec(replacement, name, 'strict', False)
            except UnicodeEncodeError:
                raise error from None
        elif not isinstance(replacement, bytes):
            raise TypeError("encoding error handler must return (str/bytes, int) tuple")
        elif len(replacement) % width:
            raise error
        if not isinstance(position, int):
            raise TypeError("position from error handler must be an integer")
        start = len(source) + position if position < 0 else position
        if start < 0 or start > len(source):
            raise IndexError(f"position {position} from error handler out of bounds")
        parts.append(replacement)
    return empty.join(parts)


def _warn_escape(data):
    if b'\\' not in data:
        return
    import warnings
    i = 0
    while i + 1 < len(data):
        if data[i] != 92:
            i += 1
            continue
        i += 1
        ch = data[i]
        if ch in b'01234567':
            digits = data[i:i+3]
            if (len(digits) == 3 and all(x in b'01234567' for x in digits)
                    and int(digits, 8) > 255):
                text = digits.decode('ascii')
                warnings.warn(f'"\\{text}" is an invalid octal escape sequence', DeprecationWarning)
                return
        elif ch not in b'\\\'"abfnrtv\nuUxN':
            warnings.warn(f'"\\{chr(ch)}" is an invalid escape sequence', DeprecationWarning)
            return
        i += 1


def charmap_build(table, /):
    if not isinstance(table, str) or not table:
        raise TypeError('bad argument type for built-in operation')
    return {ord(ch): i for i,ch in enumerate(table[:256]) if ord(ch) != 65534}


def _map_value(mapping, n, decode):
    try:
        value = mapping[n]
    except LookupError:
        return None
    if value is None:
        return None
    if decode:
        if isinstance(value, int):
            if not 0 <= value <= 0x10ffff:
                raise TypeError('character mapping must be in range(0x110000)')
            value = chr(value)
        if not isinstance(value, str):
            raise TypeError('character mapping must return integer, None or str')
        return None if value == '\ufffe' else value
    if isinstance(value, int) and 0 <= value <= 255:
        return bytes([value])
    if not isinstance(value, bytes):
        raise TypeError('character mapping must return integer in range(256), None or bytes')
    return value


def _repair(exc, handler, decode):
    result = handler(exc)
    if not isinstance(result, tuple) or len(result) != 2:
        raise TypeError("error handler must return a (replacement, integer) tuple")
    text,pos = result
    if not isinstance(text, str if decode else (str, bytes)) or not isinstance(pos, int):
        raise TypeError('invalid error handler result')
    if decode and not isinstance(exc.object, bytes):
        raise TypeError('object attribute must be bytes')
    if pos < 0:
        pos += len(exc.object)
    if not 0 <= pos <= len(exc.object):
        raise IndexError('position from error handler out of bounds')
    return text,pos


def charmap_decode(data, errors=None, mapping=None, /):
    data = memoryview(data).tobytes()
    size = len(data)
    if mapping is None:
        return data.decode('latin1'), size
    parts = []
    i = 0
    while i < len(data):
        value = _map_value(mapping, data[i], True)
        if value is None:
            exc = UnicodeDecodeError('charmap', data, i, i+1, 'character maps to <undefined>')
            value,i = _repair(exc, lookup_error('strict' if errors is None else errors), True)
            data = exc.object
        else:
            i += 1
        parts.append(value)
    return ''.join(parts),size


def charmap_encode(data, errors=None, mapping=None, /):
    if not isinstance(data,str):
        raise TypeError("charmap_encode expects a str")
    if errors is None:
        errors = 'strict'
    if mapping is None:
        return data.encode('latin1',errors), len(data)
    out = bytearray()
    i = 0
    while i < len(data):
        value = _map_value(mapping,ord(data[i]),False)
        if value is not None:
            out.extend(value)
            i += 1
            continue
        end = i+1
        while end < len(data) and _map_value(mapping,ord(data[end]),False) is None:
            end += 1
        exc = UnicodeEncodeError('charmap', data, i, end, 'character maps to <undefined>')
        replacement,i = _repair(exc,lookup_error(errors),False)
        if isinstance(replacement, bytes):
            out.extend(replacement)
        else:
            for ch in replacement:
                piece = _map_value(mapping,ord(ch),False)
                if piece is None:
                    raise exc
                out.extend(piece)
    return bytes(out), len(data)


def escape_encode(data, errors='strict', /):
    if not isinstance(data, bytes):
        raise TypeError("escape_encode() requires bytes")
    if errors is not None and not isinstance(errors, str):
        raise TypeError("expected str or None for errors")
    simple = {9: b"\\t", 10: b"\\n", 13: b"\\r", 39: b"\\'", 92: b"\\\\"}
    out = bytearray()
    for b in data:
        if b in simple:
            out.extend(simple[b])
        elif 32 <= b < 127:
            out.append(b)
        else:
            out.extend(b"\\x%02x" % b)
    return bytes(out), len(data)


def escape_decode(data, errors='strict', /):
    if errors is not None and not isinstance(errors, str):
        raise TypeError("expected str or None for errors")
    raw = data.encode("utf-8") if isinstance(data, str) else memoryview(data).tobytes()
    simple = {97: 7, 98: 8, 116: 9, 110: 10, 118: 11, 102: 12, 114: 13,
              34: 34, 39: 39, 92: 92}
    out = bytearray()
    pos = 0
    warning = None
    while pos < len(raw):
        start = raw.find(b'\\', pos)
        if start < 0:
            out.extend(raw[pos:])
            break
        out.extend(raw[pos:start])
        if start + 1 == len(raw):
            raise ValueError("Trailing \\ in string")
        c = raw[start + 1]
        pos = start + 2
        if c in simple:
            out.append(simple[c])
        elif c == 10:
            continue
        elif 48 <= c <= 55:
            while pos < min(start + 4, len(raw)) and 48 <= raw[pos] <= 55:
                pos += 1
            value = int(raw[start + 1:pos], 8)
            if value > 255 and warning is None:
                warning = f'"\\{value:o}" is an invalid octal escape sequence'
            out.append(value & 255)
        elif c == 120:
            while pos < min(start + 4, len(raw)) and raw[pos] in b'0123456789abcdefABCDEF':
                pos += 1
            if pos == start + 4:
                out.append(int(raw[start + 2:pos], 16))
            elif errors in (None, 'strict'):
                raise ValueError(f"invalid \\x escape at position {start}")
            elif errors == 'replace':
                out.append(63)
            elif errors != 'ignore':
                raise ValueError(f"decoding error; unknown error handling code: {errors}")
        else:
            if warning is None:
                warning = f'"\\{chr(c)}" is an invalid escape sequence'
            out.extend(raw[start:pos])
    if warning is not None:
        import warnings
        warnings.warn(warning, DeprecationWarning, stacklevel=2)
    return bytes(out), len(raw)

