import codecs
for codec in ['utf-8','utf-8-sig','utf-16','utf-16-le','utf-16-be','utf-32','utf-32-be','unicode-escape','raw-unicode-escape']:
    s = 'a\udcffz\ud800e\udefd\U000f0012é中文😀'
    encoded = s.encode(codec,'surrogatepass')
    print(codec, encoded.decode(codec,'surrogatepass') == s)
    try: print(len(s.encode(codec)))
    except UnicodeEncodeError as ex:print(ex.encoding,ex.start,ex.end,ex.reason)
for codec in ['utf-8','ascii','latin-1','cp1252']:
    payload=bytes(range(256))
    text=payload.decode(codec,'surrogateescape')
    print(len(text),text.encode(codec,'surrogateescape')==payload,ascii(text[127:132]))
for errors in ['strict','ignore','replace','backslashreplace','namereplace','xmlcharrefreplace']:
    try:print(('\ud800中\udc80').encode('utf-8',errors))
    except UnicodeEncodeError as e:print(str(e))
for codec, data in [('utf-8',b'\xed\xa0\x81'),('utf-16-le',b'\x00\xd8'),('utf-16-le',b'\x00\xd8A\x00'),('utf-16-le',b'\xfe\xdc'),('utf-32-le',b'\x81\xdc\0\0')]:
    try:print(data.decode(codec))
    except UnicodeError as e:print(e.encoding,e.start,e.end,e.reason)

