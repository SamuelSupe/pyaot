class Namespace:
    def __init__(self): self.data={"z":7}
    def keys(self): return self.data.keys()
    def __getitem__(self,k):
        if k=='broken': raise ArithmeticError("bad read")
        return self.data[k]
    def __setitem__(self,k,v):
        if k=='reserved': raise ValueError(k)
        self.data[k]=v
    def __delitem__(self,k):del self.data[k]
class M(type):
    @classmethod
    def __prepare__(m,n,b): return Namespace()
    def __new__(m,n,b,ns):
        print(n,list(ns.keys()))
        return super().__new__(m,n,b,dict(ns))
class C(metaclass=M):
    a=z+3
    b=a**2
    saved=locals()
    del z
print(C.a,C.b,"z" in C.saved.data, C.saved.data['a'])
try:
    class Fail(metaclass=M): a=broken
except ArithmeticError as e: print(e)
try:
    class Invalid(metaclass=M): reserved=1
except ValueError as e: print(e)
try:
    class Deletion(metaclass=M): del no_such_name
except NameError:print("missing")

