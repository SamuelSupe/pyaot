import errno
import grp
import os
import pwd
import shutil
import tempfile
import pickle
from pathlib import Path

print(pwd.getpwuid(os.getuid()).pw_uid == os.getuid(), grp.getgrgid(os.getgid()).gr_gid == os.getgid())
print(os.getresuid()[:2] == (os.getuid(), os.geteuid()), os.getresgid()[:2] == (os.getgid(), os.getegid()))
print(len(os.getloadavg()), all(isinstance(g, int) for g in os.getgroups()))
print(os.sysconf('SC_PAGESIZE') == os.sysconf(os.sysconf_names['SC_PAGE_SIZE']), '/' in os.confstr('CS_PATH'))
s = os.stat_result(tuple(range(10)))
print(s, s.st_ctime_ns, s.st_atime)
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / 'info'
    p.write_text('example')
    with p.open('rb') as f:
        fd = f.fileno()
        print(os.pathconf(p, 'PC_NAME_MAX') == os.fpathconf(fd, 'PC_NAME_MAX') == os.pathconf(fd, 'PC_NAME_MAX'))
        for call, args in [(os.fpathconf, (None, 'PC_NAME_MAX')), (os.sysconf, ('unknown',))]:
            try:
                call(*args)
            except (TypeError, ValueError) as e:
                print(type(e).__name__)
        os.fchown(fd, -1, -1)
        st = os.fstat(fd)
        other = pickle.loads(pickle.dumps(st))
        print(other == st, other.st_size, other.st_mtime_ns == st.st_mtime_ns)
        key = 'user.pyaot'
        os.setxattr(fd, key, b'', os.XATTR_CREATE)
        print(os.getxattr(p, key), key in os.listxattr(fd))
        value = b"a\0b" * 350
        os.setxattr(p, key.encode(), memoryview(value), os.XATTR_REPLACE)
        print(os.getxattr(fd, key) == value)
        dest = shutil.copy2(p, Path(tmp) / 'other')
        print(os.getxattr(dest, key) == value)
        link = Path(tmp) / 'link'
        link.symlink_to(p)
        print(key in os.listxattr(link), key in os.listxattr(link, follow_symlinks=False))
        os.removexattr(fd, key)
        try:
            os.getxattr(p, key)
        except OSError as e:
            print(e.errno == errno.ENODATA, e.filename == str(p))
