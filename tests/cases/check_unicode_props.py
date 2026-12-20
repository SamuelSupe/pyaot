import unicodedata as u
print(u.unidata_version)
for s in ['A', '国', '️', '😀', '(', '²', '¼', '七', '０', '௮', '㊈', '\u0378', '\x00', '\u0301', '한', '𠀀']:
    print(repr(s), u.category(s), u.bidirectional(s), u.combining(s), u.mirrored(s), u.block(s), u.east_asian_width(s))
    print(u.name(s, '-'), u.decomposition(s), u.decimal(s, None), u.digit(s, None), u.numeric(s, None))
    print(s.isdecimal(), s.isdigit(), s.isnumeric(), s.isalpha(), s.isalnum(), s.isprintable(), u.isxidstart(s), u.isxidcontinue(s))
    if u.name(s, None):
        print(u.lookup(u.name(s)) == s)
print(u.lookup('latin small letter sharp s'), repr(u.lookup('NUL')))
for fn, arg in [(u.name, '\0'), (u.name, 'abc'), (u.lookup, 'UNKNOWN PYAOT NAME'), (u.numeric, 'x')]:
    try:
        print(fn(arg))
    except Exception as error:
        print(type(error).__name__)
