def decorate(cls):return cls
@decorate
class C:
    def __init__(self):
        self.y=2
        self.x = self.y*2
        self.y += 1
    def touch(self):
        self.y=3
        self.z : int = 1
        self.missing : int
        def nested():
            self.w=7
    def more(obj):
        obj.q=4
    class D:
        def __init__(self):
            self.inner=2
print(C.__firstlineno__,C.__static_attributes__, C.D.__static_attributes__)
C.__module__='customized'
print(hasattr(C,'__firstlineno__'),C.__module__)

