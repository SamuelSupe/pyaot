import sys, json
print(sys.get_int_max_str_digits(),sys.int_info.default_max_str_digits,sys.int_info.str_digits_check_threshold)
try: sys.set_int_max_str_digits(50)
except ValueError: print('too small')
sys.set_int_max_str_digits(640)
n = 10**640
for call in (lambda:int("1"*641),lambda: str(n),lambda:repr(-n),lambda:format(n,'d'),lambda:json.loads('9'*641),lambda:json.dumps(n)):
    try: print(call())
    except ValueError: print('limit')
print(len(str(n-1)),len(hex(n)),len(bin(int("f"*800,16))))
sys.set_int_max_str_digits(0)
print(len(str(n)), len(str(json.loads("9"*641))))
sys.set_int_max_str_digits(4300)
