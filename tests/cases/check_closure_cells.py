import types
def outer(z, a):
    y = 3
    x = 4
    def inner():
        return a, x, y, z
    def change(n):
        nonlocal y
        y = n
        return inner()
    def clear():
        nonlocal x
        del x
    return inner, change, clear
read, change, clear = outer(5, 6)
print(outer.__code__.co_cellvars, read.__code__.co_freevars)
print(read(), change(7), list(c.cell_contents for c in read.__closure__))
print(change.__closure__[1] is read.__closure__[2])
print(isinstance(read.__closure__[1], types.CellType))
clear()
try:
    read()
except NameError as e:
    print(type(e).__name__)
try:
    print(read.__closure__[1].cell_contents)
except ValueError:
    print('empty')
read.__closure__[1].cell_contents = 20
print(read())
print(outer.__closure__ is None)
cell = types.CellType()
cell.cell_contents = types.CellType(8)
print(cell.cell_contents.cell_contents)
del cell.cell_contents
try:
    print(cell.cell_contents)
except ValueError:
    print('empty')

# An import before a declaration binds the chosen cell or module variable.
def import_global():
    import math as package
    global package
    return package.sqrt(49)
print(import_global(), package is __import__('math'))

def enclosing():
    selected = None
    def choose():
        from math import isqrt as selected
        nonlocal selected
    choose()
    return selected(100)
print(enclosing())

def annotated():
    # Local annotations are not reads in the enclosing function's symbol table.
    local: marker = 'ok'
    global marker
    global marker
    marker = 21
    return local
print(annotated(), marker)

class Hidden:
    def update(self):
        global __token
        _Hidden__token = 42
        return __token
print(Hidden().update(), _Hidden__token)
