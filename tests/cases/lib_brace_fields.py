import string
f=string.Formatter()
print(list(f.parse('A{{B}}{user.name!s:>{width}}{0[x:y!]}')))
class Field:
    name = 'Ha'
    def __repr__(self): print('repr'); return 'X'
    def __format__(self,s): print('format',s); return '4'
print('{0!r:>{1}}'.format(Field(),Field()))
print('{[x:y!]} {user.name} {0}'.replace(' {0}', '').format({'x:y!':23},user=Field()))
print(f.format('{:07.2f} {0!r}'.replace('{0','{'),12.3,'a'))
print(f.format('{x[0]:{k}}',x=[17],k='04d'))
class Custom(string.Formatter):
    def convert_field(self,value,conversion):
        if conversion=='u': return str(value).upper()
        return super().convert_field(value, conversion)
print(Custom().format('Hello, {who!u}.',who='tester'))
for spec in ['{} {0}','{0} {}','{x!aa}', '{0[0]tail}', '{0.}', '{0!q}', '{0:{1:{2}}}', '{0[}']:
    try: print(spec.format([1],2,3,x='a'))
    except Exception as ex: print(type(ex).__name__)
try: print('{}'.format_map({}))
except Exception as ex: print(type(ex).__name__)
print('{0[0]} {0[-1]}'.format({0:1,'-1':'last'}))
t=string.Template('Hi $name (${n}) $$')
print(t.substitute(name='Amy',n=2),t.get_identifiers(),t.is_valid())
class T(string.Template):
    delimiter='@'
print(T('hi @who').substitute(who='A'))
