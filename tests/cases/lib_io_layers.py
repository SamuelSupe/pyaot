import io
for buffer in (io.StringIO(),io.BytesIO()):
    print(isinstance(buffer,io.IOBase),isinstance(buffer,io.TextIOBase),isinstance(buffer,io.BufferedIOBase))
print(io.text_encoding(None))
f=io.BytesIO()
w=io.TextIOWrapper(f,encoding='utf-8',newline='\r\n',write_through=True)
print(w.write('第一行\nnext\n'),f.getvalue())
w.seek(0)
print(w.read(2),w.readline(),w.readlines())
print(w.detach() is f, f.closed)
try: w.read()
except ValueError: print('detached')
class Source(io.RawIOBase):
    def __init__(self,b):
        self.data=b
    def readable(self): return True
    def readinto(self,buf):
        n=min(len(self.data),len(buf),2)
        buf[:n]=self.data[:n]
        self.data=self.data[n:]
        return n
s=Source(b'abc\ndef')
with io.BufferedReader(s,buffer_size=4) as r:
    print(r.readline(),r.read(1),r.read())
print(s.closed)
raw=io.BytesIO(b'a\r\nb\rc\n')
wrapper=io.TextIOWrapper(raw,encoding='utf8',newline=None)
print(wrapper.read(),wrapper.newlines)
