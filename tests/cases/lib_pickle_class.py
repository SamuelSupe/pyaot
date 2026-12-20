import pickle
class Node:
    def __init__(self,name):self.name=name
    def label(self):return self.name.upper()
class Edge:
    __slots__=("a","b")
    def __init__(self,a,b):self.a,self.b=a,b
for p in range(6):
    a=Node("a")
    a.link=a
    n=pickle.loads(pickle.dumps(a,p))
    print(n.label(),n is n.link, type(n) is Node)
    if p>=2:
        x=Edge(a,a)
        e=pickle.loads(pickle.dumps(x,p))
        print(e.a is e.b,e.a is e.a.link)
class Stateful:
    def __init__(self,a):self.a=a
    def __getstate__(self):return self.a+1
    def __setstate__(self,value):self.a=value*2
s=pickle.loads(pickle.dumps(Stateful(4)))
print(s.a)

class Receiver:
    def __reduce__(self):
        raise AssertionError('attribute receiver should not be serialized')

for error in (OSError(17, 'exists', 'one', None, 'two'),
              BlockingIOError(11, 'wait', 2),
              ImportError('module', name='pkg', path='mod.py', name_from='name'),
              AttributeError('bad', name='key', obj=Receiver()),
              NameError('missing', name='var'),
              SyntaxError('typo', ('in.py', 1, 2, 'x', 1, 3)),
              UnicodeDecodeError('ascii', b'x', 0, 1, 'invalid')):
    error.detail = 7
    error.add_note('info')
    print(type(error).__name__, vars(error), error.__reduce__()[1:])
    for protocol in (0, 2, pickle.HIGHEST_PROTOCOL):
        restored = pickle.loads(pickle.dumps(error, protocol))
        print(restored.args, vars(restored), getattr(restored, 'filename2', None),
              getattr(restored, 'name', None), getattr(restored, 'name_from', None),
              getattr(restored, 'obj', None))

