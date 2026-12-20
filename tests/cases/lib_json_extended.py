import json, io
from decimal import Decimal
class Vector:
    def __init__(self,x,y): self.xy=(x,y)
class CustomEncoder(json.JSONEncoder):
    def default(self, obj):
        if isinstance(obj, Vector): return {"vec":obj.xy}
        return super().default(obj)
class CustomDecoder(json.JSONDecoder):
    def __init__(self, *, label, **kwargs):
        super().__init__(**kwargs)
        self.label=label
    def decode(self, s):
        return self.label,super().decode(s)

data=[Vector(2,-1), {"名": "湖🌙", "ok":True}]
s=json.dumps(data,cls=CustomEncoder,sort_keys=True,ensure_ascii=False)
print(s)
print(json.loads(s,cls=CustomDecoder,label="value",array_hook=tuple,object_pairs_hook=frozendict))
pieces=list(CustomEncoder(ensure_ascii=False,sort_keys=True).iterencode(data))
print("".join(pieces)==s,len(pieces))
class Sink:
    def __init__(self): self.data=[]
    def write(self, text): self.data.append(text)
sink=Sink()
json.dump(data,sink,cls=CustomEncoder,sort_keys=True,ensure_ascii=False)
print(sink.data==pieces)
print(json.load(io.StringIO('[1,2.60,NaN]'),parse_float=Decimal,parse_constant=str,array_hook=tuple))
print(json.loads('{"a":[],"a":[{}]}',object_hook=lambda kv:sorted(kv.items()),array_hook=tuple))
print(json.JSONDecoder().raw_decode('x {"汉": "🌙"}   end',2))
print(json.JSONDecoder().raw_decode('1e+'))
print(json.loads('"line\nbreak"',strict=False))
for bad in [' x', 'true\t0', '["🍊",}', '"\\s"', '"\\u0G45"', '"🍕\t"', '[x]', '{"x":3,}', '\ufeff{}']:
    try:json.loads(bad)
    except json.JSONDecodeError as error:
        print(error.msg, error.pos, error.lineno, error.colno,error.doc==bad,type(error) is json.decoder.JSONDecodeError)

