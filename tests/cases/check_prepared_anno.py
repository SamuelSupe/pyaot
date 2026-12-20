from annotationlib import get_annotate_from_class_namespace, Format,call_annotate_function
class Meta(type):
    @classmethod
    def __prepare__(m,n,b):return {}
    def __new__(m,n,b,ns):
        print(n,list(ns))
        hook=get_annotate_from_class_namespace(ns)
        print(bool(hook))
        cls=super().__new__(m,n,b,ns)
        print(call_annotate_function(hook,Format.VALUE))
        return cls
class A(metaclass=Meta):
    label=str
    x: label
    def f(self,a: label) -> int: pass
print(A.__annotations__,A.f.__annotations__)
class B:
    prop=bytes
    a: prop
    def method(self) -> prop: pass
B.prop=str
print(B.__annotations__,B.method.__annotations__)

