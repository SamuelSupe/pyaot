import idna
for s in ['例子.测试','bücher.de','mañana.com','παράδειγμα.gr','उदाहरण.भारत','café.fr']:
    b=idna.encode(s)
    print(b,idna.decode(b)==s)
print(idna.encode('BÜCHER.de',uts46=True))
for value in ['bad..name','-a.net','www.☃.net','hello_world.eu']:
    try: print(idna.encode(value))
    except idna.IDNAError as exc: print(type(exc).__name__)
