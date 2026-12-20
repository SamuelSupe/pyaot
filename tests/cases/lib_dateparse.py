from datetime import datetime, date, time, timedelta, timezone
import time as tm
print(datetime.strptime("2024/02/29 7:01:05.018 +0530", "%Y/%m/%d %H:%M:%S.%f %z").isoformat())
print(datetime.strptime("Sat, 19 Dec 2026 11:59 PM", "%a, %d %b %Y %I:%M %p"))
print(date.strptime("2020-W53-7", "%G-W%V-%u"), time.strptime("01:02:03.22", "%H:%M:%S.%f"))
print(tm.strptime("2026-200", "%Y-%j"))
print(datetime(2025, 1, 2, 3, 4, 5, 600, tzinfo=timezone(timedelta(hours=-3))).strftime("%F %T.%f %z %:z %Z"))
for text, spec in (("1900-02-29", "%Y-%m-%d"), ("17", "%Q"), ("2021-extra", "%Y")):
    try:
        datetime.strptime(text, spec)
    except ValueError as e:
        print(type(e).__name__)
