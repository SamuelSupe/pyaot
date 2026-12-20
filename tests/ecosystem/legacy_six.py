from dateutil.parser import isoparse
from six.moves import range
print(isoparse('2026-12-18T12:00Z').isoformat(), sum(range(4)))
