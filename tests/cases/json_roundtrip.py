import json
from io import StringIO
value = {'中': [1, -3, 1.0e-9, None, True, False, 2**90], 's': 'ok🚀\n\t"\\'}
print(json.dumps(value, sort_keys=True))
print(json.dumps(value, ensure_ascii=False, indent=2))
print(json.loads(json.dumps(value)) == value)
print(json.loads('{"a":1,"a":2}', object_pairs_hook=list))
print(json.loads(b'[123,1.25]', parse_int=str, parse_float=str))
print(json.dumps([float('nan'), float('inf'), -float('inf')]))
print(json.dumps({False: 1, None: 3}, separators=(',', ':')))
print(json.dumps({(1,): 2, 'kept': 7}, skipkeys=True))
stream = StringIO()
json.dump(value, stream, ensure_ascii=False)
stream.seek(0)
print(json.load(stream) == value)
for bad in ['{"x":}', '{bad}', '{"名": \n }', '[1,]', '{"bad": 1,}', 'true x', '"oops', '']:
    try:
        json.loads(bad)
    except json.JSONDecodeError as exc:
        print(exc.msg, exc.pos, exc.lineno, exc.colno)
a = []
a.append(a)
try:
    json.dumps(a)
except ValueError:
    print('cycle')
