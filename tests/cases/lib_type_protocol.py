from typing import Protocol, runtime_checkable, is_protocol, get_protocol_members,TypeVar
class Static(Protocol):
    def read(self): ...
@runtime_checkable
class Data(Protocol):
    name:str
    def read(self): ...
@runtime_checkable
class Reader(Static,Protocol):
    def close(self): ...
class Real:
    def __init__(self): self.name="blob"
    def read(self): return "ok"
    def close(self): pass
class Broken:
    name='x'
    read=None
print(is_protocol(Reader),is_protocol(Protocol),is_protocol(Real), sorted(get_protocol_members(Reader)),sorted(get_protocol_members(Data)))
print(isinstance(Real(), Data),isinstance(Broken(),Data), isinstance(Real(),Reader),issubclass(Real,Reader))
for f in (lambda:issubclass(Real,Data),lambda:isinstance(Real(),Static),lambda:Reader(),lambda:runtime_checkable(Real)):
    try: f()
    except TypeError: print("restricted")
class Impl(Reader):
    def read(self):return 1
    def close(self):pass
print(is_protocol(Impl),isinstance(Impl(),Reader))

