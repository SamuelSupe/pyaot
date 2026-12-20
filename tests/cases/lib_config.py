import configparser
import tomllib
from io import StringIO, BytesIO
source = '[DEFAULT]\nbase = /var\n[worker]\nfolder = %(base)s/db\nactive = yes\ncount = 8\n'
cfg = configparser.ConfigParser()
cfg.read_file(StringIO(source))
print(cfg.sections(), cfg["worker"]["folder"], cfg.getboolean("worker", "active"), cfg.getint("worker", "count"))
cfg["worker"]["folder"] = "%(base)s/events"
stream = StringIO()
cfg.write(stream)
print(stream.getvalue())
toml = b'title = "db"\n[worker]\nports = [80, 443]\nstarts = 2025-05-03T04:30:00Z\n'
data = tomllib.load(BytesIO(toml))
print(data["worker"]["ports"], data["worker"]["starts"].isoformat())
try:
    tomllib.loads("[bad")
except tomllib.TOMLDecodeError as error:
    print(error.lineno, error.colno)
