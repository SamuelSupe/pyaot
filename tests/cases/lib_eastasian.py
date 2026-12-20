import codecs
for codec,s in [('gbk','中文 简体 ·—―'),('gb18030','Hello，中文 A😀€・\U0010ffff'),('gb2312','天津・中国'),
                 ('big5','臺灣漢字'),('cp950','中文€'),('shift_jis','日本語カタカナｶﾞ'),
                 ('cp932','～\ue021髙﨑'),('euc_jp','漢字と半角ｶ'),('cp949','한글 뷁 예시'),('euc_kr','안녕하세요 뷁')]:
    b=s.encode(codec)
    d=codecs.getincrementaldecoder(codec)()
    decoded=''.join(d.decode(bytes([x])) for x in b)+d.decode(b'',True)
    print(codec,b.hex(),b.decode(codec)==s,decoded==s,d.getstate())
    for raw in [b'\x81',b'\xb0\x7f',b'\x810\x82',b'\x81 a\xff']:
        try: print(raw.decode(codec))
        except UnicodeDecodeError as e:
            print(e.encoding,e.start,e.end,e.reason,raw.decode(codec,'replace'),raw.decode(codec,'backslashreplace'))

