import unicodedata as u
s = '🇨🇳⚡👩🏽‍🔬e\u0301क्‍ष\r\nX'
it = u.iter_graphemes(s)
print(type(it).__name__, iter(it) is it)
for part in it:
    print(type(part).__name__, repr(part), repr(str(part)), part.start, part.end, s[part.start:part.end] == str(part))
print(list(it), type(it).__name__)
print([(p.start,p.end,str(p)) for p in u.iter_graphemes('abcde\u0301z', -4, -1)])
for c in s:
    print(repr(c), u.grapheme_cluster_break(c), u.indic_conjunct_break(c), u.extended_pictographic(c))
