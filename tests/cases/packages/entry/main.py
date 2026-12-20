import importlib
import shared
import shared.alpha
from shared import beta
import owner
print(shared.alpha.tag, beta.tag, shared.__file__ is None, owner.tag)
try:
    import owner.unrelated
except ModuleNotFoundError as e:
    print('blocked', e.name)
print(importlib.import_module('.meta', package='owner').result())
print(importlib.import_module('.beta', 'shared') is beta)
print(__import__('shared',fromlist=('three',)).three.tag)
print(shared.__spec__.name, owner.__spec__.parent, beta.__spec__.parent)
for call in [lambda: importlib.import_module('.bad'),lambda:importlib.import_module('...bad','shared'),lambda:__import__('shared',level=-1)]:
    try: call()
    except Exception as error: print(type(error).__name__)
lazy import shared.absent
print('unused')
