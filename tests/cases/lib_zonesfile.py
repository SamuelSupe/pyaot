from zoneinfo import ZoneInfo, ZoneInfoNotFoundError, available_timezones, TZPATH
from datetime import datetime, UTC
import pickle
import os
key = "Asia/Kathmandu"
print(key in available_timezones())
for root in TZPATH:
    path = os.path.join(root, key)
    if os.path.isfile(path):
        with open(path, "rb") as f:
            z = ZoneInfo.from_file(f, key=key)
        for y in (1982, 2003, 2038):
            print(datetime(y, 1, 1, tzinfo=UTC).astimezone(z).isoformat())
        try:
            pickle.dumps(z)
        except Exception as e: print(type(e).__name__)
        break
for key in ("../UTC", "/tmp/missing", "UTC//zone", "Not/AZone"):
    try: ZoneInfo(key)
    except (ValueError, ZoneInfoNotFoundError) as e: print(type(e).__name__)

