import os
import pickle
import tempfile
from pathlib import Path

with tempfile.TemporaryDirectory() as td:
    root = Path(td)
    sub = root / "folder"
    sub.mkdir()
    file = sub / "file"
    file.write_bytes(b"payload")
    (root / 'other').symlink_to(sub)
    for path, dirs, files, base in os.fwalk(root):
        print(os.path.relpath(path, root), sorted(dirs), sorted(files), sorted(os.listdir(base)))
        if files:
            x = os.statx(files[0], os.STATX_BASIC_STATS, dir_fd=base)
            st = os.stat(files[0], dir_fd=base)
            print(x.stx_size, x.stx_mode == st.st_mode, x.stx_mtime_ns == st.st_mtime_ns)
            print(os.makedev(x.stx_dev_major, x.stx_dev_minor) == st.st_dev)
    try:
        os.fstat(base)
    except OSError:
        print("closed")
    with os.scandir(sub) as it:
        entry = next(it)
    file.unlink()
    print(entry.inode() > 0, entry.is_dir())
    name = os.fsencode(file)
    try:
        os.stat(name)
    except FileNotFoundError as error:
        print(error.filename is name)
print(len(os.times()), os.process_cpu_count() == len(os.sched_getaffinity(0)))
p = os.sched_getparam(0)
print(pickle.loads(pickle.dumps(p)) == p)
with os.popen("printf 'native pipe'") as pipe:
    print(pipe.read())
