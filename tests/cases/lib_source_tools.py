import pyclbr
import timeit
import sys
from pathlib import Path

Path('inspect_only.py').write_text('''raise RuntimeError("not loaded")
class Root: pass
class Leaf(Root):
    async def visit(self):
        pass
def transform():
    def nested():
        pass
''')
members = pyclbr.readmodule_ex('inspect_only', ['.'])
leaf = members['Leaf']
print('inspect_only' in sys.modules, sorted(members))
print(leaf.name, leaf.super[0].name, leaf.methods, leaf.children['visit'].is_async)
print(list(members['transform'].children))

events = []
clock = lambda: len(events) * 0.5
timer = timeit.Timer(lambda: events.append('run'), lambda: events.append('setup'), timer=clock)
print(timer.repeat(2, 3), events)
print(timeit.timeit(lambda: events.append(1), number=2, timer=clock))
