import codecs
for val in (None,('!',100),(b'!',1),('!',-99),(3,1),('?',None),('?',)):
    codecs.register_error("broken",lambda e:(val))
    for data in ('é!',b'\xffa'):
        try:
            method=data.encode if isinstance(data,str) else data.decode
            print(method('ascii','broken'))
        except Exception as exc:
            print(type(exc).__name__)
def fail(e):
    raise RuntimeError('handler failed')
codecs.register_error("fail",fail)
try: b'\xff'.decode('utf-8','fail')
except RuntimeError as exc: print(exc)
print('ok'.encode('ascii','unknown'),b'ok'.decode('utf8','unknown'))
