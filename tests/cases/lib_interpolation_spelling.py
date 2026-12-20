x = 3
print(f"""{(
    x,  # expression
    "str#"
)=}""")
t = t"""{(
  'val=#', # comment
  x
) = }"""
print(t.strings, t.interpolations[0].expression)
print(f"{x = :{4}}")
print(t"{x = :{4}}".interpolations[0].expression)
