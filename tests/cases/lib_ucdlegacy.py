import unicodedata as u
d = u.ucd_3_2_0
print(u.unidata_version,d.unidata_version)
for c in "\0AZ0µ²³\u00ad\u0221\u0621\u2066\u0911\u20ac\u1d2c\u3130\u3400\u4e00\uf900\U0002f868\U0001f600\U0001d7d9\U0001e950\U0001f10b":
    print(ascii(c),d.name(c,None),d.category(c),d.bidirectional(c),d.east_asian_width(c),d.decimal(c,None),d.digit(c,None),d.numeric(c,None),d.mirrored(c),d.combining(c),d.decomposition(c))
    print([ascii(d.normalize(form,c)) for form in ("NFC","NFD","NFKC","NFKD")])

