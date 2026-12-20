import codecs

samples = {
    'iso2022_jp': '日本文字ABC日',
    'iso2022_jp_1': '日本文丂ABC',
    'iso2022_jp_2': '中文한글丂ABC',
    'iso2022_jp_3': 'か\u309aお正月ABC',
    'iso2022_jp_2004': 'か\u309a日本𠮟',
    'iso2022_jp_ext': 'ﾊﾝｶｸ日本',
    'iso2022_kr': '한글 123 가나다',
    'hz': '汉字~新闻\n汉语',
    'big5hkscs': 'Ê\u0304中文ê\u030c',
    'euc_jis_2004': 'か\u309aÆ日本𠮟',
    'shift_jisx0213': 'か\u309a日本語',
    'euc_jisx0213': 'æ\u0300日本',
    'shift_jis_2004': 'æ\u0300日本𠮟',
    'johab': '한글 뷁 한자',
}
for name, text in samples.items():
    info = codecs.lookup(name)
    wire = text.encode(name)
    encoder = info.incrementalencoder()
    output = []
    states = []
    for ch in text:
        encoder.setstate(encoder.getstate())
        output.append(encoder.encode(ch))
        states.append(encoder.getstate())
    output.append(encoder.encode('', True))
    print(name, wire.hex(), output, states, b''.join(output) == wire)
    for i in range(len(wire)+1):
        decoder = info.incrementaldecoder()
        part = decoder.decode(wire[:i])
        resumed = info.incrementaldecoder()
        resumed.setstate(decoder.getstate())
        assert part + resumed.decode(wire[i:], True) == wire.decode(name)
    print(wire.decode(name))
print('\u9b1d'.encode('iso2022_jp_3').hex(), hex(ord(b'\x1b$(P};'.decode('iso2022_jp_3'))))
