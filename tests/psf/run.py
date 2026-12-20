"""Record every test method separately, including skips and expected failures."""
import importlib
import sys
import unittest


class Results(unittest.TestResult):
    def addSuccess(self, test):
        super().addSuccess(test)
        print('PASS', test.id(), sep='\t', flush=True)

    def addSkip(self, test, reason):
        super().addSkip(test,reason)
        print('SKIP', test.id(), str(reason).replace('\n',' '), sep='\t', flush=True)

    def startTest(self,test):
        super().startTest(test)
        if len(sys.argv) > 2 and sys.argv[2] == '--trace':
            print('RUN', test.id(), file=sys.stderr, flush=True)


def run(name):
    if name.startswith('importlib.resources.'):
        # The upstream resource fixtures reference importlib.abc through the parent package.
        import importlib.abc as loader_api
    module = importlib.import_module('test.' + (name if name in ("datetimetester", "_test_atexit") else "test_" + name))
    if name in ('type_params', 'type_aliases') and '--linked-snippets' in sys.argv:
        module.run_code = importlib.import_module('test._linked_cases').run_code
    loader = unittest.TestLoader()
    suite = unittest.TestSuite()
    for attr in dir(module):
        obj = getattr(module, attr)
        if (isinstance(obj, type) and issubclass(obj, unittest.TestCase)
                and obj not in (unittest.TestCase, unittest.FunctionTestCase)):
            cases = loader.loadTestsFromTestCase(obj)
            selected = unittest.TestSuite()
            for test in cases:
                if ('--exclude=' + test._testMethodName in sys.argv
                        or '--exclude-class=' + type(test).__name__ in sys.argv
                        or '--exclude-id=' + test.id() in sys.argv):
                    print('EXCLUDED', test.id(), sep='\t', flush=True)
                elif len(sys.argv) > 3 and sys.argv[3].startswith('--only=') and sys.argv[3][7:] != test._testMethodName:
                    continue
                else:
                    selected.addTest(test)
            suite.addTest(selected)
    if name == "unpack":
        from test.static_unpack import StaticUnpacking
        suite.addTests(loader.loadTestsFromTestCase(StaticUnpacking))
    result = Results()
    unittest.TestSuite([suite])(result)
    for status,items in [('FAIL',result.failures),('ERROR',result.errors),('XFAIL',result.expectedFailures)]:
        for test,detail in items:
            print(status, test.id(), sep='\t')
            print(status, test.id(), detail.encode('utf-8','backslashreplace').decode('utf-8'), file=sys.stderr)
    for test in result.unexpectedSuccesses:
        print('XPASS',test.id(),sep='\t')
    print('TOTAL',name,result.testsRun,len(result.skipped),len(result.expectedFailures),len(result.failures),len(result.errors),len(result.unexpectedSuccesses),sep='\t')
    if loader.errors or not result.testsRun or not result.wasSuccessful():
        sys.exit(1)


if __name__ == '__main__':
    run(sys.argv[1])
