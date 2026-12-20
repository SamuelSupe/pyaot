import pickle,copyreg,copy
class Point:
    def __init__(self,x,y):self.x=x;self.y=y
    def __reduce__(self):return type(self),(self.x,self.y+5)
class Pair:
    def __init__(self,x,y):self.xy=(x,y)
def restore(pair):return Pair, pair.xy
copyreg.pickle(Pair,restore)
print(pickle.loads(pickle.dumps(Point(3,4))).y)
print(pickle.loads(pickle.dumps(Pair(3,4))).xy)
print(copy.copy(Point(3,4)).y)
print(copy.deepcopy(Pair(3,[4])).xy)
class Label(str):
    def __new__(cls, value, lang):
        self=super().__new__(cls,value)
        self.lang=lang
        return self
    def __getnewargs_ex__(self):return (str(self),), {'lang':self.lang}
a=Label("name","cn")
print(pickle.loads(pickle.dumps(a)).lang)

