"""Integer overflow, negative division and runtime input."""
import sys

def product(n):
    result = 1
    for k in range(2, n + 1):
        result *= k
    return result

x = int(sys.argv[1])
print(x + 1)
print(divmod(x, 3))
print(product(30))
