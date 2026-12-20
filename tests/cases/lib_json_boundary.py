import json
class Bad:
    pass
for obj in [[float('nan')],{(1,2): 12},Bad(),[Bad()]]:
    try: json.dumps(obj,allow_nan=False)
    except Exception as e: print(type(e).__name__,str(e),getattr(e,"__notes__",None))
for bad in ['\ufeff[]','[1,]','[1e]','["x"\n', '{ "a" 1 }', '{"a":true,}', '"\x00"',' [,,]', '-.', '[] {}', '1.', '"\\u123"','"\\', '["😀", \n "中文",\n  ]']:
    try: json.loads(bad)
    except json.JSONDecodeError as e: print(str(e), e.args)
try: json.loads(b'"\xff"')
except Exception as ex: print(type(ex).__name__,str(ex))
for start in [-1,3,0]:
    try: print(json.JSONDecoder().raw_decode(' 0',start))
    except Exception as ex: print(type(ex).__name__,str(ex))

