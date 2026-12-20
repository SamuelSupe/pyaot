import ast, os
target='data-only'
node=ast.parse("open('data-only','w').write('data')")
print(type(node.body[0].value).__name__,os.path.exists(target))
try:
    ast.literal_eval(node.body[0].value)
except ValueError:
    print("rejected",os.path.exists(target))
class Counter(ast.NodeVisitor):
    def __init__(self): self.seen=[]
    def visit_Call(self,node):
        self.seen.append(ast.unparse(node.func))
        self.generic_visit(node)
c=Counter()
c.visit(node)
print(c.seen,os.path.exists(target))

