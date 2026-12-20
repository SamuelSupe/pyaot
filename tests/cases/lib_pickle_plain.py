import pickle, pickletools, io
for protocol in range(pickle.HIGHEST_PROTOCOL+1):
    shared=[None,True,False,1,-15,10**60,3.5,2+3j,"a\nｚ中🙂",b"\x00\xff",bytearray(b"xx")]
    data={"a":shared,"b":shared,"c":(11,12), "d":frozenset((1,3)), "e":{4,9}}
    out=io.BytesIO()
    pickle.dump(data,out,protocol=protocol)
    out.seek(0)
    decoded=pickle.load(out)
    print(protocol,decoded==data,decoded['a'] is decoded['b'],out.tell()==len(out.getvalue()))
x=[]
x.append(x)
for proto in [0,2,3,4,5]:
    y=pickle.loads(pickle.dumps(x,proto))
    print(y[0] is y)
ops=[op.name for op,arg,pos in pickletools.genops(pickle.dumps([1,2,3],protocol=4))]
print(ops)
print(pickle.loads(pickletools.optimize(pickle.dumps(["a","a",1]))))

