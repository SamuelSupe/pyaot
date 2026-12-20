from random import Random,SystemRandom
r=Random(42)
for f,args in [(r.triangular,()),(r.gauss,(0,1)),(r.expovariate,(2,)),(r.uniform,(-5,11)),(r.gammavariate,(2.5,1.8)),(r.betavariate,(4,2)),(r.vonmisesvariate,(0,.7)),(r.lognormvariate,(.2,.3)),(r.binomialvariate,(100,.2)),(r.normalvariate,())]:
    print(f.__name__,round(f(*args),8))
g=SystemRandom()
print(len(g.randbytes(7)),0 <= g.random() < 1,0<=g.getrandbits(99)<2**99)
for method in [g.getstate,g.setstate]:
    try: method()
    except NotImplementedError: print("stateless")
class Half(Random):
    def random(self): return 0.5
h=Half()
print(h.uniform(-5,5),h.choice(range(4)))
