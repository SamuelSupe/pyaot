import json
for raw in [r'"\ud800"', r'"\udfff"',r'"\ud800\u0041"', r'"\ud800\udc80"',r'"\udb80\udc00"',r'"\ud800\ud800\udc01"']:
    obj=json.loads(raw)
    print(ascii(obj),json.dumps(obj), ascii(json.dumps(obj,ensure_ascii=False)))
s='\udc80z\ud800\U000f0812'
print(json.dumps(s),json.loads(json.dumps(s))==s)
print(ascii(json.loads(b'"a\xed\xaf\x80b"')))

