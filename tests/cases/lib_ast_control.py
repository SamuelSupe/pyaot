import ast
source = '''
@decorator(a=1)
async def build[T: int](x:T,/,b=1, *args, y:str='a', **kwargs)->T:
    "hello"
    async for line in it:
        if not line:
            break
        elif x:
            continue
        else:
            yield x
    try:
        async with get() as value:
            await value(x)
    except* ValueError as exc:
        raise Other from exc
    finally:
        pass

class Foo(Base, metaclass=Meta):
    def work(self, o):
        match o:
            case {"key": [x, *rest], **d} if x > 1: return rest
            case P(x, y=y) | Q(x, y=y): return x + y
            case True: return True
            case _: return None
'''
m=ast.parse(source)
print(ast.dump(m))
print(ast.get_docstring(m.body[0]))
out=ast.unparse(m)
print(ast.compare(m,ast.parse(out)))
class Rename(ast.NodeTransformer):
    def visit_Name(self,node):
        if node.id=='x':
            return ast.copy_location(ast.Name(id='edited',ctx=node.ctx),node)
        return self.generic_visit(node)
print(ast.unparse(Rename().visit(ast.parse('x = x + x[x]'))))
for snippet in ['f"hello {name!r:>5}"', 't"hello {name}"', '(1 < 2 <= 3)', '{**d for d in rows}', 'lambda *args, **kw: (args, kw)', 'a = b = None', 'if x: y\nelse: pass']:
    print(ast.dump(ast.parse(snippet)))

