import os
import time
import subprocess
key = "PYAOT_TEST_CHANGED"
bkey = os.fsencode(key)
os.environ[key] = "one"
print(os.environb[bkey], subprocess.check_output(["/bin/sh", "-c", 'printf "%s" "$PYAOT_TEST_CHANGED"']))
os.environb[bkey] = b"two\xff"
print(os.fsencode(os.environ[key]), os.getenvb(bkey))
os.putenv(key, "fresh")
print(os.environb[bkey])
os.reload_environ()
print(os.environ[key], os.environ.copy()[key])
os.unsetenv(key)
print(os.getenv(key))
os.reload_environ()
print(os.getenv(key))
os.environ[key] = "new"
del os.environb[bkey]
print(os.getenv(key), os.getenvb(bkey))
for k, v in (("invalid=key","1"), ("", "a"), ("na\0me","b"),(key, "x\0y"), (key, b"hi"),(bkey,"text")):
    try: os.environ[k] = v
    except Exception as e: print(type(e).__name__)
for zone in ("EST+05EDT,M4.1.0,M10.5.0", "UTC0"):
    os.environ["TZ"] = zone
    time.tzset()
    print(time.tzname, time.timezone, time.altzone, time.daylight)
    print(time.strftime("Y%Y\0%m\0%d", time.localtime(1699911122)))

