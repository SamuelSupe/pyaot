"""Python 3.15 syntax nodes generated from PSF Parser/Python.asdl.

The native entry point converts parsed syntax to data. No code object,
bytecode, or executable is produced or accepted here.
"""
import _syntax

PyCF_ALLOW_TOP_LEVEL_AWAIT = 8192
PyCF_ONLY_AST = 1024
PyCF_OPTIMIZED_AST = 33792
PyCF_TYPE_COMMENTS = 4096
_location = ('lineno', 'col_offset', 'end_lineno', 'end_col_offset')


class AST:
    __module__ = 'ast'
    _fields = __match_args__ = ()
    _attributes = ()
    _optional = ()
    _lists = ()

    def __init__(self, /, *args, **kwargs):
        cls = type(self)
        name = ('ast.' if cls.__module__ == 'ast' else '') + cls.__qualname__
        if _is_abstract(cls):
            import warnings
            warnings.warn(f"Constructing an abstract AST node {name} is deprecated",
                          DeprecationWarning, stacklevel=2)
        try:
            fields = cls._fields
        except AttributeError:
            raise AttributeError(f"type object '{name}' has no attribute '_fields'") from None
        if len(args) > len(fields):
            raise TypeError(f'{name} constructor takes at most {len(fields)} positional arguments')
        types = getattr(cls, '_field_types', None)
        missing = []
        for i, key in enumerate(fields):
            if i < len(args):
                if key in kwargs:
                    raise TypeError(f"{name} got multiple values for argument {key!r}")
                value = args[i]
            elif key in kwargs:
                value = kwargs.pop(key)
            elif types is None:
                continue
            elif key not in types:
                raise TypeError(f"Field {key!r} is missing from {name}._field_types")
            elif key in self._lists or getattr(types[key], '__origin__', None) is list:
                value = []
            elif key in self._optional or type(None) in getattr(types[key], '__args__', ()):
                value = None
            elif types[key] is expr_context:
                value = Load()
            elif hasattr(cls, key):
                continue
            else:
                missing.append(repr(key))
                continue
            setattr(self, key, value)
        if missing:
            count = len(missing)
            names = missing[0] if count == 1 else ', '.join(missing[:-1]) + (' and ' if count == 2 else ', and ') + missing[-1]
            plural = '' if count == 1 else 's'
            raise TypeError(f"{name}.__init__ missing {count} required positional argument{plural}: {names}")
        for key, value in kwargs.items():
            if key not in self._attributes:
                raise TypeError(f"{name}.__init__ got an unexpected keyword argument {key!r}")
            setattr(self, key, value)

    def __replace__(self, /, **changes):
        for name in self._fields + self._attributes:
            if name not in changes and hasattr(self, name):
                changes[name] = getattr(self, name)
        return type(self)(**changes)

    def __repr__(self):
        return _node_repr(self, 3)

    def __reduce__(self):
        return _reconstruct, (type(self),), self.__dict__


def _node_repr(value, depth):
    if isinstance(value, AST):
        name = type(value).__name__
        if not depth:
            return name + '(...)'
        fields = (k + '=' + _node_repr(getattr(value, k), depth - 1)
                  for k in value._fields)
        return name + '(' + ', '.join(fields) + ')'
    if isinstance(value, list):
        if len(value) > 2:
            return '[' + _node_repr(value[0], depth) + ', ..., ' + _node_repr(value[-1], depth) + ']'
        return '[' + ', '.join(_node_repr(child, depth) for child in value) + ']'
    return repr(value)


def _invalid_keyword(cls, args, keywords):
    name = ('ast.' if cls.__module__ == 'ast' else '') + cls.__qualname__
    for key in keywords:
        if not isinstance(key, str):
            if key in cls._fields[:len(args)]:
                raise TypeError(f"{name} got multiple values for argument {key!r}")
            if key in cls._fields or key in cls._attributes:
                raise TypeError(f"attribute name must be string, not '{type(key).__name__}'")
            raise TypeError(f"{name}.__init__ got an unexpected keyword argument {key!r}")


def _is_abstract(cls):
    return cls in _abstract


def _reconstruct(cls):
    return object.__new__(cls)


def _parse(source, filename, mode, type_comments, feature_version, optimize, module=None):
    return _syntax.parse(source, filename, mode, type_comments, feature_version, optimize, globals(), module)


class mod(AST):
    __module__ = 'ast'


class Module(mod):
    __module__ = 'ast'
    _fields = __match_args__ = ('body', 'type_ignores')
    _lists = ('body', 'type_ignores')


class Interactive(mod):
    __module__ = 'ast'
    _fields = __match_args__ = ('body',)
    _lists = ('body',)


class Expression(mod):
    __module__ = 'ast'
    _fields = __match_args__ = ('body',)


class FunctionType(mod):
    __module__ = 'ast'
    _fields = __match_args__ = ('argtypes', 'returns')
    _lists = ('argtypes',)


class stmt(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None


class FunctionDef(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'args', 'body', 'decorator_list', 'returns', 'type_comment', 'type_params')
    _lists = ('body', 'decorator_list', 'type_params')
    _optional = ('returns', 'type_comment')
    returns = type_comment = None


class AsyncFunctionDef(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'args', 'body', 'decorator_list', 'returns', 'type_comment', 'type_params')
    _lists = ('body', 'decorator_list', 'type_params')
    _optional = ('returns', 'type_comment')
    returns = type_comment = None


class ClassDef(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'bases', 'keywords', 'body', 'decorator_list', 'type_params')
    _lists = ('bases', 'keywords', 'body', 'decorator_list', 'type_params')


class Return(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)
    _optional = ('value',)
    value = None


class Delete(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('targets',)
    _lists = ('targets',)


class Assign(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('targets', 'value', 'type_comment')
    _lists = ('targets',)
    _optional = ('type_comment',)
    type_comment = None


class TypeAlias(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'type_params', 'value')
    _lists = ('type_params',)


class AugAssign(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('target', 'op', 'value')


class AnnAssign(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('target', 'annotation', 'value', 'simple')
    _optional = ('value',)
    value = None


class For(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('target', 'iter', 'body', 'orelse', 'type_comment')
    _lists = ('body', 'orelse')
    _optional = ('type_comment',)
    type_comment = None


class AsyncFor(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('target', 'iter', 'body', 'orelse', 'type_comment')
    _lists = ('body', 'orelse')
    _optional = ('type_comment',)
    type_comment = None


class While(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('test', 'body', 'orelse')
    _lists = ('body', 'orelse')


class If(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('test', 'body', 'orelse')
    _lists = ('body', 'orelse')


class With(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('items', 'body', 'type_comment')
    _lists = ('items', 'body')
    _optional = ('type_comment',)
    type_comment = None


class AsyncWith(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('items', 'body', 'type_comment')
    _lists = ('items', 'body')
    _optional = ('type_comment',)
    type_comment = None


class Match(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('subject', 'cases')
    _lists = ('cases',)


class Raise(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('exc', 'cause')
    _optional = ('exc', 'cause')
    exc = cause = None


class Try(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('body', 'handlers', 'orelse', 'finalbody')
    _lists = ('body', 'handlers', 'orelse', 'finalbody')


class TryStar(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('body', 'handlers', 'orelse', 'finalbody')
    _lists = ('body', 'handlers', 'orelse', 'finalbody')


class Assert(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('test', 'msg')
    _optional = ('msg',)
    msg = None


class Import(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('names', 'is_lazy')
    _lists = ('names',)
    _optional = ('is_lazy',)
    is_lazy = None


class ImportFrom(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('module', 'names', 'level', 'is_lazy')
    _lists = ('names',)
    _optional = ('module', 'level', 'is_lazy')
    module = level = is_lazy = None


class Global(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('names',)
    _lists = ('names',)


class Nonlocal(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('names',)
    _lists = ('names',)


class Expr(stmt):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)


class Pass(stmt):
    __module__ = 'ast'


class Break(stmt):
    __module__ = 'ast'


class Continue(stmt):
    __module__ = 'ast'


class expr(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None


class BoolOp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('op', 'values')
    _lists = ('values',)


class NamedExpr(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('target', 'value')


class BinOp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('left', 'op', 'right')


class UnaryOp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('op', 'operand')


class Lambda(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('args', 'body')


class IfExp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('test', 'body', 'orelse')


class Dict(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('keys', 'values')
    _lists = ('keys', 'values')


class Set(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('elts',)
    _lists = ('elts',)


class ListComp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('elt', 'generators')
    _lists = ('generators',)


class SetComp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('elt', 'generators')
    _lists = ('generators',)


class DictComp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('key', 'value', 'generators')
    _lists = ('generators',)
    _optional = ('value',)
    value = None


class GeneratorExp(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('elt', 'generators')
    _lists = ('generators',)


class Await(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)


class Yield(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)
    _optional = ('value',)
    value = None


class YieldFrom(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)


class Compare(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('left', 'ops', 'comparators')
    _lists = ('ops', 'comparators')


class Call(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('func', 'args', 'keywords')
    _lists = ('args', 'keywords')


class FormattedValue(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value', 'conversion', 'format_spec')
    _optional = ('format_spec',)
    format_spec = None


class Interpolation(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value', 'str', 'conversion', 'format_spec')
    _optional = ('format_spec',)
    format_spec = None


class JoinedStr(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('values',)
    _lists = ('values',)


class TemplateStr(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('values',)
    _lists = ('values',)


class Constant(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value', 'kind')
    _optional = ('kind',)
    kind = None


class Attribute(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value', 'attr', 'ctx')


class Subscript(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value', 'slice', 'ctx')


class Starred(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('value', 'ctx')


class Name(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('id', 'ctx')


class List(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('elts', 'ctx')
    _lists = ('elts',)


class Tuple(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('elts', 'ctx')
    _lists = ('elts',)


class Slice(expr):
    __module__ = 'ast'
    _fields = __match_args__ = ('lower', 'upper', 'step')
    _optional = ('lower', 'upper', 'step')
    lower = upper = step = None


class expr_context(AST):
    __module__ = 'ast'


class Load(expr_context):
    __module__ = 'ast'


class Store(expr_context):
    __module__ = 'ast'


class Del(expr_context):
    __module__ = 'ast'


class boolop(AST):
    __module__ = 'ast'


class And(boolop):
    __module__ = 'ast'


class Or(boolop):
    __module__ = 'ast'


class operator(AST):
    __module__ = 'ast'


class Add(operator):
    __module__ = 'ast'


class Sub(operator):
    __module__ = 'ast'


class Mult(operator):
    __module__ = 'ast'


class MatMult(operator):
    __module__ = 'ast'


class Div(operator):
    __module__ = 'ast'


class Mod(operator):
    __module__ = 'ast'


class Pow(operator):
    __module__ = 'ast'


class LShift(operator):
    __module__ = 'ast'


class RShift(operator):
    __module__ = 'ast'


class BitOr(operator):
    __module__ = 'ast'


class BitXor(operator):
    __module__ = 'ast'


class BitAnd(operator):
    __module__ = 'ast'


class FloorDiv(operator):
    __module__ = 'ast'


class unaryop(AST):
    __module__ = 'ast'


class Invert(unaryop):
    __module__ = 'ast'


class Not(unaryop):
    __module__ = 'ast'


class UAdd(unaryop):
    __module__ = 'ast'


class USub(unaryop):
    __module__ = 'ast'


class cmpop(AST):
    __module__ = 'ast'


class Eq(cmpop):
    __module__ = 'ast'


class NotEq(cmpop):
    __module__ = 'ast'


class Lt(cmpop):
    __module__ = 'ast'


class LtE(cmpop):
    __module__ = 'ast'


class Gt(cmpop):
    __module__ = 'ast'


class GtE(cmpop):
    __module__ = 'ast'


class Is(cmpop):
    __module__ = 'ast'


class IsNot(cmpop):
    __module__ = 'ast'


class In(cmpop):
    __module__ = 'ast'


class NotIn(cmpop):
    __module__ = 'ast'


class comprehension(AST):
    __module__ = 'ast'
    _fields = __match_args__ = ('target', 'iter', 'ifs', 'is_async')
    _lists = ('ifs',)


class excepthandler(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None


class ExceptHandler(excepthandler):
    __module__ = 'ast'
    _fields = __match_args__ = ('type', 'name', 'body')
    _lists = ('body',)
    _optional = ('type', 'name')
    type = name = None


class arguments(AST):
    __module__ = 'ast'
    _fields = __match_args__ = ('posonlyargs', 'args', 'vararg', 'kwonlyargs', 'kw_defaults', 'kwarg', 'defaults')
    _lists = ('posonlyargs', 'args', 'kwonlyargs', 'kw_defaults', 'defaults')
    _optional = ('vararg', 'kwarg')
    vararg = kwarg = None


class arg(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None
    _fields = __match_args__ = ('arg', 'annotation', 'type_comment')
    _optional = ('annotation', 'type_comment')
    annotation = type_comment = None


class keyword(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None
    _fields = __match_args__ = ('arg', 'value')
    _optional = ('arg',)
    arg = None


class alias(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None
    _fields = __match_args__ = ('name', 'asname')
    _optional = ('asname',)
    asname = None


class withitem(AST):
    __module__ = 'ast'
    _fields = __match_args__ = ('context_expr', 'optional_vars')
    _optional = ('optional_vars',)
    optional_vars = None


class match_case(AST):
    __module__ = 'ast'
    _fields = __match_args__ = ('pattern', 'guard', 'body')
    _lists = ('body',)
    _optional = ('guard',)
    guard = None


class pattern(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None


class MatchValue(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)


class MatchSingleton(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('value',)


class MatchSequence(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('patterns',)
    _lists = ('patterns',)


class MatchMapping(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('keys', 'patterns', 'rest')
    _lists = ('keys', 'patterns')
    _optional = ('rest',)
    rest = None


class MatchClass(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('cls', 'patterns', 'kwd_attrs', 'kwd_patterns')
    _lists = ('patterns', 'kwd_attrs', 'kwd_patterns')


class MatchStar(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('name',)
    _optional = ('name',)
    name = None


class MatchAs(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('pattern', 'name')
    _optional = ('pattern', 'name')
    pattern = name = None


class MatchOr(pattern):
    __module__ = 'ast'
    _fields = __match_args__ = ('patterns',)
    _lists = ('patterns',)


class type_ignore(AST):
    __module__ = 'ast'


class TypeIgnore(type_ignore):
    __module__ = 'ast'
    _fields = __match_args__ = ('lineno', 'tag')


class type_param(AST):
    __module__ = 'ast'
    _attributes = _location
    end_lineno = end_col_offset = None


class TypeVar(type_param):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'bound', 'default_value')
    _optional = ('bound', 'default_value')
    bound = default_value = None


class ParamSpec(type_param):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'default_value')
    _optional = ('default_value',)
    default_value = None


class TypeVarTuple(type_param):
    __module__ = 'ast'
    _fields = __match_args__ = ('name', 'default_value')
    _optional = ('default_value',)
    default_value = None


# Set field types after forward references have been defined.
# Regenerate in the reference environment with scripts/ast-nodes.py.
mod.__doc__ = 'mod = Module(stmt* body, type_ignore* type_ignores)\n    | Interactive(stmt* body)\n    | Expression(expr body)\n    | FunctionType(expr* argtypes, expr returns)'
Module.__doc__ = 'Module(stmt* body, type_ignore* type_ignores)'
Module._field_types = Module.__annotations__ = {'body': list[stmt], 'type_ignores': list[type_ignore]}
Interactive.__doc__ = 'Interactive(stmt* body)'
Interactive._field_types = Interactive.__annotations__ = {'body': list[stmt]}
Expression.__doc__ = 'Expression(expr body)'
Expression._field_types = Expression.__annotations__ = {'body': expr}
FunctionType.__doc__ = 'FunctionType(expr* argtypes, expr returns)'
FunctionType._field_types = FunctionType.__annotations__ = {'argtypes': list[expr], 'returns': expr}
stmt.__doc__ = 'stmt = FunctionDef(identifier name, arguments args, stmt* body, expr* decorator_list, expr? returns, string? type_comment, type_param* type_params)\n     | AsyncFunctionDef(identifier name, arguments args, stmt* body, expr* decorator_list, expr? returns, string? type_comment, type_param* type_params)\n     | ClassDef(identifier name, expr* bases, keyword* keywords, stmt* body, expr* decorator_list, type_param* type_params)\n     | Return(expr? value)\n     | Delete(expr* targets)\n     | Assign(expr* targets, expr value, string? type_comment)\n     | TypeAlias(expr name, type_param* type_params, expr value)\n     | AugAssign(expr target, operator op, expr value)\n     | AnnAssign(expr target, expr annotation, expr? value, int simple)\n     | For(expr target, expr iter, stmt* body, stmt* orelse, string? type_comment)\n     | AsyncFor(expr target, expr iter, stmt* body, stmt* orelse, string? type_comment)\n     | While(expr test, stmt* body, stmt* orelse)\n     | If(expr test, stmt* body, stmt* orelse)\n     | With(withitem* items, stmt* body, string? type_comment)\n     | AsyncWith(withitem* items, stmt* body, string? type_comment)\n     | Match(expr subject, match_case* cases)\n     | Raise(expr? exc, expr? cause)\n     | Try(stmt* body, excepthandler* handlers, stmt* orelse, stmt* finalbody)\n     | TryStar(stmt* body, excepthandler* handlers, stmt* orelse, stmt* finalbody)\n     | Assert(expr test, expr? msg)\n     | Import(alias* names, int? is_lazy)\n     | ImportFrom(identifier? module, alias* names, int? level, int? is_lazy)\n     | Global(identifier* names)\n     | Nonlocal(identifier* names)\n     | Expr(expr value)\n     | Pass\n     | Break\n     | Continue'
FunctionDef.__doc__ = 'FunctionDef(identifier name, arguments args, stmt* body, expr* decorator_list, expr? returns, string? type_comment, type_param* type_params)'
FunctionDef._field_types = FunctionDef.__annotations__ = {'name': str, 'args': arguments, 'body': list[stmt], 'decorator_list': list[expr], 'returns': expr | None, 'type_comment': str | None, 'type_params': list[type_param]}
AsyncFunctionDef.__doc__ = 'AsyncFunctionDef(identifier name, arguments args, stmt* body, expr* decorator_list, expr? returns, string? type_comment, type_param* type_params)'
AsyncFunctionDef._field_types = AsyncFunctionDef.__annotations__ = {'name': str, 'args': arguments, 'body': list[stmt], 'decorator_list': list[expr], 'returns': expr | None, 'type_comment': str | None, 'type_params': list[type_param]}
ClassDef.__doc__ = 'ClassDef(identifier name, expr* bases, keyword* keywords, stmt* body, expr* decorator_list, type_param* type_params)'
ClassDef._field_types = ClassDef.__annotations__ = {'name': str, 'bases': list[expr], 'keywords': list[keyword], 'body': list[stmt], 'decorator_list': list[expr], 'type_params': list[type_param]}
Return.__doc__ = 'Return(expr? value)'
Return._field_types = Return.__annotations__ = {'value': expr | None}
Delete.__doc__ = 'Delete(expr* targets)'
Delete._field_types = Delete.__annotations__ = {'targets': list[expr]}
Assign.__doc__ = 'Assign(expr* targets, expr value, string? type_comment)'
Assign._field_types = Assign.__annotations__ = {'targets': list[expr], 'value': expr, 'type_comment': str | None}
TypeAlias.__doc__ = 'TypeAlias(expr name, type_param* type_params, expr value)'
TypeAlias._field_types = TypeAlias.__annotations__ = {'name': expr, 'type_params': list[type_param], 'value': expr}
AugAssign.__doc__ = 'AugAssign(expr target, operator op, expr value)'
AugAssign._field_types = AugAssign.__annotations__ = {'target': expr, 'op': operator, 'value': expr}
AnnAssign.__doc__ = 'AnnAssign(expr target, expr annotation, expr? value, int simple)'
AnnAssign._field_types = AnnAssign.__annotations__ = {'target': expr, 'annotation': expr, 'value': expr | None, 'simple': int}
For.__doc__ = 'For(expr target, expr iter, stmt* body, stmt* orelse, string? type_comment)'
For._field_types = For.__annotations__ = {'target': expr, 'iter': expr, 'body': list[stmt], 'orelse': list[stmt], 'type_comment': str | None}
AsyncFor.__doc__ = 'AsyncFor(expr target, expr iter, stmt* body, stmt* orelse, string? type_comment)'
AsyncFor._field_types = AsyncFor.__annotations__ = {'target': expr, 'iter': expr, 'body': list[stmt], 'orelse': list[stmt], 'type_comment': str | None}
While.__doc__ = 'While(expr test, stmt* body, stmt* orelse)'
While._field_types = While.__annotations__ = {'test': expr, 'body': list[stmt], 'orelse': list[stmt]}
If.__doc__ = 'If(expr test, stmt* body, stmt* orelse)'
If._field_types = If.__annotations__ = {'test': expr, 'body': list[stmt], 'orelse': list[stmt]}
With.__doc__ = 'With(withitem* items, stmt* body, string? type_comment)'
With._field_types = With.__annotations__ = {'items': list[withitem], 'body': list[stmt], 'type_comment': str | None}
AsyncWith.__doc__ = 'AsyncWith(withitem* items, stmt* body, string? type_comment)'
AsyncWith._field_types = AsyncWith.__annotations__ = {'items': list[withitem], 'body': list[stmt], 'type_comment': str | None}
Match.__doc__ = 'Match(expr subject, match_case* cases)'
Match._field_types = Match.__annotations__ = {'subject': expr, 'cases': list[match_case]}
Raise.__doc__ = 'Raise(expr? exc, expr? cause)'
Raise._field_types = Raise.__annotations__ = {'exc': expr | None, 'cause': expr | None}
Try.__doc__ = 'Try(stmt* body, excepthandler* handlers, stmt* orelse, stmt* finalbody)'
Try._field_types = Try.__annotations__ = {'body': list[stmt], 'handlers': list[excepthandler], 'orelse': list[stmt], 'finalbody': list[stmt]}
TryStar.__doc__ = 'TryStar(stmt* body, excepthandler* handlers, stmt* orelse, stmt* finalbody)'
TryStar._field_types = TryStar.__annotations__ = {'body': list[stmt], 'handlers': list[excepthandler], 'orelse': list[stmt], 'finalbody': list[stmt]}
Assert.__doc__ = 'Assert(expr test, expr? msg)'
Assert._field_types = Assert.__annotations__ = {'test': expr, 'msg': expr | None}
Import.__doc__ = 'Import(alias* names, int? is_lazy)'
Import._field_types = Import.__annotations__ = {'names': list[alias], 'is_lazy': int | None}
ImportFrom.__doc__ = 'ImportFrom(identifier? module, alias* names, int? level, int? is_lazy)'
ImportFrom._field_types = ImportFrom.__annotations__ = {'module': str | None, 'names': list[alias], 'level': int | None, 'is_lazy': int | None}
Global.__doc__ = 'Global(identifier* names)'
Global._field_types = Global.__annotations__ = {'names': list[str]}
Nonlocal.__doc__ = 'Nonlocal(identifier* names)'
Nonlocal._field_types = Nonlocal.__annotations__ = {'names': list[str]}
Expr.__doc__ = 'Expr(expr value)'
Expr._field_types = Expr.__annotations__ = {'value': expr}
Pass.__doc__ = 'Pass'
Pass._field_types = Pass.__annotations__ = {}
Break.__doc__ = 'Break'
Break._field_types = Break.__annotations__ = {}
Continue.__doc__ = 'Continue'
Continue._field_types = Continue.__annotations__ = {}
expr.__doc__ = 'expr = BoolOp(boolop op, expr* values)\n     | NamedExpr(expr target, expr value)\n     | BinOp(expr left, operator op, expr right)\n     | UnaryOp(unaryop op, expr operand)\n     | Lambda(arguments args, expr body)\n     | IfExp(expr test, expr body, expr orelse)\n     | Dict(expr?* keys, expr* values)\n     | Set(expr* elts)\n     | ListComp(expr elt, comprehension* generators)\n     | SetComp(expr elt, comprehension* generators)\n     | DictComp(expr key, expr? value, comprehension* generators)\n     | GeneratorExp(expr elt, comprehension* generators)\n     | Await(expr value)\n     | Yield(expr? value)\n     | YieldFrom(expr value)\n     | Compare(expr left, cmpop* ops, expr* comparators)\n     | Call(expr func, expr* args, keyword* keywords)\n     | FormattedValue(expr value, int conversion, expr? format_spec)\n     | Interpolation(expr value, constant str, int conversion, expr? format_spec)\n     | JoinedStr(expr* values)\n     | TemplateStr(expr* values)\n     | Constant(constant value, string? kind)\n     | Attribute(expr value, identifier attr, expr_context ctx)\n     | Subscript(expr value, expr slice, expr_context ctx)\n     | Starred(expr value, expr_context ctx)\n     | Name(identifier id, expr_context ctx)\n     | List(expr* elts, expr_context ctx)\n     | Tuple(expr* elts, expr_context ctx)\n     | Slice(expr? lower, expr? upper, expr? step)'
BoolOp.__doc__ = 'BoolOp(boolop op, expr* values)'
BoolOp._field_types = BoolOp.__annotations__ = {'op': boolop, 'values': list[expr]}
NamedExpr.__doc__ = 'NamedExpr(expr target, expr value)'
NamedExpr._field_types = NamedExpr.__annotations__ = {'target': expr, 'value': expr}
BinOp.__doc__ = 'BinOp(expr left, operator op, expr right)'
BinOp._field_types = BinOp.__annotations__ = {'left': expr, 'op': operator, 'right': expr}
UnaryOp.__doc__ = 'UnaryOp(unaryop op, expr operand)'
UnaryOp._field_types = UnaryOp.__annotations__ = {'op': unaryop, 'operand': expr}
Lambda.__doc__ = 'Lambda(arguments args, expr body)'
Lambda._field_types = Lambda.__annotations__ = {'args': arguments, 'body': expr}
IfExp.__doc__ = 'IfExp(expr test, expr body, expr orelse)'
IfExp._field_types = IfExp.__annotations__ = {'test': expr, 'body': expr, 'orelse': expr}
Dict.__doc__ = 'Dict(expr?* keys, expr* values)'
Dict._field_types = Dict.__annotations__ = {'keys': list[expr], 'values': list[expr]}
Set.__doc__ = 'Set(expr* elts)'
Set._field_types = Set.__annotations__ = {'elts': list[expr]}
ListComp.__doc__ = 'ListComp(expr elt, comprehension* generators)'
ListComp._field_types = ListComp.__annotations__ = {'elt': expr, 'generators': list[comprehension]}
SetComp.__doc__ = 'SetComp(expr elt, comprehension* generators)'
SetComp._field_types = SetComp.__annotations__ = {'elt': expr, 'generators': list[comprehension]}
DictComp.__doc__ = 'DictComp(expr key, expr? value, comprehension* generators)'
DictComp._field_types = DictComp.__annotations__ = {'key': expr, 'value': expr | None, 'generators': list[comprehension]}
GeneratorExp.__doc__ = 'GeneratorExp(expr elt, comprehension* generators)'
GeneratorExp._field_types = GeneratorExp.__annotations__ = {'elt': expr, 'generators': list[comprehension]}
Await.__doc__ = 'Await(expr value)'
Await._field_types = Await.__annotations__ = {'value': expr}
Yield.__doc__ = 'Yield(expr? value)'
Yield._field_types = Yield.__annotations__ = {'value': expr | None}
YieldFrom.__doc__ = 'YieldFrom(expr value)'
YieldFrom._field_types = YieldFrom.__annotations__ = {'value': expr}
Compare.__doc__ = 'Compare(expr left, cmpop* ops, expr* comparators)'
Compare._field_types = Compare.__annotations__ = {'left': expr, 'ops': list[cmpop], 'comparators': list[expr]}
Call.__doc__ = 'Call(expr func, expr* args, keyword* keywords)'
Call._field_types = Call.__annotations__ = {'func': expr, 'args': list[expr], 'keywords': list[keyword]}
FormattedValue.__doc__ = 'FormattedValue(expr value, int conversion, expr? format_spec)'
FormattedValue._field_types = FormattedValue.__annotations__ = {'value': expr, 'conversion': int, 'format_spec': expr | None}
Interpolation.__doc__ = 'Interpolation(expr value, constant str, int conversion, expr? format_spec)'
Interpolation._field_types = Interpolation.__annotations__ = {'value': expr, 'str': object, 'conversion': int, 'format_spec': expr | None}
JoinedStr.__doc__ = 'JoinedStr(expr* values)'
JoinedStr._field_types = JoinedStr.__annotations__ = {'values': list[expr]}
TemplateStr.__doc__ = 'TemplateStr(expr* values)'
TemplateStr._field_types = TemplateStr.__annotations__ = {'values': list[expr]}
Constant.__doc__ = 'Constant(constant value, string? kind)'
Constant._field_types = Constant.__annotations__ = {'value': object, 'kind': str | None}
Attribute.__doc__ = 'Attribute(expr value, identifier attr, expr_context ctx)'
Attribute._field_types = Attribute.__annotations__ = {'value': expr, 'attr': str, 'ctx': expr_context}
Subscript.__doc__ = 'Subscript(expr value, expr slice, expr_context ctx)'
Subscript._field_types = Subscript.__annotations__ = {'value': expr, 'slice': expr, 'ctx': expr_context}
Starred.__doc__ = 'Starred(expr value, expr_context ctx)'
Starred._field_types = Starred.__annotations__ = {'value': expr, 'ctx': expr_context}
Name.__doc__ = 'Name(identifier id, expr_context ctx)'
Name._field_types = Name.__annotations__ = {'id': str, 'ctx': expr_context}
List.__doc__ = 'List(expr* elts, expr_context ctx)'
List._field_types = List.__annotations__ = {'elts': list[expr], 'ctx': expr_context}
Tuple.__doc__ = 'Tuple(expr* elts, expr_context ctx)'
Tuple._field_types = Tuple.__annotations__ = {'elts': list[expr], 'ctx': expr_context}
Slice.__doc__ = 'Slice(expr? lower, expr? upper, expr? step)'
Slice._field_types = Slice.__annotations__ = {'lower': expr | None, 'upper': expr | None, 'step': expr | None}
expr_context.__doc__ = 'expr_context = Load | Store | Del'
Load.__doc__ = 'Load'
Load._field_types = Load.__annotations__ = {}
Store.__doc__ = 'Store'
Store._field_types = Store.__annotations__ = {}
Del.__doc__ = 'Del'
Del._field_types = Del.__annotations__ = {}
boolop.__doc__ = 'boolop = And | Or'
And.__doc__ = 'And'
And._field_types = And.__annotations__ = {}
Or.__doc__ = 'Or'
Or._field_types = Or.__annotations__ = {}
operator.__doc__ = 'operator = Add | Sub | Mult | MatMult | Div | Mod | Pow | LShift | RShift | BitOr | BitXor | BitAnd | FloorDiv'
Add.__doc__ = 'Add'
Add._field_types = Add.__annotations__ = {}
Sub.__doc__ = 'Sub'
Sub._field_types = Sub.__annotations__ = {}
Mult.__doc__ = 'Mult'
Mult._field_types = Mult.__annotations__ = {}
MatMult.__doc__ = 'MatMult'
MatMult._field_types = MatMult.__annotations__ = {}
Div.__doc__ = 'Div'
Div._field_types = Div.__annotations__ = {}
Mod.__doc__ = 'Mod'
Mod._field_types = Mod.__annotations__ = {}
Pow.__doc__ = 'Pow'
Pow._field_types = Pow.__annotations__ = {}
LShift.__doc__ = 'LShift'
LShift._field_types = LShift.__annotations__ = {}
RShift.__doc__ = 'RShift'
RShift._field_types = RShift.__annotations__ = {}
BitOr.__doc__ = 'BitOr'
BitOr._field_types = BitOr.__annotations__ = {}
BitXor.__doc__ = 'BitXor'
BitXor._field_types = BitXor.__annotations__ = {}
BitAnd.__doc__ = 'BitAnd'
BitAnd._field_types = BitAnd.__annotations__ = {}
FloorDiv.__doc__ = 'FloorDiv'
FloorDiv._field_types = FloorDiv.__annotations__ = {}
unaryop.__doc__ = 'unaryop = Invert | Not | UAdd | USub'
Invert.__doc__ = 'Invert'
Invert._field_types = Invert.__annotations__ = {}
Not.__doc__ = 'Not'
Not._field_types = Not.__annotations__ = {}
UAdd.__doc__ = 'UAdd'
UAdd._field_types = UAdd.__annotations__ = {}
USub.__doc__ = 'USub'
USub._field_types = USub.__annotations__ = {}
cmpop.__doc__ = 'cmpop = Eq | NotEq | Lt | LtE | Gt | GtE | Is | IsNot | In | NotIn'
Eq.__doc__ = 'Eq'
Eq._field_types = Eq.__annotations__ = {}
NotEq.__doc__ = 'NotEq'
NotEq._field_types = NotEq.__annotations__ = {}
Lt.__doc__ = 'Lt'
Lt._field_types = Lt.__annotations__ = {}
LtE.__doc__ = 'LtE'
LtE._field_types = LtE.__annotations__ = {}
Gt.__doc__ = 'Gt'
Gt._field_types = Gt.__annotations__ = {}
GtE.__doc__ = 'GtE'
GtE._field_types = GtE.__annotations__ = {}
Is.__doc__ = 'Is'
Is._field_types = Is.__annotations__ = {}
IsNot.__doc__ = 'IsNot'
IsNot._field_types = IsNot.__annotations__ = {}
In.__doc__ = 'In'
In._field_types = In.__annotations__ = {}
NotIn.__doc__ = 'NotIn'
NotIn._field_types = NotIn.__annotations__ = {}
comprehension.__doc__ = 'comprehension(expr target, expr iter, expr* ifs, int is_async)'
comprehension._field_types = comprehension.__annotations__ = {'target': expr, 'iter': expr, 'ifs': list[expr], 'is_async': int}
excepthandler.__doc__ = 'excepthandler = ExceptHandler(expr? type, identifier? name, stmt* body)'
ExceptHandler.__doc__ = 'ExceptHandler(expr? type, identifier? name, stmt* body)'
ExceptHandler._field_types = ExceptHandler.__annotations__ = {'type': expr | None, 'name': str | None, 'body': list[stmt]}
arguments.__doc__ = 'arguments(arg* posonlyargs, arg* args, arg? vararg, arg* kwonlyargs, expr?* kw_defaults, arg? kwarg, expr* defaults)'
arguments._field_types = arguments.__annotations__ = {'posonlyargs': list[arg], 'args': list[arg], 'vararg': arg | None, 'kwonlyargs': list[arg], 'kw_defaults': list[expr], 'kwarg': arg | None, 'defaults': list[expr]}
arg.__doc__ = 'arg(identifier arg, expr? annotation, string? type_comment)'
arg._field_types = arg.__annotations__ = {'arg': str, 'annotation': expr | None, 'type_comment': str | None}
keyword.__doc__ = 'keyword(identifier? arg, expr value)'
keyword._field_types = keyword.__annotations__ = {'arg': str | None, 'value': expr}
alias.__doc__ = 'alias(identifier name, identifier? asname)'
alias._field_types = alias.__annotations__ = {'name': str, 'asname': str | None}
withitem.__doc__ = 'withitem(expr context_expr, expr? optional_vars)'
withitem._field_types = withitem.__annotations__ = {'context_expr': expr, 'optional_vars': expr | None}
match_case.__doc__ = 'match_case(pattern pattern, expr? guard, stmt* body)'
match_case._field_types = match_case.__annotations__ = {'pattern': pattern, 'guard': expr | None, 'body': list[stmt]}
pattern.__doc__ = 'pattern = MatchValue(expr value)\n        | MatchSingleton(constant value)\n        | MatchSequence(pattern* patterns)\n        | MatchMapping(expr* keys, pattern* patterns, identifier? rest)\n        | MatchClass(expr cls, pattern* patterns, identifier* kwd_attrs, pattern* kwd_patterns)\n        | MatchStar(identifier? name)\n        | MatchAs(pattern? pattern, identifier? name)\n        | MatchOr(pattern* patterns)'
MatchValue.__doc__ = 'MatchValue(expr value)'
MatchValue._field_types = MatchValue.__annotations__ = {'value': expr}
MatchSingleton.__doc__ = 'MatchSingleton(constant value)'
MatchSingleton._field_types = MatchSingleton.__annotations__ = {'value': object}
MatchSequence.__doc__ = 'MatchSequence(pattern* patterns)'
MatchSequence._field_types = MatchSequence.__annotations__ = {'patterns': list[pattern]}
MatchMapping.__doc__ = 'MatchMapping(expr* keys, pattern* patterns, identifier? rest)'
MatchMapping._field_types = MatchMapping.__annotations__ = {'keys': list[expr], 'patterns': list[pattern], 'rest': str | None}
MatchClass.__doc__ = 'MatchClass(expr cls, pattern* patterns, identifier* kwd_attrs, pattern* kwd_patterns)'
MatchClass._field_types = MatchClass.__annotations__ = {'cls': expr, 'patterns': list[pattern], 'kwd_attrs': list[str], 'kwd_patterns': list[pattern]}
MatchStar.__doc__ = 'MatchStar(identifier? name)'
MatchStar._field_types = MatchStar.__annotations__ = {'name': str | None}
MatchAs.__doc__ = 'MatchAs(pattern? pattern, identifier? name)'
MatchAs._field_types = MatchAs.__annotations__ = {'pattern': pattern | None, 'name': str | None}
MatchOr.__doc__ = 'MatchOr(pattern* patterns)'
MatchOr._field_types = MatchOr.__annotations__ = {'patterns': list[pattern]}
type_ignore.__doc__ = 'type_ignore = TypeIgnore(int lineno, string tag)'
TypeIgnore.__doc__ = 'TypeIgnore(int lineno, string tag)'
TypeIgnore._field_types = TypeIgnore.__annotations__ = {'lineno': int, 'tag': str}
type_param.__doc__ = 'type_param = TypeVar(identifier name, expr? bound, expr? default_value)\n           | ParamSpec(identifier name, expr? default_value)\n           | TypeVarTuple(identifier name, expr? default_value)'
TypeVar.__doc__ = 'TypeVar(identifier name, expr? bound, expr? default_value)'
TypeVar._field_types = TypeVar.__annotations__ = {'name': str, 'bound': expr | None, 'default_value': expr | None}
ParamSpec.__doc__ = 'ParamSpec(identifier name, expr? default_value)'
ParamSpec._field_types = ParamSpec.__annotations__ = {'name': str, 'default_value': expr | None}
TypeVarTuple.__doc__ = 'TypeVarTuple(identifier name, expr? default_value)'
TypeVarTuple._field_types = TypeVarTuple.__annotations__ = {'name': str, 'default_value': expr | None}
_abstract = frozenset((AST, mod, stmt, expr, expr_context, boolop, operator, unaryop, cmpop, excepthandler, pattern, type_ignore, type_param))
