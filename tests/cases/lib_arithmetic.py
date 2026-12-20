from decimal import Decimal, ROUND_HALF_UP, getcontext, localcontext, Inexact
from fractions import Fraction
import numbers

values = [Decimal("8.15"), Decimal("30.26"), Decimal("-0.3")]
tax = Decimal("0.075")
print((sum(values) * (1 + tax)).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP))
with localcontext(prec=6) as context:
    print(Decimal(1) / 7, context.flags[Inexact], Decimal("12.25").sqrt())
print(getcontext().prec, format(Decimal("-12345.678"), ",.2f"))
f = Fraction("1.2") + Fraction(5, 12)
print(f, float(f), f.numerator, f.denominator, Fraction(3.14159).limit_denominator(100))
print(Fraction(Decimal("0.125")), Fraction("2/3") ** 4, hash(Fraction(1, 2)) == hash(0.5))
print([isinstance(v, numbers.Real) for v in (5, True, f, Decimal("0.3"), 0.3)])
