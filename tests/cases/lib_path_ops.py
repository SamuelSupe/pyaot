from pathlib import Path
import os, shutil
root = Path('tree')
folder = root/'sub'
folder.mkdir(parents=True)
(root/'.hidden').touch()
log = folder/'sample.txt'
print(log.write_text('测试\n世界',encoding='gb18030',newline='\r\n'))
copy = log.copy(root/'copy.txt')
dest = (root/'out')
dest.mkdir()
moved = copy.move_into(dest)
print(moved.read_text(encoding='gb18030'),copy.exists(),moved.stat().st_size,log.samefile(log))
print([x.name for x in sorted(root.iterdir())])
print(sorted(p.as_posix() for p in root.glob('**/*.[Tt][Xx]t')))
print(sorted(p.name for p in root.rglob('*.TXT',case_sensitive=False)))
print([(p.as_posix(),sorted(d),sorted(f)) for p,d,f in sorted(root.walk())])
print(sorted((p.name,p.info.is_dir(),p.info.is_file(),p.info.exists()) for p in root.iterdir()))
print(log.resolve().name, log.absolute().is_absolute())
link=root/'alias'
link.symlink_to('sub',target_is_directory=True)
print(link.is_symlink(),link.is_dir(follow_symlinks=False),link.readlink(),link.resolve().name)
hard=root/'link'
hard.hardlink_to(log)
print(log.samefile(hard),log.stat().st_nlink)
hard.unlink()
link.unlink()
shutil.rmtree(root)
print(root.exists())

