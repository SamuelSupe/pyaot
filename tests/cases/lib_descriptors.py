import os, errno, stat, io
f=os.open("state",os.O_RDWR|os.O_CREAT|os.O_EXCL,0o600)
print(os.get_inheritable(f),os.write(f,b'abcde'), os.lseek(f,0,os.SEEK_SET))
print(os.pread(f,2,2),os.pwrite(f,b'AB',2),os.lseek(f,0,1))
d=os.dup(f)
buf=bytearray(3)
print(os.readinto(d,buf),buf,os.read(f,5))
os.close(d)
with open(f,'r+b',closefd=False) as stream:
    print(stream.name==f,stream.fileno()==f,stream.seek(0),stream.read())
    stream.truncate(3)
    print(os.fstat(stream.fileno()).st_size,os.stat(f).st_size)
print(os.lseek(f,0,0),os.read(f,10))
with os.fdopen(f,'rb') as stream:
    print(stream.seek(0),stream.read())
for op in [os.fstat, os.close]:
    try: op(f)
    except OSError as ex: print(ex.errno==errno.EBADF)
with open('state','rb') as stream:
    print(stat.S_ISREG(os.fstat(stream.fileno()).st_mode),stream.read())
try: os.fstat(f)
except OSError as e: print('closed')
os.unlink("state")
r,w=os.pipe()
with open(w,"wb",buffering=0) as writer:
    print(writer.seekable(),writer.write(b"pipe"))
with open(r,"rb") as reader:
    print(reader.seekable(), reader.read())
