from unittest.mock import Mock, MagicMock, call, patch, sentinel, ANY, PropertyMock
count=Mock(return_value=4)
print(count(9), count.call_count, count.call_args)
count.assert_called_once_with(ANY)
count.reset_mock()
count.side_effect=[1,2,ValueError('end')]
print(count(1),count(2))
try:
    count(3)
except ValueError as exc: print(str(exc))
print(count.call_args_list == [call(1),call(2),call(3)])
class A:
    def f(self,x):
        return x+1
with patch.object(A,'f',return_value=9) as f:
    print(A().f(5))
    f.assert_called_once_with(5)
print(A().f(5))
m=MagicMock()
m.__len__.return_value=5
print(len(m),sentinel.x is sentinel.x)

