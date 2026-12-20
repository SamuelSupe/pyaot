from typing import TypeVar,TypeVarTuple,ParamSpec,TypeAliasType, get_args, get_origin, NoDefault
X=TypeVar('X',int,str,default=int)
P=ParamSpec('P')
Ts=TypeVarTuple('Ts')
print(X.__name__,X.__constraints__,X.__bound__,X.has_default(),X.__default__,X.__covariant__,X.__contravariant__)
print(P.args,P.kwargs,get_origin(P.args) is P,get_origin(P.kwargs) is P)
print(Ts.__default__ is NoDefault,Ts.has_default(),[repr(t) for t in Ts])
Alias=TypeAliasType('Alias',tuple[X,X],type_params=(X,))
print(Alias,Alias.__value__, Alias.__type_params__,Alias.__parameters__,get_origin(Alias[str]) is Alias)
type Pair[T] = tuple[T,T]
print(Pair.__parameters__,Pair.__value__,get_args(Pair[float]))
for f in (lambda:TypeVar("X",int),lambda:TypeVar("X",int,str,bound=int),lambda:TypeVar("X",contravariant=True,covariant=True)):
    try: f()
    except (TypeError,ValueError) as e:print(type(e).__name__)

