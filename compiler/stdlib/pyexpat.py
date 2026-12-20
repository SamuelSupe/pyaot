"""Python-facing XML callbacks backed by PyAOT's statically linked Expat."""
import _xml_native as _native
import sys
import types
from operator import index as _index

version_info = (2, 11, 0)
EXPAT_VERSION = 'expat_2.11.0'
native_encoding = 'UTF-8'
XML_PARAM_ENTITY_PARSING_NEVER = 0
XML_PARAM_ENTITY_PARSING_UNLESS_STANDALONE = 1
XML_PARAM_ENTITY_PARSING_ALWAYS = 2


class ExpatError(Exception):
    pass


error = ExpatError


def ErrorString(errno):
    return _native.error(errno)


errors = types.ModuleType("pyexpat.errors")
model = types.ModuleType("pyexpat.model")
sys.modules["pyexpat.errors"] = errors
sys.modules["pyexpat.model"] = model
errors.codes = {}
errors.messages = {}
for _code, _label in enumerate("""XML_ERROR_NONE
  XML_ERROR_NO_MEMORY
  XML_ERROR_SYNTAX
  XML_ERROR_NO_ELEMENTS
  XML_ERROR_INVALID_TOKEN
  XML_ERROR_UNCLOSED_TOKEN
  XML_ERROR_PARTIAL_CHAR
  XML_ERROR_TAG_MISMATCH
  XML_ERROR_DUPLICATE_ATTRIBUTE
  XML_ERROR_JUNK_AFTER_DOC_ELEMENT
  XML_ERROR_PARAM_ENTITY_REF
  XML_ERROR_UNDEFINED_ENTITY
  XML_ERROR_RECURSIVE_ENTITY_REF
  XML_ERROR_ASYNC_ENTITY
  XML_ERROR_BAD_CHAR_REF
  XML_ERROR_BINARY_ENTITY_REF
  XML_ERROR_ATTRIBUTE_EXTERNAL_ENTITY_REF
  XML_ERROR_MISPLACED_XML_PI
  XML_ERROR_UNKNOWN_ENCODING
  XML_ERROR_INCORRECT_ENCODING
  XML_ERROR_UNCLOSED_CDATA_SECTION
  XML_ERROR_EXTERNAL_ENTITY_HANDLING
  XML_ERROR_NOT_STANDALONE
  XML_ERROR_UNEXPECTED_STATE
  XML_ERROR_ENTITY_DECLARED_IN_PE
  XML_ERROR_FEATURE_REQUIRES_XML_DTD
  XML_ERROR_CANT_CHANGE_FEATURE_ONCE_PARSING
  XML_ERROR_UNBOUND_PREFIX
  XML_ERROR_UNDECLARING_PREFIX
  XML_ERROR_INCOMPLETE_PE
  XML_ERROR_XML_DECL
  XML_ERROR_TEXT_DECL
  XML_ERROR_PUBLICID
  XML_ERROR_SUSPENDED
  XML_ERROR_NOT_SUSPENDED
  XML_ERROR_ABORTED
  XML_ERROR_FINISHED
  XML_ERROR_SUSPEND_PE
  XML_ERROR_RESERVED_PREFIX_XML
  XML_ERROR_RESERVED_PREFIX_XMLNS
  XML_ERROR_RESERVED_NAMESPACE_URI
  XML_ERROR_INVALID_ARGUMENT
  XML_ERROR_NO_BUFFER
  XML_ERROR_AMPLIFICATION_LIMIT_BREACH
  XML_ERROR_NOT_STARTED""".split()):
    if _code:
        _message = ErrorString(_code)
        errors.codes[_message] = _code
        errors.messages[_code] = _message
        setattr(errors, _label, _message)
for _i, _label in enumerate("EMPTY ANY MIXED NAME CHOICE SEQ".split(), 1):
    setattr(model, "XML_CTYPE_" + _label, _i)
for _i, _label in enumerate("NONE OPT REP PLUS".split()):
    setattr(model, "XML_CQUANT_" + _label, _i)

_handlers = """
StartElementHandler EndElementHandler StartNamespaceDeclHandler EndNamespaceDeclHandler
ProcessingInstructionHandler CharacterDataHandler CommentHandler StartCdataSectionHandler
EndCdataSectionHandler DefaultHandler DefaultHandlerExpand NotStandaloneHandler
StartDoctypeDeclHandler EndDoctypeDeclHandler EntityDeclHandler UnparsedEntityDeclHandler
NotationDeclHandler XmlDeclHandler ElementDeclHandler AttlistDeclHandler ExternalEntityRefHandler
SkippedEntityHandler
""".split()


# Bits 6 and above select the native callbacks that take precedence over
# the default raw-markup handler. Keep in sync with events::install.
_markup = """
StartElementHandler EndElementHandler CharacterDataHandler
StartNamespaceDeclHandler EndNamespaceDeclHandler CommentHandler
ProcessingInstructionHandler StartCdataSectionHandler EndCdataSectionHandler
StartDoctypeDeclHandler EndDoctypeDeclHandler XmlDeclHandler
NotationDeclHandler AttlistDeclHandler EntityDeclHandler ElementDeclHandler
""".split()


class XMLParserType:
    __slots__ = tuple(_handlers) + (
        '_handle', '_separator', '_defer', '_base', '_busy', '_aborted',
        '_input', '_offset', 'intern', 'ordered_attributes', 'specified_attributes',
        'namespace_prefixes', 'buffer_text', 'buffer_size', 'buffer_used',
        'ErrorCode', 'CurrentLineNumber', 'ErrorLineNumber', 'CurrentColumnNumber',
        'ErrorColumnNumber', 'CurrentByteIndex', 'ErrorByteIndex')

    def __setattr__(self, key, value):
        if key in ('buffer_text', 'ordered_attributes', 'specified_attributes', 'namespace_prefixes'):
            value = bool(value)
        elif key == 'buffer_size':
            if not isinstance(value, int):
                raise TypeError('buffer_size must be an integer')
            if value < 1 or value > 2147483647:
                raise ValueError('buffer_size must be greater than zero and at most INT_MAX')
        object.__setattr__(self, key, value)

    def __init__(self, encoding, namespace_separator, intern, *, _handle=None):
        self._handle = _native.create(encoding, namespace_separator) if _handle is None else _handle
        self._input = None
        self._offset = 0
        self._separator = namespace_separator
        self.intern = intern
        self.ordered_attributes = False
        self.specified_attributes = False
        self.namespace_prefixes = False
        self.buffer_text = False
        self.buffer_size = 8192
        self.buffer_used = 0
        self._defer = True
        self._base = None
        self._busy = False
        self._aborted = False
        self.ErrorCode = 0
        self._position(1, 0, -1)
        for key in _handlers:
            setattr(self, key, None)

    def _position(self, line, column, index):
        self.CurrentLineNumber = self.ErrorLineNumber = line
        self.CurrentColumnNumber = self.ErrorColumnNumber = column
        self.CurrentByteIndex = self.ErrorByteIndex = index

    def _name(self, s):
        if self.intern is None or s is None:
            return s
        return self.intern.setdefault(s, s)

    def _fail(self, code):
        self.ErrorCode = code
        line, col = self.ErrorLineNumber, self.ErrorColumnNumber
        exc = error(f"{ErrorString(code)}: line {line}, column {col}")
        exc.code, exc.lineno, exc.offset = code, line, col
        raise exc

    def _dispatch(self, key, args):
        handler = getattr(self, key)
        if key == 'DefaultHandler' and handler is None:
            handler = self.DefaultHandlerExpand
        if key == 'EntityDeclHandler' and args[-1] is not None and self.UnparsedEntityDeclHandler is not None:
            return self.UnparsedEntityDeclHandler(args[0], *args[3:])
        if handler is None:
            return
        if key == "StartElementHandler":
            name, attrs, given = args
            if self.specified_attributes:
                attrs = attrs[:given]
            for i in range(0, len(attrs), 2):
                attrs[i] = self._name(attrs[i])
            if not self.ordered_attributes:
                attrs = dict(zip(attrs[::2], attrs[1::2]))
            return handler(self._name(name), attrs)
        if key in ('EndElementHandler', 'StartNamespaceDeclHandler', 'EndNamespaceDeclHandler'):
            return handler(*(self._name(x) for x in args))
        result = handler(*args)
        if key in ('ExternalEntityRefHandler', 'NotStandaloneHandler'):
            try:
                accepted = _index(result)
            except (TypeError, OverflowError) as exc:
                exc.add_note(f"invalid '{key.removesuffix('Handler')}' event handler return value")
                raise
            if not accepted:
                self._fail(21 if key == 'ExternalEntityRefHandler' else 22)

    def Parse(self, data, isfinal=False):
        if self._busy:
            raise RuntimeError("cannot call Parse() from within a handler")
        if self._aborted:
            self._fail(35)
        self._busy = True
        try:
            flags = int(bool(self.namespace_prefixes))
            flags |= 2 if self.ExternalEntityRefHandler is not None else 0
            flags |= 4 if self.DefaultHandler is not None else 0
            flags |= 8 if self.DefaultHandlerExpand is not None else 0
            flags |= 16 if self.SkippedEntityHandler is not None else 0
            flags |= 32 if self.NotStandaloneHandler is not None else 0
            if flags & 12:
                for i, name in enumerate(_markup, 6):
                    if getattr(self, name) is not None or (name == 'EntityDeclHandler' and self.UnparsedEntityDeclHandler is not None):
                        flags |= 1 << i
            raw = data.encode('utf-8') if isinstance(data, str) else data
            events, code, line, column, index = _native.parse(self._handle, data, bool(isfinal), flags)
            self._input = raw
            pending = []
            for key, args, row, col, offset in events:
                if getattr(self, key) is None:
                    if key == 'DefaultHandler':
                        if self.DefaultHandlerExpand is None:
                            continue
                    elif not (key == 'EntityDeclHandler' and args[-1] is not None and self.UnparsedEntityDeclHandler is not None):
                        continue
                self._position(row, col, offset)
                size = len(args[0].encode()) if self.buffer_text and key == 'CharacterDataHandler' else 0
                if pending and (not size or self.buffer_used + size > self.buffer_size):
                    self.buffer_used = 0
                    self._dispatch('CharacterDataHandler', (''.join(pending),))
                    pending.clear()
                if size and self.buffer_text and size <= self.buffer_size:
                    pending.append(args[0])
                    self.buffer_used += size
                else:
                    self._dispatch(key, args)
            self._position(line, column, index)
            if pending:
                self.buffer_used = 0
                self._dispatch('CharacterDataHandler', (''.join(pending),))
            if code:
                self._fail(code)
            self._offset += len(raw) if isinstance(raw, bytes) else memoryview(raw).nbytes
            return 1
        except BaseException:
            self._aborted = True
            raise
        finally:
            self._input = None
            self._busy = False

    def ParseFile(self, file):
        if self._busy:
            raise RuntimeError("cannot call ParseFile() from within a handler")
        while True:
            block = file.read(2048)
            if not isinstance(block, bytes):
                raise TypeError('read() did not return a bytes object')
            result = self.Parse(block, not block)
            if not block:
                return result

    def SetBase(self, base):
        _native.base(self._handle, base)
        self._base = base

    def GetBase(self):
        return self._base

    def SetParamEntityParsing(self, flag):
        return _native.param(self._handle, flag)

    def GetReparseDeferralEnabled(self):
        return self._defer

    def SetReparseDeferralEnabled(self, enabled):
        if _native.defer(self._handle, bool(enabled)):
            self._defer = bool(enabled)

    def GetInputContext(self):
        if self._input is None:
            return None
        offset = self.CurrentByteIndex - self._offset
        if offset < 0:
            return None
        return bytes(self._input)[offset:]

    def ExternalEntityParserCreate(self, context, encoding=None, /):
        handle = _native.child(self._handle, context, encoding)
        child = XMLParserType(encoding, self._separator, self.intern, _handle=handle)
        child._base = self._base
        for key in _handlers:
            setattr(child, key, getattr(self, key))
        for key in ('ordered_attributes', 'specified_attributes', 'namespace_prefixes', 'buffer_text', 'buffer_size'):
            setattr(child, key, getattr(self, key))
        child.SetReparseDeferralEnabled(self._defer)
        return child

    def UseForeignDTD(self, flag=True, /):
        status = _native.foreign(self._handle, bool(flag))
        if status:
            self._fail(status)

    def _limit(self, setter, threshold):
        if not setter(self._handle, _index(threshold)):
            raise ExpatError('parser must be a root parser')

    def _factor(self, setter, max_factor):
        if isinstance(max_factor, (str, bytes, bytearray)):
            raise TypeError('max_factor must be a real number')
        factor = float(max_factor)
        if not factor >= 1.0:
            raise ExpatError("'max_factor' must be at least 1.0")
        if not setter(self._handle, factor):
            raise ExpatError('parser must be a root parser')

    def SetBillionLaughsAttackProtectionActivationThreshold(self, threshold, /):
        self._limit(_native.entity_limit, threshold)

    def SetBillionLaughsAttackProtectionMaximumAmplification(self, max_factor, /):
        self._factor(_native.entity_factor, max_factor)

    def SetAllocTrackerActivationThreshold(self, threshold, /):
        self._limit(_native.alloc_limit, threshold)

    def SetAllocTrackerMaximumAmplification(self, max_factor, /):
        self._factor(_native.alloc_factor, max_factor)


_default = object()


def ParserCreate(encoding=None, namespace_separator=None, intern=_default):
    if namespace_separator is not None:
        if not isinstance(namespace_separator, str):
            raise TypeError(f"ParserCreate() argument 'namespace_separator' must be str or None, not {type(namespace_separator).__name__}")
        if len(namespace_separator.encode('utf-8')) > 1:
            raise ValueError('namespace_separator must be at most one character, omitted, or None')
    if intern is _default:
        intern = {}
    if intern is not None and not isinstance(intern, dict):
        raise TypeError('intern must be a dictionary')
    return XMLParserType(encoding, namespace_separator, intern)

