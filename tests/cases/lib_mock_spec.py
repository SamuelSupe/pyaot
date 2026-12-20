from unittest.mock import create_autospec
def fn(a, b=1, *, c):
    return a+b+c
proxy=create_autospec(fn, return_value=9)
print(proxy(2,c=4),proxy.call_count)
proxy.assert_called_with(2,c=4)
try: proxy()
except TypeError: print("signature")

