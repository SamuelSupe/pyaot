import plistlib, datetime
obj={'a':[1,2,3,1.25,True,False,b'\x01\x80',datetime.datetime(2024,1,2,3,4,5)], 'title':'héllo 中文 🐍'}
for fmt in [plistlib.FMT_XML,plistlib.FMT_BINARY]:
    data=plistlib.dumps(obj,fmt=fmt,sort_keys=False)
    print(data[:8],plistlib.loads(data)==obj, list(plistlib.loads(data)))
binary=plistlib.dumps({'uid':plistlib.UID(129)},fmt=plistlib.FMT_BINARY)
print(plistlib.loads(binary)['uid'])

