"""Task-local contexts. The native scheduler owns the active dictionary."""
from _native_context import current as _current, swap as _swap

__all__ = ["Context", "ContextVar", "Token", "copy_context"]
_absent = object()


from _types import GenericAlias as _GenericAlias
from collections.abc import Mapping as _Mapping


class _TokenMissing:
    __slots__ = ()

    def __repr__(self):
        return '<Token.MISSING>'


class Token:
    __class_getitem__ = classmethod(_GenericAlias)
    __slots__ = ('_context', '_var', '_old', '_used')
    MISSING = _TokenMissing()

    def __init_subclass__(cls):
        raise TypeError("type '_contextvars.Token' is not an acceptable base type")

    def __new__(cls, *args, **kwargs):
        raise RuntimeError('Tokens can only be created by ContextVars')

    def __repr__(self):
        used = ' used' if self._used else ''
        return f'<Token{used} var={self._var!r} at {id(self):#x}>'

    def __init__(self, var, context, old, /):
        self._context = context
        self._var = var
        self._old = old
        self._used = False

    @property
    def var(self):
        return self._var

    @property
    def old_value(self):
        return self._old

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.var.reset(self)


class ContextVar:
    __class_getitem__ = classmethod(_GenericAlias)
    __slots__ = ('_name', '_default')

    def __init_subclass__(cls):
        raise TypeError("type '_contextvars.ContextVar' is not an acceptable base type")

    def __repr__(self):
        default = '' if self._default is _absent else f' default={self._default!r}'
        return f'<ContextVar name={self._name!r}{default} at {id(self):#x}>'

    def __init__(self, *args, default=_absent):
        if len(args) != 1:
            raise TypeError(f'ContextVar() takes exactly 1 positional argument ({len(args)} given)')
        name = args[0]
        if not isinstance(name, str):
            raise TypeError("context variable name must be a str")
        hash(name)
        self._name = name
        self._default = default

    @property
    def name(self):
        return self._name

    def get(self, default=_absent, /):
        value = _current().get(self, default)
        if value is _absent:
            value = self._default
        if value is _absent:
            raise LookupError(self)
        return value

    def set(self, value, /):
        context = _current()
        token = object.__new__(Token)
        token.__init__(self, context, context.get(self, Token.MISSING))
        context[self] = value
        return token

    def reset(self, token, /):
        if not isinstance(token, Token):
            raise TypeError("expected a Token")
        if token._used:
            raise RuntimeError(f'{token!r} has already been used once')
        if token.var is not self:
            raise ValueError(f'{token!r} was created by a different ContextVar')
        if token._context is not _current():
            raise ValueError(f'{token!r} was created in a different Context')
        token._used = True
        if token.old_value is Token.MISSING:
            _current().pop(self, None)
        else:
            _current()[self] = token.old_value


class Context:
    __slots__ = ('_data', '_entered', '__weakref__')

    def __init_subclass__(cls):
        raise TypeError("type '_contextvars.Context' is not an acceptable base type")

    def __init__(self, *args, **kwargs):
        if args or kwargs:
            raise TypeError("Context() does not accept any arguments")
        self._data = {}
        self._entered = False

    def run(self, callable, /, *args, **kwargs):
        if self._entered:
            raise RuntimeError("cannot enter context: context is already entered")
        self._entered = True
        saved = _swap(self._data)
        try:
            return callable(*args, **kwargs)
        finally:
            _swap(saved)
            self._entered = False
            # Traceback frames can outlive the callback. Release its bound
            # receiver as soon as execution has left this context.
            del callable, args, kwargs

    def copy(self):
        duplicate = Context()
        duplicate._data = self._data.copy()
        return duplicate

    def __len__(self):
        return len(self._data)

    def __eq__(self, other):
        if isinstance(other, Context):
            return self._data == other._data
        return NotImplemented

    def __iter__(self):
        return iter(self._data)

    def __getitem__(self, key):
        if not isinstance(key, ContextVar):
            raise TypeError(f'a ContextVar key was expected, got {key!r}')
        return self._data[key]

    def __contains__(self, key):
        if not isinstance(key, ContextVar):
            raise TypeError(f'a ContextVar key was expected, got {key!r}')
        return key in self._data

    def get(self, key, default=None, /):
        return self[key] if key in self else default

    def keys(self):
        return iter(self._data)

    def values(self):
        return iter(self._data.values())

    def items(self):
        return iter(self._data.items())


_Mapping.register(Context)


def copy_context():
    result = Context()
    result._data = _current().copy()
    return result
