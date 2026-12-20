import isodate, datetime
for stamp in ("2026-12-18T10:20:30.025+08:00", "2024-02-29T15:40:00Z"):
    dt=isodate.parse_datetime(stamp)
    print(dt.isoformat(),isodate.datetime_isoformat(dt))
for spec in ("P3DT2H15M3.25S","P1Y2M","-P2D"):
    duration=isodate.parse_duration(spec)
    print(isodate.duration_isoformat(duration), datetime.date(2024,1,31)+duration)
print(isodate.parse_date("2024-W01-3"))
