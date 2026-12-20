import zlib as z
raw = bytes(range(256))*567
for strategy in (z.Z_DEFAULT_STRATEGY,z.Z_FILTERED,z.Z_HUFFMAN_ONLY,z.Z_RLE,z.Z_FIXED):
    c=z.compressobj(level=7,wbits=15,strategy=strategy)
    prefix=c.compress(raw[:19])+c.flush(z.Z_SYNC_FLUSH)
    b=c.copy()
    left=prefix+c.compress(raw[19:])+c.flush()
    right=prefix+b.compress(b'branch')+b.flush()
    d=z.decompressobj()
    out=d.decompress(prefix)
    t=d.copy()
    print(strategy,out==raw[:19],t.decompress(right[len(prefix):])==b'branch', t.eof)
    while not d.eof:
        data = left[len(prefix):] if len(out)==19 else d.unconsumed_tail
        block = d.decompress(data, 1997)
        assert block or d.eof
        out += block
    print(out==raw,d.eof,d.unused_data,d.unconsumed_tail)
    try: c.compress(b'hello')
    except z.error: print('closed')
for bits, hx in [(15,'78bb0aff02a4cb8050895c50461217003da6061e'),(-15,'cb8050895c5046121700')]:
    d=z.decompressobj(bits,zdict=b'header:')
    print(d.decompress(bytes.fromhex(hx)), d.eof)
    c=z.compressobj(wbits=bits,zdict=b'header:')
    packed=c.compress(b'header:key1\nheader:key2\n')+c.flush()
    print(z.decompressobj(bits,zdict=b'header:').decompress(packed))
d=z.decompressobj().copy()
print(d.decompress(z.compress(b'payload')+b'extra'),d.unused_data,d.decompress(b'more'),d.unused_data)
