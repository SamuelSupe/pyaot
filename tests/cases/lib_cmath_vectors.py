"""PSF 3.15.3 cmath_testcases.txt, using test_cmath's error tolerances."""
import cmath, math
def close(expected, got, tol, unsigned):
    if math.isnan(expected):
        return math.isnan(got)
    if unsigned:
        expected,got = abs(expected),abs(got)
    if math.isinf(expected):
        return got == expected
    if expected == got == 0:
        return math.copysign(1., expected) == math.copysign(1., got)
    return abs(expected - got) <= max(tol, 2e-15 * abs(expected))

def check(op, a, b, re, im, flags):
    z = complex(a, b)
    kind = ValueError if ('invalid' in flags or 'divide-by-zero' in flags) else (
        OverflowError if 'overflow' in flags else None)
    try:
        if op == 'rect':
            v = cmath.rect(a, b)
        elif op == 'polar':
            v = complex(*cmath.polar(z))
        else:
            v = getattr(cmath, op)(z)
    except (ValueError, OverflowError) as error:
        return None if type(error) == kind else type(error).__name__
    tol = 2e-15 if op in ('log','log10') else 5e-323
    if (kind is not None or not close(re, v.real, tol, 'ignore-real-sign' in flags)
            or not close(im, v.imag, 5e-323, 'ignore-imag-sign' in flags)):
        return v
    return None

def run():
    count=0
    failed=[]
    directory=__file__.rpartition('/')[0] or '.'
    with open(directory + '/cmath_testcases.txt',encoding='utf-8') as lines:
        for line in lines:
            data=line.partition('--')[0].split()
            if not data:continue
            key,op,a,b,arrow,re,im,*flags=data
            assert arrow == '->'
            issue=check(op,float(a),float(b),float(re),float(im),flags)
            if issue is not None:
                failed.append((key,issue))
            count+=1
    if failed: print(failed[:20])
    print(count,len(failed))
    assert count==2097 and not failed
run()
