import statistics, math
from _statistics import _normal_dist_inv_cdf
for p in (5e-324, 1e-300, 0.00000001, 0.074, 0.075, 0.25, 0.5, 0.925, 0.95, 1.0 - 2**-53):
    val = _normal_dist_inv_cdf(p, -2.0, 3.0)
    print(p, val.hex(), statistics.NormalDist(-2,3).inv_cdf(p) == val)
for p in (0, 1, -0.1, 3.0):
    try:
        _normal_dist_inv_cdf(p, 0.0, 1.0)
    except ValueError as exc:
        print(str(exc))
print(math.isnan(_normal_dist_inv_cdf(float('nan'), 1, 1)))
