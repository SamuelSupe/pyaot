import zlib as z
s = 'AOT, 中文\n'.encode()*137
for bits, hx in [(15,'78da73f40fd15178b263edb369ed5c8ea3ec51f6287b943dca1e65d3800d0010b2f4d5'),
                 (-15,'73f40fd15178b263edb369ed5c8ea3ec51f6287b943dca1e65d3800d00'),
                 (31,'1f8b080000000000020373f40fd15178b263edb369ed5c8ea3ec51f6287b943dca1e65d3800d00f2c1b0056c060000')]:
    raw = bytes.fromhex(hx)
    print(bits,z.decompress(raw,bits)==s)
    if bits > 0:
        print(z.decompress(raw,47)==s)
    d=z.decompressobj(bits)
    part=d.decompress(raw+b'after',max_length=23)
    print(part,d.eof,len(d.unconsumed_tail)>0)
    print(part+d.decompress(d.unconsumed_tail)+d.flush()==s,d.eof,d.unused_data)
for seed in [0,1,2**32-1]:
    print(z.crc32(s,seed),z.adler32(s,seed))
for check,combine in [(z.crc32,z.crc32_combine),(z.adler32,z.adler32_combine)]:
    print(check(s)==combine(check(s[:26]),check(s[26:]),len(s)-26))
    try: combine(1,2,-1)
    except ValueError: print("negative")
for bits in (15,-15,31):
    for level in [-1,0,1,6,9]:
        for raw in (b'',b'a',s*80):
            assert z.decompress(z.compress(raw,level,bits),bits)==raw
    print('roundtrip',bits)
for raw in (b'',b'not zlib',z.compress(s)[:-1],z.compress(s)[:-2]+b'xx'):
    try: z.decompress(raw)
    except z.error as exc: print(type(exc).__name__)
try: z.compress(b't',10)
except z.error: print('level')
try: z.decompressobj(3)
except ValueError: print('invalid header')
