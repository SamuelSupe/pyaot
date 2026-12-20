import lzma as l
data = bytes(range(256))*1234
for fil in [{'id':l.FILTER_LZMA1, 'dict_size':1<<20, 'pb':1}, {'id':l.FILTER_LZMA2, 'dict_size':1<<19}, {'id':l.FILTER_DELTA, 'dist':42}, {'id':l.FILTER_X86, 'start_offset':1024}]:
    props = l._encode_filter_properties(fil)
    decoded = l._decode_filter_properties(fil['id'], props)
    print(props.hex(), sorted(decoded.items()))
for form, filters in [(l.FORMAT_XZ, None), (l.FORMAT_ALONE, None), (l.FORMAT_RAW,[{'id':l.FILTER_DELTA,'dist':2}, {'id':l.FILTER_LZMA2,'dict_size':1<<18}]), (l.FORMAT_RAW,[{'id':l.FILTER_X86}, {'id':l.FILTER_LZMA1,'preset':3}])]:
    c = l.LZMACompressor(form, filters=filters)
    stream = c.compress(data[:99999])+c.compress(data[99999:])+c.flush()
    d = l.LZMADecompressor(form, filters=filters)
    print(form,d.decompress(stream) == data, d.eof, d.check)
try: l.decompress(l.compress(data), memlimit=32)
except l.LZMAError as e: print(e)
for bad in [b'uncompressed',b'\xfd7zXZ\x00']:
    try: l.decompress(bad)
    except Exception as e: print(type(e).__name__)
print([n for n in range(17) if l.is_check_supported(n)])

