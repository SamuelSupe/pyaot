import statistics as s
from fractions import Fraction
xs = [3, -2, 9, 5, 9, 2]
print(s.mean(xs), s.fmean(xs), s.median(xs), s.mode(xs), s.multimode(xs))
print(s.quantiles(xs, n=4, method="inclusive"))
print(s.variance(xs), round(s.pstdev(xs), 8))
print(s.mean([Fraction(1, 3), Fraction(2, 5)]))
print(s.linear_regression([1, 2, 3], [3, 5, 7]))
print(round(s.NormalDist(mu=10, sigma=2).cdf(12), 6))
try:
    s.mean([])
except s.StatisticsError as e:
    print(type(e).__name__)
