from pathlib import Path, PurePath, PurePosixPath, PureWindowsPath, PosixPath, WindowsPath, UnsupportedOperation
import os
for p in [PurePath(),PurePath('./a//b/../foo.bar.txt'),PurePosixPath('//host/x/file.'),PureWindowsPath(r'C:\users\Zhang\..\.rc'),PureWindowsPath(r'\\server\share\dir\x.tar.gz')]:
    print(p,repr(p),p.drive,p.root,p.parts,p.suffix,p.suffixes,p.stem,p.is_absolute(),p.as_posix())
    print(list(p.parents),p.match('*.txt'),p.full_match('**/*'),p.match('**/z',case_sensitive=False))
    print(p.joinpath('docs','notes').with_suffix('.md'))
print(PureWindowsPath('a/TEST')==PureWindowsPath('A/test'))
print(PurePath('a/b').relative_to('a'),PurePath('a/b/c').relative_to('a/z',walk_up=True))
print(PurePath('a/b').is_relative_to('z'),PurePath('a/foo.tar.gz').with_stem('test'))
print(Path('/a b/🐱').as_uri(),Path.from_uri('file:///a%20b/%E4%B8%AD'))
class Local(PosixPath):
    def __init__(self,*args,root): super().__init__(*args); self.base = root
    def with_segments(self,*args): return type(self)(*args,root=self.base)
p=Local('d',root=5)/'x'
print(p.parent.base,p,isinstance(p,os.PathLike),isinstance(p,PurePath),bytes(p))
try: WindowsPath('c:/')
except UnsupportedOperation as e: print(type(e).__name__)

