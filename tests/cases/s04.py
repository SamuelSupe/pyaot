def add(x, y):
    return x + y

for x, y in [(1, 2), (2.5, 1), ("a", "β"), (3, "3"), (3, 4)]:
    try:
        print(add(x, y))
    except TypeError as e:
        print(type(e).__name__)
