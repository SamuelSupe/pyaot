import codecs, stringprep
from encodings import idna
print(codecs.lookup("idna").name, idna.nameprep("BÜßER"), idna.ToUnicode(b"xn--9ca"))
print(stringprep.map_table_b2("ß"), stringprep.in_table_a1("😀"),stringprep.in_table_a1("a"))
enc=codecs.getincrementalencoder("idna")()
print(enc.encode("bü"),enc.encode("cher.de"),enc.encode(".",True))
dec=codecs.getincrementaldecoder("idna")()
print(dec.decode(b"xn--bcher-"),dec.decode(b"kva.de"),dec.decode(b".",True))

