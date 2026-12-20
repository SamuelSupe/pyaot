import os,stat,errno
import os.path as p
import posixpath
from pathlib import Path
print(p is posixpath,p.join(b'a',b'b'),p.splitroot('//share/folder'))
print(p.normpath('//a/b/../../c'),p.relpath('aa/b','aa/c/d'),p.commonpath(['foo/one','foo/two']))
os.makedirs('root/sub')
file=Path('root/sub/sample')
file.write_text('测试',encoding='utf-8')
os.chmod(file,0o640)
os.utime(file,ns=(1250000000,5678912000))
s=os.stat(file)
print(len(s),s[6],s.st_size,s.st_mtime_ns,s.st_atime_ns,oct(stat.S_IMODE(s.st_mode)),stat.S_ISREG(s.st_mode))
os.link(file,'root/hard')
os.symlink('sub/sample','root/soft')
print(os.readlink('root/soft'),p.samefile('root/hard','root/soft'),stat.S_ISLNK(os.lstat('root/soft').st_mode))
print(sorted(os.listdir(b'root')))
with os.scandir('root') as items:
    print(sorted((v.name,v.is_file(),v.is_dir(),v.is_symlink(),os.fspath(v)) for v in items))
print([(d,sorted(children),sorted(files)) for d,children,files in os.walk('root')])
fd=os.open('root',os.O_RDONLY|os.O_DIRECTORY)
try:
    print(os.stat('hard',dir_fd=fd).st_ino==s.st_ino)
    os.rename('hard','hard2',src_dir_fd=fd,dst_dir_fd=fd)
    os.unlink('hard2',dir_fd=fd)
    os.unlink('soft',dir_fd=fd)
finally:
    os.close(fd)
try: os.stat('root/gone')
except FileNotFoundError as ex: print(ex.errno == errno.ENOENT, ex.filename)
print(os.access(file,os.R_OK),os.statvfs('root').f_bsize>0)
file.unlink()
os.removedirs("root/sub")
print(p.exists('root'))
