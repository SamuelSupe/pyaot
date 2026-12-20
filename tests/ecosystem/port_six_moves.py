import six
from six.moves import zip, range, reduce
from six.moves.urllib.parse import urlencode, urlsplit
from six.moves import queue
import operator
q = queue.Queue()
q.put(six.ensure_binary('café'))
print(six.ensure_str(q.get()), six.PY3, six.unichr(0x25b3))
print(list(zip(range(3), 'abc')), reduce(operator.add, range(10)))
print(urlsplit('https://example.org:81/ui?q=abc').hostname, urlencode({'k': 'a b'}))
print(list(six.iteritems({'a':1,'b':2})))
try:
    try:
        raise KeyError('lower')
    except KeyError as exc:
        six.raise_from(ValueError('upper'), exc)
except ValueError as exc:
    print(str(exc), type(exc.__cause__).__name__, exc.__cause__.args)
