z = complex(0.,1.)
for n in range(-6, 8):
    print(n, z ** n, complex(2,3)**n)
print(complex(-0.,-0.), complex(-0.,0.), complex(1.,-0.), complex(2.,-0.) + 2)
print(z/2, 2/z, (2+1j)/(3-4j), z * 3, 2 - z, 1j + 1j)
print(sum([1e18+1e18j, 1+4j,-1e18-1e18j]))
for n in (2**53, 2**53+1, 2**90+3, 2**100):
    print(complex(float(n)) == n)
v = complex(float('nan'))
print(v == v, v != v, [v] == [v])
for expr in (lambda: z/0, lambda: pow(0j,-1), lambda: (1e155+2j)**2):
    try: print(expr())
    except Exception as e: print(type(e).__name__)
