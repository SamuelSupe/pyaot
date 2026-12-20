import os
import tempfile

def position(fd):
    return os.lseek(fd, 0, os.SEEK_CUR)

with tempfile.TemporaryDirectory() as parent:
    src = os.open(parent + "/src", os.O_CREAT | os.O_RDWR)
    dst = os.open(parent + "/dst", os.O_CREAT | os.O_RDWR)
    read_fd, write_fd = os.pipe2(0)
    mem = os.memfd_create("transfer")
    try:
        os.write(src, b"0123456789")
        print(os.copy_file_range(src, dst, 4, 1, 2))
        print(os.pread(dst, 6, 0), position(src), position(dst))
        print(os.sendfile(mem, src, 2, 5), position(src), position(mem))
        print(os.splice(mem, write_fd, 4, 1))
        print(os.splice(read_fd, dst, 4))
        print(os.pread(dst, 6, 0), position(mem), position(dst))
        print(os.get_inheritable(mem), os.get_inheritable(write_fd))
    finally:
        for fd in src, dst, read_fd, write_fd, mem:
            os.close(fd)
    cwd = os.open(".", os.O_DIRECTORY)
    fd = os.open(parent, os.O_DIRECTORY)
    try:
        os.fchdir(fd)
        print(sorted(os.listdir(".")), os.path.samefile(parent, "."))
        os.chdir(cwd)
    finally:
        os.close(cwd)
        os.close(fd)
