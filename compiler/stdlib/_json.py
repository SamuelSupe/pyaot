"""Native scan and encode primitives for the bundled JSON package."""
import _json_native


def encode_basestring(value, /):
    return _json_native.quote(value, ensure_ascii=False)


def encode_basestring_ascii(value, /):
    return _json_native.quote(value, ensure_ascii=True)


def scanstring(s, end, strict=True, /):
    return _json_native.scanstring(s, end, strict=strict)


class Scanner:
    def __init__(self, context):
        self.strict = bool(context.strict)
        self.object_hook = context.object_hook
        self.object_pairs_hook = context.object_pairs_hook
        self.array_hook = context.array_hook
        self.parse_float = context.parse_float
        self.parse_int = context.parse_int
        self.parse_constant = context.parse_constant

    def __call__(self, string, idx):
        return _json_native.scan(string, idx, strict=self.strict,
            object_hook=self.object_hook, object_pairs_hook=self.object_pairs_hook,
            array_hook=self.array_hook, parse_int=self.parse_int,
            parse_float=self.parse_float, parse_constant=self.parse_constant)


class Encoder:
    def __init__(self, markers, default, encoder, indent, key_separator,
                 item_separator, sort_keys, skipkeys, allow_nan):
        if markers is not None and not isinstance(markers, dict):
            raise TypeError("make_encoder() argument 1 must be dict or None, not " + type(markers).__name__)
        self.markers = markers
        self.default = default
        self.encoder = encoder
        self.indent = indent
        self.key_separator = key_separator
        self.item_separator = item_separator
        self.sort_keys = sort_keys
        self.skipkeys = skipkeys
        self.allow_nan = allow_nan

    def __call__(self, obj, current_indent_level, /):
        return (_json_native.encode(obj, check_circular=self.markers is not None,
            default=self.default, ensure_ascii=self.encoder is encode_basestring_ascii,
            indent=self.indent, separators=(self.item_separator,self.key_separator),
            sort_keys=self.sort_keys, skipkeys=self.skipkeys, allow_nan=self.allow_nan,
            level=current_indent_level, encoder=self.encoder,
            native_quote=self.encoder is encode_basestring or self.encoder is encode_basestring_ascii),)


make_encoder = Encoder
make_scanner = Scanner
