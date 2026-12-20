import json

for raw in ('"\\u+123"', '"\\u 200"', '"\\u00z0"', '["abc\\', '{"a": 1,}', '[01]'):
    try:
        print(json.loads(raw))
    except json.JSONDecodeError as e:
        print(e.msg, e.pos, e.lineno, e.colno, e.doc == raw)

class Custom(json.JSONEncoder):
    def default(self, obj):
        if isinstance(obj, range):
            return list(obj)
        return super().default(obj)

obj = {'one': ['你好', range(3)], 'two': {'x': -1.5, 'y': False}}
encoded = json.dumps(obj, cls=Custom, ensure_ascii=False, indent=2, sort_keys=True)
print(encoded)
print(json.loads(encoded, object_pairs_hook=tuple, parse_float=str))
for check in ([], {}):
    if isinstance(check, list):
        check.append(check)
    else:
        check["self"] = check
    try:
        json.dumps(check)
    except ValueError as e:
        print(type(e).__name__, str(e))
