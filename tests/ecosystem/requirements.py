from packaging.requirements import Requirement, InvalidRequirement
from packaging.utils import canonicalize_name, parse_wheel_filename
r = Requirement('Foo-Bar[io,测试]>=1.2,<2; python_version >= "3.10"'.replace('测试','csv'))
print(r.name,sorted(r.extras),r.specifier.contains('1.5'),canonicalize_name('Foo_Bar.baz'))
print(r.marker.evaluate({'python_version':'3.9'}),r.marker.evaluate({'python_version':'3.14'}))
name,v,build,tags=parse_wheel_filename('hello_world-1.2.0-py3-none-any.whl')
print(name,v,build,sorted(map(str,tags)))
