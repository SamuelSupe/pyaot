from datetime import datetime
from dateutil.parser import parse
from dateutil.relativedelta import relativedelta, FR
from dateutil.rrule import rrule, MONTHLY, MO
from dateutil.tz import gettz, tzutc, tzoffset
print(parse('Sun, 01 Mar 2020 02:15:27 +0530').astimezone(tzutc()).isoformat())
start = datetime(2024,1,31,9,30)
print(start + relativedelta(months=1), start + relativedelta(weekday=FR(+1)))
print([t.date().isoformat() for t in rrule(MONTHLY, dtstart=start, byweekday=MO(2), count=5)])
print(datetime(2025,4,12,tzinfo=tzoffset('custom', 19800)).astimezone(tzutc()).isoformat())
