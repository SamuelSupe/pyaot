from xmlrpc.client import dumps, loads, Binary, Fault, DateTime
data=({'a': [1,2,3], 'ok':True, 'b':Binary(b'\x00\xfe'), 'name':'中文', 'nil':None},)
wire=dumps(data,methodname='ping',allow_none=True)
args, method=loads(wire,use_builtin_types=True)
print(method,args)
print(loads(dumps((DateTime('20241210T11:22:33'),)))[0][0].value)
try:loads(dumps(Fault(17,"bad request")))
except Fault as e:print(e.faultCode,e.faultString)

