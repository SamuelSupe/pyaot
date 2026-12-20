from datetime import date, time, datetime, timedelta, timezone, UTC

last = date(2024, 2, 29)
print(last, last.weekday(), tuple(last.isocalendar()), last.toordinal(), last + timedelta(days=2))
print(date.fromisoformat("2020-W53-7"), date.fromordinal(last.toordinal()))
now = datetime.fromisoformat("2024-12-01T08:30:42.98765+05:30")
print(now.isoformat(), now.astimezone(UTC).isoformat(), now.timestamp())
print((now - now.replace(hour=0, minute=0)).total_seconds(), (now + timedelta(days=31)).date())
print(time.fromisoformat("23:05:59-04:00").isoformat())
print(timedelta(seconds=-1), timedelta(milliseconds=3) * 2.5)
try:
    date(1900, 2, 29)
except ValueError:
    print("not a leap year")
