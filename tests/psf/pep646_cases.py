"""Generated from the PSF PEP 646 syntax doctest."""
class AClass:
   def __init__(self):
       self._setitem_name = None
       self._setitem_val = None
       self._delitem_name = None
   def __setitem__(self, name, val):
       self._delitem_name = None
       self._setitem_name = name
       self._setitem_val = val
   def __repr__(self):
       if self._setitem_name is not None:
           return f"A[{self._setitem_name}]={self._setitem_val}"
       elif self._delitem_name is not None:
           return f"delA[{self._delitem_name}]"
   def __getitem__(self, name):
       return ParameterisedA(name)
   def __delitem__(self, name):
       self._setitem_name = None
       self._delitem_name = name

class ParameterisedA:
   def __init__(self, name):
       self._name = name
   def __repr__(self):
       return f"A[{self._name}]"
   def __iter__(self):
       for p in self._name:
           yield p

class B:
   def __iter__(self):
       yield StarredB()
   def __repr__(self):
       return "B"

class StarredB:
   def __repr__(self):
       return "StarredB"

A = AClass()

b = B()

assert repr(A[*b]) == 'A[(StarredB,)]', "example 6"
A[*b] = 1
assert repr(A) == 'A[(StarredB,)]=1', "example 7"
del A[*b]
assert repr(A) == 'delA[(StarredB,)]', "example 8"
assert repr(A[*b, *b]) == 'A[(StarredB, StarredB)]', "example 9"
A[*b, *b] = 1
assert repr(A) == 'A[(StarredB, StarredB)]=1', "example 10"
del A[*b, *b]
assert repr(A) == 'delA[(StarredB, StarredB)]', "example 11"
assert repr(A[b, *b]) == 'A[(B, StarredB)]', "example 12"
A[b, *b] = 1
assert repr(A) == 'A[(B, StarredB)]=1', "example 13"
del A[b, *b]
assert repr(A) == 'delA[(B, StarredB)]', "example 14"
assert repr(A[*b, b]) == 'A[(StarredB, B)]', "example 15"
A[*b, b] = 1
assert repr(A) == 'A[(StarredB, B)]=1', "example 16"
del A[*b, b]
assert repr(A) == 'delA[(StarredB, B)]', "example 17"
assert repr(A[b, b, *b]) == 'A[(B, B, StarredB)]', "example 18"
A[b, b, *b] = 1
assert repr(A) == 'A[(B, B, StarredB)]=1', "example 19"
del A[b, b, *b]
assert repr(A) == 'delA[(B, B, StarredB)]', "example 20"
assert repr(A[*b, b, b]) == 'A[(StarredB, B, B)]', "example 21"
A[*b, b, b] = 1
assert repr(A) == 'A[(StarredB, B, B)]=1', "example 22"
del A[*b, b, b]
assert repr(A) == 'delA[(StarredB, B, B)]', "example 23"
assert repr(A[b, *b, b]) == 'A[(B, StarredB, B)]', "example 24"
A[b, *b, b] = 1
assert repr(A) == 'A[(B, StarredB, B)]=1', "example 25"
del A[b, *b, b]
assert repr(A) == 'delA[(B, StarredB, B)]', "example 26"
assert repr(A[b, b, *b, b]) == 'A[(B, B, StarredB, B)]', "example 27"
A[b, b, *b, b] = 1
assert repr(A) == 'A[(B, B, StarredB, B)]=1', "example 28"
del A[b, b, *b, b]
assert repr(A) == 'delA[(B, B, StarredB, B)]', "example 29"
assert repr(A[b, *b, b, b]) == 'A[(B, StarredB, B, B)]', "example 30"
A[b, *b, b, b] = 1
assert repr(A) == 'A[(B, StarredB, B, B)]=1', "example 31"
del A[b, *b, b, b]
assert repr(A) == 'delA[(B, StarredB, B, B)]', "example 32"
assert repr(A[A[b, *b, b]]) == 'A[A[(B, StarredB, B)]]', "example 33"
A[A[b, *b, b]] = 1
assert repr(A) == 'A[A[(B, StarredB, B)]]=1', "example 34"
del A[A[b, *b, b]]
assert repr(A) == 'delA[A[(B, StarredB, B)]]', "example 35"
assert repr(A[*A[b, *b, b]]) == 'A[(B, StarredB, B)]', "example 36"
A[*A[b, *b, b]] = 1
assert repr(A) == 'A[(B, StarredB, B)]=1', "example 37"
del A[*A[b, *b, b]]
assert repr(A) == 'delA[(B, StarredB, B)]', "example 38"
assert repr(A[b, ...]) == 'A[(B, Ellipsis)]', "example 39"
A[b, ...] = 1
assert repr(A) == 'A[(B, Ellipsis)]=1', "example 40"
del A[b, ...]
assert repr(A) == 'delA[(B, Ellipsis)]', "example 41"
assert repr(A[*A[b, ...]]) == 'A[(B, Ellipsis)]', "example 42"
A[*A[b, ...]] = 1
assert repr(A) == 'A[(B, Ellipsis)]=1', "example 43"
del A[*A[b, ...]]
assert repr(A) == 'delA[(B, Ellipsis)]', "example 44"
l = [1, 2, 3]

assert repr(A[*l]) == 'A[(1, 2, 3)]', "example 46"
A[*l] = 1
assert repr(A) == 'A[(1, 2, 3)]=1', "example 47"
del A[*l]
assert repr(A) == 'delA[(1, 2, 3)]', "example 48"
assert repr(A[*l, 4]) == 'A[(1, 2, 3, 4)]', "example 49"
A[*l, 4] = 1
assert repr(A) == 'A[(1, 2, 3, 4)]=1', "example 50"
del A[*l, 4]
assert repr(A) == 'delA[(1, 2, 3, 4)]', "example 51"
assert repr(A[0, *l]) == 'A[(0, 1, 2, 3)]', "example 52"
A[0, *l] = 1
assert repr(A) == 'A[(0, 1, 2, 3)]=1', "example 53"
del A[0, *l]
assert repr(A) == 'delA[(0, 1, 2, 3)]', "example 54"
assert repr(A[1:2, *l]) == 'A[(slice(1, 2, None), 1, 2, 3)]', "example 55"
A[1:2, *l] = 1
assert repr(A) == 'A[(slice(1, 2, None), 1, 2, 3)]=1', "example 56"
del A[1:2, *l]
assert repr(A) == 'delA[(slice(1, 2, None), 1, 2, 3)]', "example 57"
assert repr(repr(A[1:2, *l]) == repr(A[1:2, 1, 2, 3])) == 'True', "example 58"
t = (1, 2, 3)

assert repr(A[*t]) == 'A[(1, 2, 3)]', "example 60"
A[*t] = 1
assert repr(A) == 'A[(1, 2, 3)]=1', "example 61"
del A[*t]
assert repr(A) == 'delA[(1, 2, 3)]', "example 62"
assert repr(A[*t, 4]) == 'A[(1, 2, 3, 4)]', "example 63"
A[*t, 4] = 1
assert repr(A) == 'A[(1, 2, 3, 4)]=1', "example 64"
del A[*t, 4]
assert repr(A) == 'delA[(1, 2, 3, 4)]', "example 65"
assert repr(A[0, *t]) == 'A[(0, 1, 2, 3)]', "example 66"
A[0, *t] = 1
assert repr(A) == 'A[(0, 1, 2, 3)]=1', "example 67"
del A[0, *t]
assert repr(A) == 'delA[(0, 1, 2, 3)]', "example 68"
assert repr(A[1:2, *t]) == 'A[(slice(1, 2, None), 1, 2, 3)]', "example 69"
A[1:2, *t] = 1
assert repr(A) == 'A[(slice(1, 2, None), 1, 2, 3)]=1', "example 70"
del A[1:2, *t]
assert repr(A) == 'delA[(slice(1, 2, None), 1, 2, 3)]', "example 71"
assert repr(repr(A[1:2, *t]) == repr(A[1:2, 1, 2, 3])) == 'True', "example 72"
def returns_list():
    return [1, 2, 3]

assert repr(A[returns_list()]) == 'A[[1, 2, 3]]', "example 74"
A[returns_list()] = 1
assert repr(A) == 'A[[1, 2, 3]]=1', "example 75"
del A[returns_list()]
assert repr(A) == 'delA[[1, 2, 3]]', "example 76"
assert repr(A[returns_list(), 4]) == 'A[([1, 2, 3], 4)]', "example 77"
A[returns_list(), 4] = 1
assert repr(A) == 'A[([1, 2, 3], 4)]=1', "example 78"
del A[returns_list(), 4]
assert repr(A) == 'delA[([1, 2, 3], 4)]', "example 79"
assert repr(A[*returns_list()]) == 'A[(1, 2, 3)]', "example 80"
A[*returns_list()] = 1
assert repr(A) == 'A[(1, 2, 3)]=1', "example 81"
del A[*returns_list()]
assert repr(A) == 'delA[(1, 2, 3)]', "example 82"
assert repr(A[*returns_list(), 4]) == 'A[(1, 2, 3, 4)]', "example 83"
A[*returns_list(), 4] = 1
assert repr(A) == 'A[(1, 2, 3, 4)]=1', "example 84"
del A[*returns_list(), 4]
assert repr(A) == 'delA[(1, 2, 3, 4)]', "example 85"
assert repr(A[0, *returns_list()]) == 'A[(0, 1, 2, 3)]', "example 86"
A[0, *returns_list()] = 1
assert repr(A) == 'A[(0, 1, 2, 3)]=1', "example 87"
del A[0, *returns_list()]
assert repr(A) == 'delA[(0, 1, 2, 3)]', "example 88"
assert repr(A[*returns_list(), *returns_list()]) == 'A[(1, 2, 3, 1, 2, 3)]', "example 89"
A[*returns_list(), *returns_list()] = 1
assert repr(A) == 'A[(1, 2, 3, 1, 2, 3)]=1', "example 90"
del A[*returns_list(), *returns_list()]
assert repr(A) == 'delA[(1, 2, 3, 1, 2, 3)]', "example 91"
assert repr(A[1:2, *b]) == 'A[(slice(1, 2, None), StarredB)]', "example 92"
assert repr(A[*b, 1:2]) == 'A[(StarredB, slice(1, 2, None))]', "example 93"
assert repr(A[1:2, *b, 1:2]) == 'A[(slice(1, 2, None), StarredB, slice(1, 2, None))]', "example 94"
assert repr(A[*b, 1:2, *b]) == 'A[(StarredB, slice(1, 2, None), StarredB)]', "example 95"
assert repr(A[1:, *b]) == 'A[(slice(1, None, None), StarredB)]', "example 96"
assert repr(A[*b, 1:]) == 'A[(StarredB, slice(1, None, None))]', "example 97"
assert repr(A[1:, *b, 1:]) == 'A[(slice(1, None, None), StarredB, slice(1, None, None))]', "example 98"
assert repr(A[*b, 1:, *b]) == 'A[(StarredB, slice(1, None, None), StarredB)]', "example 99"
assert repr(A[:1, *b]) == 'A[(slice(None, 1, None), StarredB)]', "example 100"
assert repr(A[*b, :1]) == 'A[(StarredB, slice(None, 1, None))]', "example 101"
assert repr(A[:1, *b, :1]) == 'A[(slice(None, 1, None), StarredB, slice(None, 1, None))]', "example 102"
assert repr(A[*b, :1, *b]) == 'A[(StarredB, slice(None, 1, None), StarredB)]', "example 103"
assert repr(A[:, *b]) == 'A[(slice(None, None, None), StarredB)]', "example 104"
assert repr(A[*b, :]) == 'A[(StarredB, slice(None, None, None))]', "example 105"
assert repr(A[:, *b, :]) == 'A[(slice(None, None, None), StarredB, slice(None, None, None))]', "example 106"
assert repr(A[*b, :, *b]) == 'A[(StarredB, slice(None, None, None), StarredB)]', "example 107"
def f1(*args: *b): pass

assert repr(f1.__annotations__) == "{'args': StarredB}", "example 109"
def f2(*args: *b, arg1): pass

assert repr(f2.__annotations__) == "{'args': StarredB}", "example 111"
def f3(*args: *b, arg1: int): pass

assert repr(f3.__annotations__) == "{'args': StarredB, 'arg1': <class 'int'>}", "example 113"
def f4(*args: *b, arg1: int = 2): pass

assert repr(f4.__annotations__) == "{'args': StarredB, 'arg1': <class 'int'>}", "example 115"
print("PEP 646: 103 outputs verified")
