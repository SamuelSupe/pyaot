from abc import ABC, get_cache_token
from collections.abc import Iterable, MutableSequence, Mapping, Callable
class Reader(ABC):
    pass
class TextReader(Reader):
    pass
class Source:
    pass
class Child(Source):
    pass
before = get_cache_token()
print(TextReader.register(Source) is Source, get_cache_token() != before)
print(isinstance(Child(), Reader), issubclass(Source, TextReader), Source.__bases__ == (object,))
print(isinstance([], MutableSequence), isinstance({}, Mapping), isinstance("hi", Iterable), isinstance(print, Callable))
try:
    TextReader.register(Reader)
except RuntimeError:
    print("cycle")
