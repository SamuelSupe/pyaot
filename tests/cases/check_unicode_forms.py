import unicodedata as u
for text in ('e\u0301', 'ﬁ①', '\u212b', 'Å\u0327', 'ㄱ', '한', '각', '汉字'):
    for form in ('NFC', 'NFD', 'NFKC', 'NFKD'):
        out = u.normalize(form, text)
        print(form, out, u.is_normalized(form, text), u.is_normalized(form, out))
for word in ('abc', 'Σίσυφος', 'ΟΣ', 'ᾈρος', 'ﬃ', 'ßʤ', 'ǅǄǆ', 'İ', 'A\u0300', '我', '\x1c'):
    print(repr(word), word.upper(), word.lower(), word.capitalize(), word.casefold(), word.swapcase(), word.title())
    print(word.isidentifier(), word.istitle(), word.islower(), word.isupper(), word.isspace())
print('\x1c abc \x1f'.strip(), 'xyz\x1c a'.split())
