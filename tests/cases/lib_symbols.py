import symtable

table = symtable.symtable("""
import os as operating_system
class C:
    def lookup(self): return super()

def counter(n):
    def inc():
        nonlocal n
        n += 1
        return n
    return inc

type Result[T] = tuple[T, int]
""", "input.py", "exec")
print(table.lookup('operating_system').is_imported(), table.lookup('C').is_namespace())
counter = table.lookup('counter').get_namespace()
print(counter.get_parameters(), counter.get_cells())
child = counter.lookup('inc').get_namespace()
print(child.get_frees(), child.get_nonlocals(), child.is_nested())
print(table.lookup('C').get_namespace().lookup('lookup').get_namespace().get_frees())
print(table.lookup('Result').get_namespace().get_type())
try:
    symtable.symtable("def f(v): global v", 'invalid.py', 'exec')
except SyntaxError as e:
    print(e.filename, e.lineno, e.offset)
