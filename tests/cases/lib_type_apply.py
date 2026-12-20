from typing import Generic,TypeVar,get_args,get_origin
T=TypeVar('T')
S=TypeVar('S')
class Box(Generic[T]):
    def __init__(self,x): self.x=x
b=Box[int](2)
print(Box.__parameters__,b.__orig_class__,get_origin(b.__orig_class__) is Box, get_args(b.__orig_class__))
base=dict[S,tuple[T,...]]
print(base.__parameters__,base[int,str])
print((list[S]|tuple[T,int])[int,bytes])
print(tuple[()],list[T][int])
class Other[A, B=str]: pass
print(Other.__type_params__,Other[int].__args__)
for expr in (lambda:list[int][str],lambda:base[int],lambda:Box[int,str]):
    try: expr()
    except TypeError: print("wrong arity")

