from reprlib import recursive_repr
class A:
    def __repr__(self):
        if hasattr(self, 'seen'):
            return 'done'
        self.seen = True
        return '<' + repr(self) + '>'

class B:
    @recursive_repr('cycle')
    def __repr__(self):
        return 'B(' + repr(self) + ')'

class C:
    def __repr__(self):
        return repr(self)

print(A(), B())
try:
    repr(C())
except RecursionError:
    print('recursion error')
a = []
a.append(a)
print(a)
