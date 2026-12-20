import binascii as b, quopri as q
for raw in (b'', b'Hi', b'\0'*4,b'12345\xff',bytes(range(45))):
    for tick in [True,False]:
        coded = b.b2a_uu(raw,backtick=tick)
        print(coded, b.a2b_uu(coded)==raw)
for raw in (b''.join([bytes(range(256)),b'zzz']),b'hello',b''):
    print(b.crc32(raw),b.crc32(raw[2:],b.crc32(raw[:2])),b.crc_hqx(raw,0xffff))
for raw in [b'.\r\nabc\t \r\n', b'space=_\x01\x00 a\tbc\n', '雪和阳光'.encode(), b'='*51, b'a'*77]:
    for header in [False,True]:
        encoded = q.encodestring(raw,quotetabs=True,header=header)
        print(encoded,q.decodestring(encoded,header=header)==raw)
print(b.a2b_qp(b'first=20line=\r\nlast=3d'))
