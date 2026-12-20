import builtins, sys
calls=[]
original=builtins.__import__
lazy_original=builtins.__lazy_import__
def regular(name,g,l,fields,level):
    if g['__name__']=='__main__':
        calls.append((name,g is l,fields,level))
    return original(name,g,l,fields,level)
def deferred(name,g,l,fields,level):
    calls.append(('lazy',name,fields))
    return original(name,g,l,fields,level)
builtins.__import__=regular
builtins.__lazy_import__=deferred
import math as m
from math import pi as p, sqrt
lazy import time
def test():
    import math as x
    return x is m
print(test(),p==m.pi,time.__name__,sqrt(49))
print(calls)
builtins.__import__=original
builtins.__lazy_import__=lazy_original

