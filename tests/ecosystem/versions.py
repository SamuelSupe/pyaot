from packaging.version import Version, InvalidVersion
from packaging.specifiers import SpecifierSet
values = ('1.2','2.0rc3','1!0.0','1.2.0.post1','v2.0.0-beta.1','2.0.dev12','2.0+local.1')
print([str(v) for v in sorted(map(Version,values))])
print(Version('1.2.0')==Version('1.2'), Version('1.2rc1').release)
s = SpecifierSet('>=1.2,<3,!=1.4.*')
print(list(s.filter(['1','1.2','1.4.5','2.1','3.3'])))
try: Version('bad')
except InvalidVersion as ex: print(ex)
