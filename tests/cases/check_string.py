from string import Template, capwords, punctuation, digits, whitespace
s = Template("$name:$name/" + "$" + "{other}:$$")
print(s.get_identifiers(),s.is_valid(),s.safe_substitute(name='a'))
print(s.substitute({"name": 3, "other": "suffix"}, name="prefix"))
print(capwords("    alpha  BETA\tgamma  "), digits, len(punctuation),repr(whitespace))
