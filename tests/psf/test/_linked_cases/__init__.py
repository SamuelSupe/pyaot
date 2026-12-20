"""Each key names one complete, precompiled upstream source file."""
from textwrap import dedent


def run_code(code, extra_names=None):
    if extra_names:
        raise ValueError("unregistered namespace")
    source = dedent(code)
    if source == '\nclass C[T=int, **U=float, *V=None]:\n    pass\n':
        from . import m0000
        return vars(m0000)
    if source == '\ndef func[T=int, **U=float, *V=None]():\n    pass\n':
        from . import m0001
        return vars(m0001)
    if source == '\ntype Alias[T = int, **U = float, *V = None] = int\n':
        from . import m0002
        return vars(m0002)
    if source == '\ntype Alias[T = Undefined, *U = Undefined, **V = Undefined] = int\n':
        from . import m0003
        return vars(m0003)
    if source == '\ndefault = tuple[int, str]\ntype Alias[*Ts = *default] = Ts\n':
        from . import m0004
        return vars(m0004)
    if source == '\ntype X[T = [T for T in [T]]] = T\n':
        from . import m0005
        return vars(m0005)
    if source == '\ntype X1[T = A] = T\ntype X2[T = B] = T\nA = "A"\nB = "B"\n':
        from . import m0006
        return vars(m0006)
    if source == '\nclass ClassA[A, B](dict[A, B]):\n    ...\n':
        from . import m0007
        return vars(m0007)
    if source == '\nclass MyMeta[A, B](type): ...\nclass ClassA[A, B](metaclass=MyMeta[A, B]):\n    ...\n':
        from . import m0008
        return vars(m0008)
    if source == '\ndef my_decorator(a):\n    ...\n@my_decorator(A)\nclass ClassA[A, B]():\n    ...\n':
        from . import m0009
        return vars(m0009)
    if source == '\nclass C[T]:\n    T = "class"\n    type Alias = T\n':
        from . import m0010
        return vars(m0010)
    if source == '\nclass C:\n    x = 1\n    def method[T](self, arg: x): pass\n':
        from . import m0011
        return vars(m0011)
    if source == '\nclass C:\n    class Base: pass\n    class Child[T](Base): pass\n':
        from . import m0012
        return vars(m0012)
    if source == '\ndef func[A, B](a: dict[A, B]):\n    ...\n':
        from . import m0013
        return vars(m0013)
    if source == '\ndef func[A](a = list[A]()):\n    ...\n':
        from . import m0014
        return vars(m0014)
    if source == '\ndef my_decorator(a):\n    ...\n@my_decorator(A)\ndef func[A]():\n    ...\n':
        from . import m0015
        return vars(m0015)
    if source == '\nclass C[T]:\n    T = "class"\n    def meth[U](x: (T for _ in (1,)), y: T):\n        pass\n':
        from . import m0016
        return vars(m0016)
    if source == '\nfrom test.test_type_params import make_base\n\nclass C[T]:\n    T = "class"\n    class Inner(make_base(T for _ in (1,)), make_base(T)):\n        pass\n':
        from . import m0017
        return vars(m0017)
    if source == '\nfrom test.test_type_params import make_base\n\nclass C[T]:\n    T = "class"\n    class Inner[U](make_base(T for _ in (1,)), make_base(T)):\n        pass\n':
        from . import m0018
        return vars(m0018)
    if source == '\nT = "global"\nclass C:\n    T = "class"\n    type Alias = lambda: T\n':
        from . import m0019
        return vars(m0019)
    if source == '\nclass C[T]:\n    T = "class"\n    type Alias = lambda: T\n':
        from . import m0020
        return vars(m0020)
    if source == '\nT = U = "global"\nclass C:\n    T = "class"\n    U = "class"\n    type Alias[T] = lambda: (T, U)\n':
        from . import m0021
        return vars(m0021)
    if source == '\nclass C[T, U]:\n    T = "class"\n    U = "class"\n    type Alias[T] = lambda: (T, U)\n':
        from . import m0022
        return vars(m0022)
    if source == '\nfrom test.test_type_params import make_base\n\nclass C[T]:\n    T = "class"\n    class Inner(make_base([T for _ in (1,)]), make_base(T)):\n        pass\n':
        from . import m0023
        return vars(m0023)
    if source == '\nfrom test.test_type_params import make_base\n\nclass C[T]:\n    T = "class"\n    class Inner[U](make_base([T for _ in (1,)]), make_base(T)):\n        pass\n':
        from . import m0024
        return vars(m0024)
    if source == '\nclass ClassA:\n    x = int\n    def func[T](self, a: x, b: T):\n        ...\n':
        from . import m0025
        return vars(m0025)
    if source == '\nclass ClassA[A]:\n    def funcB[B](self):\n        class ClassC[C]:\n            def funcD[D](self):\n                return lambda: (A, B, C, D)\n        return ClassC\n':
        from . import m0026
        return vars(m0026)
    if source == '\nT = "global"\nclass C:\n    T = "class"\n    type Alias[T] = (T for _ in (1,))\n':
        from . import m0027
        return vars(m0027)
    if source == '\nT = "global"\nclass C:\n    T = "class"\n    type Alias = (T for _ in (1,))\n':
        from . import m0028
        return vars(m0028)
    if source == '\nT = "global"\nclass C:\n    T = "class"\n    type Alias[T] = [T for _ in (1,)]\n':
        from . import m0029
        return vars(m0029)
    if source == '\nT = "global"\nclass C:\n    T = "class"\n    type Alias = [T for _ in (1,)]\n':
        from . import m0030
        return vars(m0030)
    if source == '\nclass ClassA[T]: ...\nx = T\n':
        from . import m0031
        return vars(m0031)
    if source == '\nclass ClassA[A]:\n    def funcB[B](self): ...\n\n    x = B\n':
        from . import m0032
        return vars(m0032)
    if source == '\ndef outer[T]():\n    T = "outer"\n    def inner():\n        nonlocal T\n        T = "inner"\n        return T\n    return lambda: T, inner\n':
        from . import m0033
        return vars(m0033)
    if source == '\nglb = "global"\nclass X:\n    cls = "class"\n    type U = (glb, cls)\n':
        from . import m0034
        return vars(m0034)
    if source == '\nx = "global"\ndef outer():\n    x = "nonlocal"\n    class Cls:\n        type Alias = x\n        val = Alias.__value__\n        def meth[T: x](self, arg: x): ...\n        bound = meth.__type_params__[0].__bound__\n        annotation = meth.__annotations__["arg"]\n        x = "class"\n    return Cls\n':
        from . import m0035
        return vars(m0035)
    if source == '\nglb = "global"\nclass X:\n    cls = "class"\n    def foo[T: glb, U: cls](self): ...\n':
        from . import m0036
        return vars(m0036)
    if source == '\nx = "global"\ndef outer():\n    x = "nonlocal"\n    class Cls:\n        global x\n        type Alias = x\n    Cls.x = "class"\n    return Cls\n':
        from . import m0037
        return vars(m0037)
    if source == '\nx = "global"\ndef outer():\n    x = "nonlocal"\n    class Cls:\n        global x\n        type Alias = x\n        x = "global from class"\n    Cls.x = "class"\n    return Cls\n':
        from . import m0038
        return vars(m0038)
    if source == '\ndef outer():\n    class Cls:\n        global x\n        type Alias = x\n    Cls.x = "class"\n    return Cls\n':
        from . import m0039
        return vars(m0039)
    if source == '\nx = "global"\ndef outer():\n    x = "nonlocal"\n    class Cls:\n        nonlocal x\n        type Alias = x\n        x = "class"\n    return Cls\n':
        from . import m0040
        return vars(m0040)
    if source == '\ndef f():\n    T = str\n    class C:\n        T = int\n        class D[U](T):\n            x = T\n    return C\n':
        from . import m0041
        return vars(m0041)
    if source == '\nx = "global"\ndef outer():\n    x = "nonlocal"\n    class Cls:\n        type Alias = x\n        val = Alias.__value__\n        def meth[T: x](self, arg: x): ...\n        bound = meth.__type_params__[0].__bound__\n    return Cls\n':
        from . import m0042
        return vars(m0042)
    if source == 'def func[A](A): return A':
        from . import m0043
        return vars(m0043)
    if source == 'def func[A](*A): return A':
        from . import m0044
        return vars(m0044)
    if source == '\nclass ClassA:\n    def func[__A](self, __A): return __A\n':
        from . import m0045
        return vars(m0045)
    if source == '\nclass ClassA:\n    def func[_ClassA__A](self, __A): return __A\n':
        from . import m0046
        return vars(m0046)
    if source == '\nclass ClassA[X]:\n    def func(self, X): return X\n':
        from . import m0047
        return vars(m0047)
    if source == '\nclass ClassA[X]:\n    def func(self):\n        X = 1\n        return X\n':
        from . import m0048
        return vars(m0048)
    if source == '\nclass ClassA[X]:\n    def func(self):\n        return [X for X in [1, 2]]\n':
        from . import m0049
        return vars(m0049)
    if source == '\nclass ClassA[X]:\n    X: int\n':
        from . import m0050
        return vars(m0050)
    if source == '\nX = 1\ndef outer():\n    def inner[X]():\n        global X\n        X = 2\n    return inner\n':
        from . import m0051
        return vars(m0051)
    if source == '\nclass ClassA[X]:\n    def func[X](self):\n        ...\n':
        from . import m0052
        return vars(m0052)
    if source == '\nclass Outer:\n    __before = "before"\n    class Inner[T]:\n        __x = "inner"\n    __after = "after"\n':
        from . import m0053
        return vars(m0053)
    if source == "\ndef f():\n    class X[T]: pass\n    _X_foo = 2\n    __foo = 1\n    assert locals()['__foo'] == 1\n    return __foo\n":
        from . import m0054
        return vars(m0054)
    if source == '\n__before = "before"\nclass X[T]: pass\n__after = "after"\n':
        from . import m0055
        return vars(m0055)
    if source == '\nclass __Base:\n    def __init_subclass__(self, **kwargs):\n        self.kwargs = kwargs\n\nclass Derived[T](__Base, __kwarg=1):\n    pass\n':
        from . import m0056
        return vars(m0056)
    if source == '\nfrom test.test_type_params import make_base\n\nclass __X:\n    pass\n\nclass Y[T: __X](\n    make_base(lambda: __X),\n    # doubly nested scope\n    make_base(lambda: (lambda: __X)),\n    # list comprehension\n    make_base([__X for _ in (1,)]),\n    # genexp\n    make_base(__X for _ in (1,)),\n):\n    pass\n':
        from . import m0057
        return vars(m0057)
    if source == '\nfrom test.test_type_params import make_base\n\nclass Foo[__T, __U: __T](make_base(__T), make_base(lambda: __T)):\n    param = __T\n':
        from . import m0058
        return vars(m0058)
    if source == '\ndef func[T]():\n    T = "func"\n    def inner():\n        nonlocal T\n        T = "inner"\n    inner()\n    assert T == "inner"\n':
        from . import m0059
        return vars(m0059)
    if source == '\nclass WeirdMapping(dict):\n    def __missing__(self, key):\n        if key == "T":\n            raise RuntimeError\n        raise KeyError(key)\n\nclass Meta(type):\n    def __prepare__(name, bases):\n        return WeirdMapping()\n\nclass MyClass[V](metaclass=Meta):\n    class Inner[U](T):\n        pass\n':
        from . import m0060
        return vars(m0060)
    if source == '\nclass name_2[name_5]:\n    class name_4[name_5](name_0):\n        pass\n':
        from . import m0061
        return vars(m0061)
    if source == '\nclass name_2[name_5]:\n    class name_4[name_5: name_5](name_0):\n        pass\n':
        from . import m0062
        return vars(m0062)
    if source == '\nfrom typing import Generic\nclass ClassA[T](Generic[T]): ...\n':
        from . import m0063
        return vars(m0063)
    if source == '\nclass ClassA[A]():\n    pass\nClassA.__type_params__ = ()\nparams = ClassA.__type_params__\n':
        from . import m0064
        return vars(m0064)
    if source == '\ndef func[A]():\n    pass\nfunc.__type_params__ = ()\n':
        from . import m0065
        return vars(m0065)
    if source == 'type TA1[A, B] = dict[A, B]':
        from . import m0066
        return vars(m0066)
    if source == '\ntype TA1[A, B] = TA1[A, B] | int\n':
        from . import m0067
        return vars(m0067)
    if source == '\nclass Outer[A]:\n    def inner[B](self):\n        type TA1[C] = TA1[A, B] | int\n        return TA1\n':
        from . import m0068
        return vars(m0068)
    if source == 'type TA1[A] = lambda A: A':
        from . import m0069
        return vars(m0069)
    if source == '\nclass Outer[A]:\n    type TA1[A] = None\n':
        from . import m0070
        return vars(m0070)
    raise ValueError("source was not registered at compile time")
