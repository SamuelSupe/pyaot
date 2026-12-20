from compression import zstd as z
sample = b'http://example.org/v1/object/id=1234' * 5000
opts = {z.CompressionParameter.checksum_flag:1, z.CompressionParameter.compression_level:4}
c = z.ZstdCompressor(options=opts)
c.set_pledged_input_size(len(sample))
frame = c.compress(sample[:70000])+c.flush(c.FLUSH_BLOCK)+c.compress(sample[70000:])+c.flush()
info = z.get_frame_info(frame)
print(info.decompressed_size, info.dictionary_id, z.get_frame_size(frame+b'hi') == len(frame), c.last_mode, z.decompress(frame)==sample)
frame2 = c.compress(b'one', c.FLUSH_FRAME) + c.compress(b'two', c.FLUSH_FRAME)
print(z.decompress(frame2))
raw = z.ZstdDict(sample[:560],is_raw=True)
print(raw, raw.dict_id, len(raw))
for d in (raw, raw.as_prefix, raw.as_undigested_dict, raw.as_digested_dict):
    frame = z.compress(sample, zstd_dict=d)
    print(z.decompress(frame,zstd_dict=d)==sample)
samples = [b'status 200, object-number='+str(n).encode()+bytes(range(64)) for n in range(200)]
d = z.train_dict(samples, 1024)
frame = z.compress(sample,zstd_dict=d)
print(d.dict_id != 0, z.get_frame_info(frame).dictionary_id==d.dict_id, z.decompress(frame,zstd_dict=d)==sample)
d2 = z.finalize_dict(raw,samples,1024,2)
print(d2.dict_id>0, z.decompress(z.compress(sample,zstd_dict=d2),zstd_dict=d2)==sample)
for fn, args in [(z.decompress,(b'abc',)), (z.get_frame_size,(b'',)),(z.compress, (b'x',999)), (z.ZstdCompressor,(3,{}))]:
    try: fn(*args)
    except Exception as e: print(type(e).__name__)

