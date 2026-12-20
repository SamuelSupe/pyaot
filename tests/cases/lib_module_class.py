from types import ModuleType
class Named(ModuleType):
    def __init__(self, label):
        super().__init__('prefix.' + label, 'docs')
        self.result = 22
    def __getattr__(self, name):
        if name == 'computed':
            return self.result + 4
        raise AttributeError(name)

n = Named('first')
print(n.__name__, n.__doc__, n.computed, n.__spec__, n.__package__, n.__loader__)
n.__dict__['result'] *= 2
print(n.result, n.computed, isinstance(n, ModuleType))
class Simple(ModuleType): pass
m = Simple('again')
print(m.__name__, m.__doc__, sorted(vars(m)))
class Override(ModuleType):
    def __getattr__(self, key):
        if key == 'late':
            return key.upper()
        raise AttributeError(key)
p = ModuleType('tmp')
p.__class__ = Override
print(p.late, type(p).__name__)
p.__class__ = ModuleType
print(hasattr(p, 'late'))
