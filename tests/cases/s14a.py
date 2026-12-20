import sys
lazy import missing_for_lazy_test
print('unresolved')
for _ in range(2):
    try:
        print(missing_for_lazy_test.value)
    except ModuleNotFoundError as e:
        tb = sys.exc_info()[2]
        while tb.tb_next:
            tb = tb.tb_next
        print(type(e).__name__, tb.tb_lineno)
