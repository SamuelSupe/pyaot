import re,io,codecs,os
body='\ud800a\udf01\U000f0801中'
print([ascii(x) for x in re.findall(r'[\ud800-\udfff]',body)])
print([ascii(x) for x in re.findall('[\ud800-\udfff]',body)])
print(body.encode('punycode').decode('punycode')==body)
data=body.encode('utf-8','surrogatepass')
dec=codecs.getincrementaldecoder('utf-8')('surrogatepass')
s=''.join(dec.decode(bytes([x])) for x in data)+dec.decode(b'',True)
print(s==body)
with open('io','w',encoding='utf-8',errors='surrogatepass') as f:
    print(f.write(body),f.tell())
with open('io','r',encoding='utf-8',errors='surrogatepass') as f:
    print([ascii(f.read(1)) for _ in range(len(body)+1)])
print('private',ord('\U000f0000'), ord('󰀀'), len('󰀀'),ascii('󰀀'))
print(ascii(b'\xed\xb3\xbf'.decode('utf-8','surrogateescape')))

