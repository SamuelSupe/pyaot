import bz2, lzma, compression.zstd as z
d = bz2.BZ2Decompressor()
for payload in [b'not a stream',b'more']:
    try: d.decompress(payload)
    except Exception as e: print(type(e).__name__, d.needs_input, d.eof)
for spec in [{'id': lzma.FILTER_ARM}, {'id': lzma.FILTER_X86, 'start_offset': 512}]:
    print(lzma._decode_filter_properties(spec['id'], lzma._encode_filter_properties(spec)))
for size in [-1, 10, 2**1000]:
    try: lzma.compress(b'abc',preset=size)
    except Exception as e: print(type(e).__name__)
for d in [z.ZstdCompressor,z.ZstdDecompressor]:
    for options in [{12345: 1},{100:2**65}]:
        try: d(options=options)
        except Exception as e: print(type(e).__name__)

