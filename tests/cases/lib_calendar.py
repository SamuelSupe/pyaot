import calendar
import time
from datetime import date, datetime, UTC
print(calendar.monthrange(2024, 2), calendar.isleap(1900), calendar.month_abbr[12])
print(calendar.monthcalendar(2000, 2)[-1])
print(calendar.weekheader(3))
print(calendar.timegm((1970, 1, 2, 4, 0, 1)))
for stamp in (-2208988800, -1, 0, 951782400, 2147483648, 4102444799):
    g = time.gmtime(stamp)
    print(time.strftime("%Y-%m-%d %H:%M:%S %a %j %Z %z", g), g.tm_gmtoff, g.tm_isdst)
    print(datetime.fromtimestamp(stamp, UTC).isoformat(), int(time.mktime(time.localtime(stamp))) == stamp)
print(date(99, 4, 5).strftime("%Y-%m-%d"), time.asctime(time.gmtime(0)))
print(time.get_clock_info("monotonic").monotonic, time.clock_getres(time.CLOCK_REALTIME) > 0, time.time_ns() > 0)
