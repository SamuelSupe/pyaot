d = {True: 'a', 1: 'b', 1.0: 'c'}
print(len(d), d[True], list(d))
print(len({False, 0.0, -0.0, 0}), hash(3.0) == hash(3))
print(2**53 + 1 == float(2**53), len({2**53+1, float(2**53)}))
