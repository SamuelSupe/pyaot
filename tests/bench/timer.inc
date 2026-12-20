import sys
import time

iterations = int(sys.argv[1])
compute(1)
started = time.perf_counter_ns()
answer = compute(iterations)
elapsed = time.perf_counter_ns() - started
print(answer)
print('elapsed_ns', elapsed)
