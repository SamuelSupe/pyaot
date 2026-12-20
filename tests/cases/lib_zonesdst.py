from datetime import datetime, UTC
from zoneinfo import ZoneInfo
import pickle

zone = ZoneInfo("America/New_York")
for hour in (4, 5, 6, 7):
    here = datetime(2024, 11, 3, hour, 30, tzinfo=UTC).astimezone(zone)
    print(here.isoformat(), here.fold, here.tzname(), here.dst())
for fold in (0, 1):
    gap = datetime(2024, 3, 10, 2, 15, fold=fold, tzinfo=zone)
    print(gap.fold, gap.utcoffset(), gap.astimezone(UTC).isoformat())
print(zone.key, zone is ZoneInfo(zone.key), zone is ZoneInfo.no_cache(zone.key))
print(pickle.loads(pickle.dumps(zone)) is zone)
ZoneInfo.clear_cache(only_keys=[zone.key])
print(zone is ZoneInfo(zone.key))

