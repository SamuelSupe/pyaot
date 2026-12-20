import typing as t, types
from collections.abc import Callable, Iterable
T = t.TypeVar("T")
print(t.Union is types.UnionType,t.get_origin(str | int) is t.Union)
print(t.Optional[int],t.Union[str,int,None],t.Union[int,int], t.Union[int,str,float] == float|int|str)
print(t.List[int] == list[int],t.get_origin(t.List), t.get_origin(t.List[int]), t.get_origin(t.Iterable[int]) is Iterable)
print(t.get_origin(t.Callable[[int,str],bool]) is Callable, t.get_args(t.Callable[[int,str],bool]))
print(list[int] == list[int], (int|bytes) == (bytes|int), hash(int|str) == hash(str|int))
print({list[int]:123}[list[int]],{int|str:456}[str|int],len({int|str,str|int,list[int],list[int]}))
print((list[str]|list[str]|None).__args__)
print(t.Literal[1,True,True,1,2,'x',None], t.Literal[1] != t.Literal[True])
print(t.Literal["x","y"] == t.Literal["y","x"])
print(t.Annotated[t.Annotated[int,'in'],'out'],t.get_args(t.Annotated[int,"x"]))
try: isinstance([],list[int])
except TypeError: print("runtime cannot use generic")

