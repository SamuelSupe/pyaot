for x in (2.675, 0.25, -0.0, 1.25, 35.0, -245.0, 2.5e22, 1.0e-310, 0.49999999999999994):
    print([round(x, n) for n in (-400,-22,-2,-1,0,1,2,16,324)])
print(round(number=2.75, ndigits=1))
print(round(1550,-2),round(-1650,-2),round(-150,-2),round(250,-2))
print(round(2.5),round(-3.5),round(88,10**40),round(10.25,-10**40))
for n in (float('nan'), float('inf'),-float('inf')):
    try: print(round(n))
    except Exception as e: print(type(e).__name__,round(n,2))
