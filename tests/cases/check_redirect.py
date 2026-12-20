events = []
class Writer:
    def write(self, s):
        events.append(('write',s))
    def flush(self):
        events.append('flush')
class X:
    def __str__(self):
        events.append('str')
        return 'x'

print('start', X(), 17, file=Writer(), flush=True, sep='-', end='!')
print(events)
import sys
stream = sys.stdout
sys.stdout = None
print('suppressed')
sys.stdout = stream
print('done')

# The decimal digit limit rejects only the second value. The prefix and
# separator have already reached the real stdout, but the end marker has not.
try:
    print('prefix', 1 << 15872, sep='->', end='lost')
except ValueError:
    print('caught')

class Flush:
    def __bool__(self):
        events.append('truth')
        return True

class Separator(str):
    def __str__(self):
        events.append('separator')
        return self.upper()

class Stream(Writer):
    @property
    def write(self):
        events.append('lookup')
        return super().write

events.clear()
print('a', X(), file=Stream(), sep=Separator('s'), end=Separator('e'), flush=Flush())
print(events)

class Broken:
    def write(self, value):
        events.append(('attempt', value))
        raise OSError('closed')

events.clear()
try:
    print('first', X(), file=Broken(), flush=Flush())
except OSError:
    print(events)

events.clear()
sys.stdout = None
try:
    print(X(), end=42, flush=Flush())
finally:
    sys.stdout = stream
print(events)
