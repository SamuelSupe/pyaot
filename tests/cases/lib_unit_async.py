import asyncio,unittest
class T(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.value=3
    async def test_sum(self):
        self.assertEqual(await asyncio.sleep(0,result=self.value+2),5)
result=unittest.TestResult()
unittest.defaultTestLoader.loadTestsFromTestCase(T).run(result)
print(result.testsRun,result.wasSuccessful(),len(result.errors))
if result.errors: print(result.errors[0][1])
