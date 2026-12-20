"""Run one complete, unmodified Lib/test module without time-dependent output."""
import sys
import unittest
import importlib

module = importlib.import_module(sys.argv[1])
suite = unittest.defaultTestLoader.loadTestsFromModule(module)
result = unittest.TestResult()
suite.run(result)
print(sys.argv[1], result.testsRun, len(result.skipped), len(result.expectedFailures))
for test, reason in result.skipped:
    print('SKIP', test.id(), reason)
for test, detail in result.failures + result.errors:
    print(test.id(), detail, file=sys.stderr)
for test in result.unexpectedSuccesses:
    print('UNEXPECTED SUCCESS', test.id(), file=sys.stderr)
if result.testsRun == 0 or not result.wasSuccessful():
    sys.exit(1)
