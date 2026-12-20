import io, os, codecs

for name, a, b in [('hz','中文','报表'), ('iso2022_kr', '글자','한국'),
                    ('iso2022_jp', 'あい','えお'), ('big5hkscs','Ê','\u0304'),
                    ('euc_jis_2004','か','\u309a'), ('johab','한글','한자')]:
    with open('part.dat','w',encoding=name,newline='') as f:
        print(name, f.write(a))
        f.flush()
        with open('part.dat','rb') as data:
            print(data.read().hex())
        try:
            f.write('a\U0001f620')
        except UnicodeEncodeError as e:
            print(e.encoding,e.start,e.end)
        f.write(b)
        f.write('\r\n')
        f.write(a+b)
    with open('part.dat','rb') as f:
        wire = f.read()
    print(wire.hex())
    with open('part.dat',encoding=name) as reader:
        print(reader.read(1),repr(reader.readline()),reader.read(1),reader.read())
        reader.seek(0)
        print(reader.readlines())
    out = io.BytesIO()
    w = codecs.getwriter(name)(out)
    w.write(a)
    w.writelines([b, '\n', a+b])
    w.reset()
    r = codecs.getreader(name)(io.BytesIO(out.getvalue()))
    print(out.getvalue().hex(),list(r))
    os.remove('part.dat')
