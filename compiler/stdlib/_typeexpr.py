"""Parse type references as data. There is no call or statement production."""
import builtins
import sys
import ast


def namespaces(owner, globalns, localns, type_params=None, module=None):
    if globalns is None:
        if module is None:
            module = getattr(owner, "__module__", None)
        if module is not None:
            globalns = vars(sys.modules[module]) if module in sys.modules else {}
        elif isinstance(owner, type(sys)):
            globalns = vars(owner)
        else:
            globalns = getattr(owner, "__globals__", {})
    scope = {}
    if isinstance(owner, type):
        scope.update(vars(owner))
    if type_params is None:
        type_params = getattr(owner, "__type_params__", ())
    for param in type_params or ():
        scope[param.__name__] = param
    if localns is not None:
        scope.update(localns)
    return globalns, scope


def resolve(text, ns, *, missing=None):
    globalns, localns = ns
    text = text.strip()
    starred = text.startswith('*')
    tree = ast.parse('(' + text + ',)' if starred else text, mode='eval')
    # Reject calls and other executable constructs before resolving anything.
    allowed = (ast.Expression, ast.Name, ast.Attribute, ast.Load, ast.Constant,
               ast.Subscript, ast.Tuple, ast.List, ast.Starred, ast.UnaryOp,
               ast.UAdd, ast.USub, ast.BinOp, ast.BitOr, ast.Add, ast.Slice,
               ast.Dict, ast.Set)
    if any(not isinstance(item, allowed) for item in ast.walk(tree)):
        raise SyntaxError("expected a type reference")

    def read(node, depth=0):
        if depth > 100:
            raise SyntaxError("type expression is too deeply nested")
        if isinstance(node, ast.Name):
            for namespace in (localns, globalns, vars(builtins)):
                if node.id in namespace:
                    return namespace[node.id]
            if missing is not None:
                return missing(node.id)
            raise NameError(f"name {node.id!r} is not defined", name=node.id)
        if isinstance(node, ast.Constant):
            return node.value
        if isinstance(node, ast.Attribute):
            return getattr(read(node.value, depth+1), node.attr)
        if isinstance(node, ast.Subscript):
            return read(node.value, depth+1)[read(node.slice, depth+1)]
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Add):
            return read(node.left, depth+1) + read(node.right, depth+1)
        if isinstance(node, ast.Slice):
            return slice(*(None if val is None else read(val, depth+1)
                           for val in (node.lower, node.upper, node.step)))
        if isinstance(node, ast.Dict):
            if any(key is None for key in node.keys):
                raise SyntaxError("unpacking in a type dictionary is unsupported")
            return {read(k, depth+1): read(v, depth+1) for k, v in zip(node.keys, node.values)}
        if isinstance(node, ast.Set):
            return {read(val, depth+1) for val in node.elts}
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.BitOr):
            return read(node.left, depth+1) | read(node.right, depth+1)
        if isinstance(node, (ast.List, ast.Tuple)):
            values = [read(item, depth+1) for item in node.elts]
            return values if isinstance(node, ast.List) else tuple(values)
        if isinstance(node, ast.Starred):
            item, = read(node.value, depth+1)
            return item
        if isinstance(node, ast.UnaryOp):
            return ast.literal_eval(node)
        raise SyntaxError("expected a type reference")

    result = read(tree.body)
    return result[0] if starred else result
