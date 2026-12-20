import sys
saved_argv = sys.argv
sys.argv = ['main.py', 'upper']
from main import choose
sys.argv = saved_argv

def compute(n):
    total = 0
    for _ in range(n):
        for name in ('upper', 'missing', 'fallback'):
            total += len(choose(name).transform('观测云 sample'))
    return total
