def add(a, b):
    return a + b

print(add(2**63 - 1, 1))
print(add("观测", "云"))
print(add(1.5, 2.0))

try:
    print(add(1, "1"))
except TypeError as error:
    print(type(error).__name__)
finally:
    print("done")
