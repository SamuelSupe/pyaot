import math
for typ, values in [(int, [' １_２３ ', '١٢', '0_0', '+_1', '_1', '0x12', b'-1_2', bytearray(b'50'), '1__0']),
                    (float, ['1_2.٣', ' -inf ', '１.２e٢', '-0.0', '._9', '_1e2', '2_.0', '1e_2', '1_e3', '1E+_2', b'2.75', bytearray(b'1e-1')]),
                    (complex, ['1e-2+1_2j', '  ( -3.2j ) ', '-j', '(1', '2j)', '((1+2j))', '(+1 -2j)', '１+９j', '-0-0j'])]:
    for value in values:
        try: print(typ(value))
        except Exception as error: print(type(error).__name__)
for s, base in [('0x_FF', 0), ('0b01', 2), ('03', 0), ('0_0', 0), ('-0o71', 8), ('--3', 10), ('Z',36)]:
    try: print(int(s,base))
    except ValueError: print('bad')
print(True.as_integer_ratio(), True.real, True.numerator, True.conjugate())
