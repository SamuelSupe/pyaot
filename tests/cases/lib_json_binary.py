import json
import io
text='{"a":["汉🌏🌎",0.25,null,true]}'
for enc in ["utf-8","utf-8-sig","utf-16","utf-16-le","utf-16-be","utf-32","utf-32-le","utf-32-be"]:
    blob=text.encode(enc)
    print(enc,json.detect_encoding(blob),json.loads(blob),json.load(io.BytesIO(blob))==json.loads(bytearray(blob)))
for value in [None,4,"hi"]:
    try: json.loads(value)
    except Exception as ex: print(type(ex).__name__,str(ex))
print(json.decoder.scanstring('"A\\uD83D\\uDE80"!',1))
print(json.encoder.encode_basestring('🚀\n"'), json.encoder.encode_basestring_ascii('🚀\n"'))

