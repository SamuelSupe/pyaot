import unittest
import io

class TestA(unittest.TestCase):
    def test_good(self):
        self.assertEqual(2+3,5)
        self.assertCountEqual([1,2,1],[1,1,2])
        self.assertRaises(ValueError, int, "bad")
        with self.assertRaisesRegex(KeyError,"x"):
            raise KeyError("x")
    def test_bad(self):
        self.assertEqual("x","y")
    @unittest.skip("skip")
    def test_skip(self):
        raise RuntimeError
    @unittest.expectedFailure
    def test_xfail(self):
        self.fail("expected")
result = unittest.TestResult()
suite=unittest.defaultTestLoader.loadTestsFromTestCase(TestA)
suite.run(result)
print(result.testsRun,len(result.skipped),len(result.expectedFailures),len(result.failures),len(result.errors),result.wasSuccessful())
print([t.id() for (t,detail) in result.failures])

