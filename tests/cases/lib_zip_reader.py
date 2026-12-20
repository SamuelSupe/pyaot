import zipimport
import zipfile
import pkgutil
import os

archive = 'sources.zip'
with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as z:
    z.writestr('config/__init__.py', 'title = "张三"\n')
    z.writestr('config/banner.txt', '你好')
    z.writestr('config/colors.py', 'BLUE = 3\n')
    z.writestr('extra.py', 'print(1)\n')

loader = zipimport.zipimporter(archive)
print(loader.is_package('config'), loader.is_package('extra'))
print(loader.get_source('config').strip())
print(loader.get_data(os.path.join(archive, 'config/banner.txt')).decode())
reader = loader.get_resource_reader('config')
print(reader.open_resource('banner.txt').read().decode())
print([(m.name,m.ispkg) for m in pkgutil.iter_modules([archive])])
sub = os.path.join(archive, 'config')
print([(m.name,m.ispkg) for m in pkgutil.iter_modules([sub], prefix='config.')])
loader.invalidate_caches()
print(loader.get_filename('extra'))
try:
    loader.get_data('missing')
except OSError:
    print('missing resource')
os.unlink(archive)
