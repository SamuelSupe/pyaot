import gc
import sys

def recursive(n):
    if n:
        return 1 + recursive(n - 1)
    return 0

def chain(n):
    current = None
    for i in range(n):
        current = (i, current)
    return current

def normal():
    assert recursive(200) == 200
    try:
        recursive(2000)
    except RecursionError:
        print("recursion")
    else:
        raise AssertionError("no recursion guard")
    head = chain(100000)
    assert head[0] == 99999
    del head
    gc.collect()
    print("released")

def allocation():
    original = [3, 7]
    alias = original
    try:
        original *= 200000000
    except MemoryError:
        print("memory")
    else:
        raise AssertionError("address limit missing")
    assert original is alias and original == [3, 7]
    print(sum(alias))

if sys.argv[1] == "normal":
    normal()
else:
    allocation()
