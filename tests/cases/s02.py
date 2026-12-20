import sys
for a, b in [(-7, 3), (7, -3), (-7, -3), (-2**63, -1), (-2**62, -1), (4, 0)]:
    try:
        print(a // b, a % b, divmod(a, b))
    except ZeroDivisionError as e:
        print(type(e).__name__, sys.exc_info()[2].tb_lineno)
