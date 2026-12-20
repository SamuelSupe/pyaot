from collections import abc, UserList, UserString
from abc import ABC, abstractmethod
import inspect
class Sample(ABC):
    @abstractmethod
    def get(self): ...
class Good(Sample):
    def get(self): return 9
print(inspect.isabstract(Sample), inspect.isabstract(Good))
a = UserList([1, 2])
a.extend([3, 5])
a[1:3] = [7]
print(a, a[1:], isinstance(a, abc.MutableSequence))
s = UserString("hi")
print(s.upper(), s + "!", isinstance(s, abc.Sequence))
print(isinstance({"a": 1}.keys(), abc.KeysView), isinstance({}.items(), abc.MappingView))
print(issubclass(list, abc.Sequence), issubclass(dict, abc.MutableMapping))
