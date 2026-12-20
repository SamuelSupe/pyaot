from importlib import metadata as m
from importlib import resources
pkg = m.distribution('PyAOT-Fixture')
print(pkg.name, pkg.version, pkg.metadata['Summary'], pkg.requires)
print(m.version('pyaot_fixture'), sorted(map(str, pkg.files)))
ep, = m.entry_points(group='pyaot.demo')
print(ep.name, ep.value, ep.module, ep.attr, ep.load()())
r = __import__('assets_pack').__spec__.loader.get_resource_reader('assets_pack')
print(isinstance(r, resources.abc.TraversableResources))
print(r.files().joinpath('locale', 'zh.txt').read_text(encoding='utf-8').strip())
print(m.packages_distributions()['assets_pack'])
