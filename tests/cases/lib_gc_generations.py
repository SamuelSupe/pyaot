import gc, weakref

class Item:
    pass

def tracked_objects():
    a = Item()
    gc.collect(2)
    b = Item()
    b.me = b
    a.child = b
    ref = weakref.ref(b)
    del b
    gc.collect(0)
    print(ref() is a.child, any(o is ref() for o in gc.get_objects(generation=1)))
    del a.child
    gc.collect(0)
    print(ref() is not None)
    gc.collect(1)
    print(ref() is None)
    before = gc.get_stats()
    gc.collect(2)
    after = gc.get_stats()
    print([n['collections'] - o['collections'] for n, o in zip(after, before)])
    print(sorted(after[0]), after[2]['duration'] > before[2]['duration'])

def frozen_cycle():
    node = Item()
    node.me = node
    ref = weakref.ref(node)
    gc.freeze()
    try:
        del node
        gc.collect()
        print(gc.get_freeze_count() > 0, ref() is not None)
        other = Item()
        other.me = other
        other_ref = weakref.ref(other)
        del other
        gc.collect()
        print(other_ref() is None)
    finally:
        gc.unfreeze()
    gc.collect()
    print(gc.get_freeze_count(), ref() is None)

def save_all():
    gc.collect(2)
    old = gc.get_debug()
    previous = len(gc.garbage)
    try:
        gc.set_debug(gc.DEBUG_SAVEALL)
        value = []
        value.append(value)
        address = id(value)
        del value
        gc.collect()
        print(any(id(v) == address and v[0] is v for v in gc.garbage))
    finally:
        gc.set_debug(old)
        del gc.garbage[previous:]

gc.disable()
try:
    tracked_objects()
    frozen_cycle()
    save_all()
finally:
    gc.enable()
