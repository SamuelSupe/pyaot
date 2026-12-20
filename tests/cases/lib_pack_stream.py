import bz2, lzma, compression.zstd as z
src = b'PyAOT! ' * 50
for m, typ, packed in [
    (bz2, bz2.BZ2Decompressor, '425a68393141592653591274964000007c968060002000c4000020200020a54340860348ba8bc8b11622ea2f22f8bb9229c2848093a4b200'),
    (lzma, lzma.LZMADecompressor, 'fd377a585a000004e6d6b4460200210116000000742fe5a3e0015d000f5d00281e4424f921dbe00ee8c4890c800000006d0ac6e5964c6a5100012bde020000009b28f232b1c467fb020000000004595a'),
    (z, z.ZstdDecompressor, '28b52ffd605e00750000385079414f542120010054528b11'),
]:
    frame = bytes.fromhex(packed)
    assert m.decompress(frame) == src
    assert m.decompress(frame + m.compress(b'next')) == src + b'next'
    for size in [0, 1, 35, 349, 350, 512]:
        d = typ()
        b = d.decompress(frame + b'tail', max_length=size)
        state = (len(b), d.eof, d.needs_input, getattr(d, 'check', None))
        while not d.eof:
            assert not d.needs_input
            b += d.decompress(b'', 107)
        assert b == src
        print(m.__name__, state, d.unused_data)
        try: d.decompress(b'')
        except EOFError: pass
        else: raise AssertionError
    slow = typ()
    buf = b''.join(slow.decompress(frame[i:i+1]) for i in range(len(frame)))
    print(slow.eof, buf == src)

