from importlib import resources as r
import assets_pack
import pkgutil
import os
from pathlib import Path
physical = Path(assets_pack.__file__).parent / 'locale'
print(physical.is_dir(), sorted(x.name for x in physical.iterdir()))
print((physical/'zh.txt').read_text(encoding='utf-8').strip(),(physical/'en.txt').stat().st_size)
print((physical/'zh.txt').samefile(physical/'en.txt'),(physical/'zh.txt').samefile(physical/'zh.txt'))
import json
dir = r.files(assets_pack)/'locale'
print(assets_pack.title(),dir.name,dir.is_dir(),dir.is_file())
print(sorted(x.name for x in dir.iterdir()))
print(r.read_text('assets_pack','locale/en.txt').strip())
print(r.is_resource(assets_pack,'locale'),r.is_resource('assets_pack','locale/zh.txt'))
print(r.is_resource(assets_pack,'missing'))
print(pkgutil.get_data('assets_pack','locale/zh.txt').decode().strip())
with r.open_binary(assets_pack,'map.json') as f:
    print(json.load(f))
with r.as_file(dir) as out:
    print(out.name,(out/'en.txt').read_text().strip(), sorted(p.name for p in out.iterdir()))
with r.path(assets_pack,'locale','zh.txt') as out:
    print(out.name,out.read_bytes().decode().strip())
try: (dir/'unavailable').read_bytes()
except FileNotFoundError: print('missing')
print([(m.name,m.ispkg) for m in pkgutil.walk_packages(assets_pack.__path__,'assets_pack.')])
print(pkgutil.resolve_name('assets_pack.formats.csv:LABEL'))
print(pkgutil.resolve_name('assets_pack.reader.get_content')('map.json').strip())

