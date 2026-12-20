"""Lexical scope analysis for the public symtable API.

The input is only parsed into data. No function is compiled or called from it.
Collect definitions in source order first. A separate traversal propagates
bindings down into nested scopes and free names back to their owners.
"""
import ast
import os

DEF_GLOBAL, DEF_LOCAL, DEF_PARAM, DEF_NONLOCAL, USE = 1, 2, 4, 8, 16
DEF_FREE_CLASS, DEF_IMPORT, DEF_ANNOT, DEF_COMP_ITER = 64, 128, 256, 512
DEF_TYPE_PARAM, DEF_COMP_CELL = 1024, 2048
DEF_BOUND = DEF_LOCAL | DEF_PARAM | DEF_IMPORT
SCOPE_OFF, SCOPE_MASK = 12, 15
LOCAL, GLOBAL_EXPLICIT, GLOBAL_IMPLICIT, FREE, CELL = range(1, 6)
TYPE_FUNCTION, TYPE_CLASS, TYPE_MODULE, TYPE_ANNOTATION = range(4)
TYPE_TYPE_ALIAS, TYPE_TYPE_PARAMETERS, TYPE_TYPE_VARIABLE = range(4, 7)


class symtable_entry:
    def __init__(self, name, kind, line, parent=None):
        self.id = id(self)
        self.name = name
        self.type = kind
        self.lineno = line
        self.symbols = {}
        self.varnames = []
        self.children = []
        self.nested = False
        self.private = ''
        self.declarations = {}
        self.annotations = None
        self.comp_names = set()
        if parent is not None:
            self.nested = parent.nested or parent.type not in (TYPE_CLASS, TYPE_MODULE)
            self.private = parent.private
            parent.children.append(self)
        if kind == TYPE_CLASS:
            self.private = name.lstrip('_')

    def __repr__(self):
        return f'<symtable entry {self.name}({self.id}), line {self.lineno}>'

    def mangle(self, name):
        if self.private and name.startswith('__') and not name.endswith('__') and '.' not in name:
            return '_' + self.private + name
        return name

    def add(self, name, flag):
        key = self.mangle(name)
        self.symbols[key] = self.symbols.get(key, 0) | flag
        if flag & DEF_PARAM:
            self.varnames.append(key)

    def resolve(self, enclosing, fail):
        explicit = {n for n, f in self.symbols.items() if f & DEF_GLOBAL}
        local = {n for n, f in self.symbols.items()
                 if f & DEF_BOUND and not f & (DEF_GLOBAL | DEF_NONLOCAL)}
        free = set()
        scopes = {}
        for key, flags in self.symbols.items():
            if key in explicit:
                scopes[key] = GLOBAL_EXPLICIT
            elif key in local:
                scopes[key] = LOCAL
            elif key in enclosing:
                scopes[key] = FREE
                free.add(key)
            elif flags & DEF_NONLOCAL:
                fail(self.declarations[key], f"no binding for nonlocal '{key}' found")
            else:
                scopes[key] = GLOBAL_IMPLICIT
        inherited = enclosing - explicit
        if self.type == TYPE_CLASS:
            inherited = enclosing | {'__class__', '__classdict__'}
        elif self.type != TYPE_MODULE:
            inherited |= local
        else:
            inherited |= self.comp_names
        for child in self.children:
            child_free = child.resolve(inherited, fail)
            for name in sorted(child_free):
                if self.type == TYPE_CLASS:
                    if name in ('__class__', '__classdict__'):
                        continue
                    if name in local or name in explicit:
                        self.symbols[name] |= DEF_FREE_CLASS
                        free.add(name)
                        continue
                if name in local:
                    scopes[name] = CELL
                    if name in self.comp_names:
                        self.symbols[name] |= DEF_COMP_CELL
                elif name in enclosing:
                    free.add(name)
                    scopes[name] = FREE
                    self.symbols.setdefault(name, 0)
        for key, scope in scopes.items():
            self.symbols[key] |= scope << SCOPE_OFF
        return free


class _Collect(ast.NodeVisitor):
    def __init__(self, source, filename):
        self.source = source.splitlines(keepends=True)
        self.filename = filename
        self.top = self.table = symtable_entry('top', TYPE_MODULE, 0)
        self.future = False
        self.iterating = set()
        self.comp = 0

    def fail(self, node, message):
        line = self.source[node.lineno - 1]
        offset = len(line.encode()[:node.col_offset].decode()) + 1
        raise SyntaxError(message, (self.filename, node.lineno, offset, line))

    def scope(self, name, kind, node):
        return symtable_entry(name, kind, node.lineno, self.table)

    def block(self, table, nodes):
        before = self.table, self.iterating, self.comp
        self.table, self.iterating, self.comp = table, set(), 0
        self.walk(nodes)
        self.table, self.iterating, self.comp = before

    def walk(self, nodes):
        for node in nodes:
            if node is not None:
                self.visit(node)

    def visit_Name(self, node):
        if isinstance(node.ctx, ast.Load):
            key = self.table.mangle(node.id)
            if self.comp and key not in self.iterating and self.table.type == TYPE_CLASS:
                if self.table.symbols.get(key, 0) & DEF_BOUND:
                    return
            if key in self.iterating and key not in self.table.comp_names:
                return
            self.table.add(node.id, USE)
            if node.id == 'super' and self.table.type == TYPE_FUNCTION:
                self.table.add('__class__', USE)
        else:
            self.table.add(node.id, DEF_LOCAL)

    def declare(self, node, flag):
        label = 'global' if flag == DEF_GLOBAL else 'nonlocal'
        for name in node.names:
            key = self.table.mangle(name)
            flags = self.table.symbols.get(key, 0)
            if flag == DEF_NONLOCAL and self.table.type == TYPE_MODULE:
                self.fail(node, 'nonlocal declaration not allowed at module level')
            if flags & DEF_PARAM:
                self.fail(node, f"name '{name}' is parameter and {label}")
            if flags & (DEF_GLOBAL | DEF_NONLOCAL) & ~flag:
                self.fail(node, f"name '{name}' is nonlocal and global")
            if not flags & flag:
                if flags & USE:
                    self.fail(node, f"name '{name}' is used prior to {label} declaration")
                if flags & DEF_BOUND:
                    self.fail(node, f"name '{name}' is assigned to before {label} declaration")
            self.table.declarations[key] = node
            self.table.add(name, flag)
            if flag == DEF_GLOBAL:
                self.top.add(key, DEF_GLOBAL)

    def visit_Global(self, node):
        self.declare(node, DEF_GLOBAL)

    def visit_Nonlocal(self, node):
        self.declare(node, DEF_NONLOCAL)

    def visit_Import(self, node):
        for alias in node.names:
            self.table.add(alias.asname or alias.name.split('.')[0], DEF_IMPORT)

    def visit_ImportFrom(self, node):
        if node.module == '__future__' and any(a.name == 'annotations' for a in node.names):
            self.future = True
        for alias in node.names:
            if alias.name == '*':
                if self.table.type != TYPE_MODULE:
                    self.fail(node, 'import * only allowed at module level')
            else:
                self.table.add(alias.asname or alias.name, DEF_IMPORT)

    def annotation(self, node, name='__annotate__', kind=TYPE_ANNOTATION):
        child = self.scope(name, kind, node)
        child.add('.format', DEF_PARAM | USE)
        if self.table.type == TYPE_CLASS:
            child.add('__classdict__', USE)
        return child

    def visit_AnnAssign(self, node):
        if node.simple:
            self.table.add(node.target.id, DEF_LOCAL | DEF_ANNOT)
        else:
            self.visit(node.target)
        if not self.future:
            if self.table.annotations is None:
                self.table.annotations = self.annotation(node)
            if self.table.type != TYPE_FUNCTION:
                self.table.add('__conditional_annotations__', USE)
                self.block(self.table.annotations, [node.annotation])
        if node.value is not None:
            self.visit(node.value)

    def type_params(self, node, name):
        params = getattr(node, 'type_params', ())
        if not params:
            return
        self.table = self.scope(name, TYPE_TYPE_PARAMETERS, node)
        if isinstance(node, ast.ClassDef):
            self.table.add('.type_params', DEF_LOCAL | USE)
            self.table.add('.generic_base', DEF_LOCAL | USE)
        elif not isinstance(node, ast.TypeAlias):
            self.table.add('.defaults', DEF_PARAM)
            if any(node.args.kw_defaults):
                self.table.add('.kwdefaults', DEF_PARAM)
        for param in params:
            self.table.add(param.name, DEF_LOCAL | DEF_TYPE_PARAM)
            for expr in (getattr(param, 'bound', None), param.default_value):
                if expr is not None:
                    scope = self.annotation(param, param.name, TYPE_TYPE_VARIABLE)
                    self.block(scope, [expr])

    def visit_TypeAlias(self, node):
        self.visit(node.name)
        outer = self.table
        self.type_params(node, node.name.id)
        self.block(self.annotation(node, node.name.id, TYPE_TYPE_ALIAS), [node.value])
        self.table = outer

    def visit_ClassDef(self, node):
        self.table.add(node.name, DEF_LOCAL)
        self.walk(node.decorator_list)
        outer = self.table
        self.type_params(node, node.name)
        self.walk(node.bases)
        self.walk(node.keywords)
        body = self.scope(node.name, TYPE_CLASS, node)
        if node.type_params:
            body.add('__type_params__', DEF_LOCAL)
            body.add('.type_params', USE)
        self.block(body, node.body)
        self.table = outer

    def function(self, node, name, body):
        args = node.args
        self.walk(args.defaults)
        self.walk(args.kw_defaults)
        outer = self.table
        self.type_params(node, name)
        params = [*args.posonlyargs, *args.args, *args.kwonlyargs]
        if args.vararg:
            params.append(args.vararg)
        if args.kwarg:
            params.append(args.kwarg)
        if not isinstance(node, ast.Lambda) and not self.future:
            annotations = [p.annotation for p in params] + [node.returns]
            self.block(self.annotation(node), annotations)
        child = self.scope(name, TYPE_FUNCTION, node)
        for param in params:
            if child.mangle(param.arg) in child.symbols:
                self.fail(param, f"duplicate argument '{param.arg}' in function definition")
            child.add(param.arg, DEF_PARAM)
        self.block(child, body)
        self.table = outer

    def visit_FunctionDef(self, node):
        self.table.add(node.name, DEF_LOCAL)
        self.walk(node.decorator_list)
        self.function(node, node.name, node.body)

    visit_AsyncFunctionDef = visit_FunctionDef

    def visit_Lambda(self, node):
        self.function(node, '<lambda>', [node.body])

    def comprehension(self, node, values, generator=False):
        outer = self.table, self.comp, self.iterating
        self.visit(node.generators[0].iter)
        if generator:
            self.table = self.scope('<genexpr>', TYPE_FUNCTION, node)
            self.table.add('.0', DEF_PARAM)
            self.iterating = set()
            self.comp = 0
        else:
            self.iterating = self.iterating.copy()
            self.comp += 1
        for index, clause in enumerate(node.generators):
            if index:
                self.visit(clause.iter)
            for target in ast.walk(clause.target):
                if isinstance(target, ast.Name) and isinstance(target.ctx, ast.Store):
                    key = self.table.mangle(target.id)
                    if key not in self.table.symbols:
                        self.table.add(target.id, DEF_LOCAL | DEF_COMP_ITER)
                        self.table.comp_names.add(key)
                    self.iterating.add(key)
            self.walk(clause.ifs)
        self.walk(values)
        self.table, self.comp, self.iterating = outer

    def visit_ListComp(self, node):
        self.comprehension(node, [node.elt])

    visit_SetComp = visit_ListComp

    def visit_DictComp(self, node):
        self.comprehension(node, [node.key, node.value])

    def visit_GeneratorExp(self, node):
        self.comprehension(node, [node.elt], True)

    def visit_ExceptHandler(self, node):
        if node.name:
            self.table.add(node.name, DEF_LOCAL)
        self.generic_visit(node)

    visit_MatchAs = visit_MatchStar = visit_ExceptHandler

    def visit_MatchMapping(self, node):
        if node.rest:
            self.table.add(node.rest, DEF_LOCAL)
        self.generic_visit(node)


def symtable(source, filename, compile_type, /, *, module=None):
    filename = os.fsdecode(filename)
    if not isinstance(compile_type, str):
        raise TypeError('compile_type must be a string')
    if compile_type not in ('exec', 'eval', 'single'):
        raise ValueError("symtable() arg 3 must be 'exec' or 'eval' or 'single'")
    if isinstance(source, (bytes, bytearray)):
        import io
        import tokenize
        source = source.decode(tokenize.detect_encoding(io.BytesIO(source).readline)[0])
    if not isinstance(source, str):
        raise TypeError('source must be a string or bytes')
    tree = ast.parse(source, filename, compile_type, module=module)
    collector = _Collect(source, filename)
    collector.visit(tree)
    collector.top.resolve(set(), collector.fail)
    return collector.top
