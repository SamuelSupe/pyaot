import random
r=random.Random(1234567890123456789123)
print(r.sample("ab",k=5,counts=[4,2]))
print(r.choices(range(3),cum_weights=[1,3,7],k=8))
print([r.randrange(-10**27,10**27,13) for _ in range(3)])
print(r.getrandbits(0),r.randbytes(7).hex())
for seed in [0,True,-7,2.125,-2.125,b"\xff","上海",bytearray(b"abc")]:
    r.seed(seed)
    print(r.random(),r.getrandbits(97))
r.seed("flat",version=1)
print(r.random(),r.randrange(100))
r.seed(7)
print(round(r.gauss(),10))
s=r.getstate()
print(len(s),len(s[1]),s[0],s[1][-1],s[2] is None)
other=random.Random()
other.setstate(s)
print(other.gauss()==r.gauss(),other.random()==r.random())

