events=[]
class Trace(dict):
    def __getitem__(self,n):
        events.append(('get',n))
        if n == "config":return 12
        return super().__getitem__(n)
    def __setitem__(self,n,v):
        events.append(('put',n))
        if n=="count": v+=1
        super().__setitem__(n,v)
    def __delitem__(self,n):
        events.append(('del',n))
        super().__delitem__(n)
class Meta(type):
    @classmethod
    def __prepare__(mcls,n,bases): return Trace()
    def __new__(mcls,n,bases,ns):
        print(type(ns).__name__,list(ns),ns["count"])
        return super().__new__(mcls,n,bases,ns)
class A(metaclass=Meta):
    "example"
    count=config*2
    seen=count
    x=42
    del x
    def get(self):
        self.z=3
        self.a=self.z
        return __class__,self
print(events)
print(A.count,A.seen,A.__doc__,A.__firstlineno__,A.__static_attributes__)
print(A().get()[0] is A)
