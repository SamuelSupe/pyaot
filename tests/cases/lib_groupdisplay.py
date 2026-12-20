import collections
class Nested(ExceptionGroup): pass
for seq in ([KeyError(1), TypeError(2)],collections.deque([KeyError(3),ValueError(4)])):
    group=Nested("original",seq)
    seq.clear()
    print(repr(group),len(group.exceptions),group.args)
    group.args=()
    print(repr(group))
class Strict(BaseExceptionGroup, ValueError): pass
for cls in (Strict, Nested):
    try: cls("test",[KeyboardInterrupt()])
    except TypeError as e: print(str(e))
print(ExceptionGroup[ValueError].__origin__ is ExceptionGroup)

