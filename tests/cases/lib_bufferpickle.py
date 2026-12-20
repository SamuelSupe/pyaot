import pickle,struct
back=bytearray(struct.pack('ZfZd',2+3j, 4-1j))
print(struct.unpack('ZfZd', back))
for fmt in ("Zf","Zd"):
    data=bytearray(struct.pack(fmt, 3-2j))
    with memoryview(data).cast(fmt) as m:
        print(m.format,m[0],m.tolist())
        m[0]=-2+7j
    print(struct.unpack(fmt,data))
b=pickle.PickleBuffer(back)
external=[]
raw=pickle.dumps([b],protocol=5,buffer_callback=external.append)
print(len(external),len(raw),pickle.loads(raw,buffers=external)[0] is b)
view=b.raw()
print(view.format,view.nbytes,view.readonly)
b.release()
print(view.tobytes()==back)
view.release()
try: b.raw()
except Exception as e: print(type(e).__name__)

