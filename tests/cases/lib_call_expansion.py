def run(**kw):
    print("should not run")
def extra():
    print("extra mapping evaluated")
    return {"x": 1}
class Pairs:
    def keys(self):
        return [42, "other"]
    def __getitem__(self, key):
        print("lookup", key)
        return key
for obj in ({1: 2}, Pairs()):
    try:
        run(**obj, **extra())
    except TypeError as e:
        print(type(e).__name__, str(e))
try:
    run(x=0, **extra())
except TypeError:
    print("duplicate")
