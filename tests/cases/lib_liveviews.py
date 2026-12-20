import sys

def outer():
    count = 10
    def change(number):
        nonlocal count
        alias = lambda: count
        before = locals()
        view = sys._getframe().f_locals
        view["number"] = 44
        for invalid in (lambda: view.update(x=0), lambda: view.update([("x", 0)])):
            try:
                invalid()
            except TypeError:
                print("type")
        view.update({"count": 91, "extra": "memo"})
        before["number"] = -1
        print(number, count, alias(), view.get("extra"), locals().get("extra"))
        try:
            del view["number"]
        except Exception as e:
            print(type(e).__name__)
        print(view.pop("extra"), "extra" in view, number)
    change(3)
    return count

print(outer())

def stream(start):
    total = start
    yield total
    yield total + 1

s = stream(5)
print(next(s))
s.gi_frame.f_locals["total"] = 12
print(next(s))
s.close()
g = (x * 2 for x in [1, 2])
g.gi_frame.f_locals[".0"] = iter([4, 5])
print(list(g))

