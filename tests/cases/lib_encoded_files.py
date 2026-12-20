for codec,s in [('utf-8-sig','😀文'),('utf-16','😀文'),('utf-16-be','😀文'),('utf-32','😀文'),('utf-32-be','😀文'),('cp437','Üç'),('gbk','你好'),('gb18030','😊国'),('shift_jis','漢字'),('euc_kr','한뷁'),('cp037','AZ')]:
    fn='text.data'
    with open(fn,'w',encoding=codec,newline='\r\n') as f:
        print(codec,f.write(s),f.write('\n'+s),f.write('\r1'))
    with open(fn,'a',encoding=codec) as f:
        f.write('2')
    with open(fn,'rb') as f:
        print(f.read().hex())
    with open(fn,encoding=codec) as f:
        print(repr(f.read(0)),f.read(1),repr(f.readline()),repr(f.readline()),f.read())
        f.seek(0)
        print(list(f))
    with open(fn,encoding=codec,newline='') as f:
        print(repr(f.readline()),repr(f.read(2)),repr(f.read()))
with open('text.data','wb') as f:
    f.write(b'\xfe\xff'+'abc🦀'.encode('utf-16-be'))
with open('text.data',encoding='utf-16') as f:
    print(f.read(1),f.read())

