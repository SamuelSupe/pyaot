import zlib
d = zlib.decompressobj()
stream = zlib.compress(b'A' * 40) + b'TRAILER'
print(d.decompress(stream, 20), bool(d.unconsumed_tail), d.eof)
print(d.decompress(d.unconsumed_tail, 20), d.unconsumed_tail, d.unused_data, d.eof)
print(d.decompress(b'next'), d.unconsumed_tail, d.unused_data, d.flush())
