import operator as o
class Ops:
    add = o.add
    find = o.indexOf
    test = o.contains
    get = o.getitem
    mul = o.imul
    ge = o.ge
    negate = o.neg
    create = o.call
op=Ops()
print(op.add(2,3),op.find('abc','b'),op.test([1,2],1),op.get({3:'x'},3),op.ge(4,4),op.negate(4))
x=['a']
print(op.mul(x,2) is x,x,op.create(dict,x=5))
class Index:
    def __index__(self): return 1<<80
print(o.index(Index()),o.countOf('abcab','a'),o.concat('x','y'))
try: o.concat(1,2)
except TypeError: print('unsupported')

