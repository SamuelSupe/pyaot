"""Linux clock and civil-time adapters for the native process."""
from _osrecords import _Record
from _clock import (monotonic, monotonic_ns, perf_counter, perf_counter_ns, sleep,
                    time, time_ns, process_time, process_time_ns, thread_time,
                    thread_time_ns, gmtime, localtime, _format, _timezone, mktime,
                    clock_gettime, clock_gettime_ns, clock_getres, get_clock_info,
                    pthread_getcpuclockid, ctime)

_STRUCT_TM_ITEMS = 11
CLOCK_REALTIME = 0
CLOCK_MONOTONIC = 1
CLOCK_PROCESS_CPUTIME_ID = 2
CLOCK_THREAD_CPUTIME_ID = 3
CLOCK_MONOTONIC_RAW = 4
CLOCK_BOOTTIME = 7

_fields = ("tm_year", "tm_mon", "tm_mday", "tm_hour", "tm_min", "tm_sec",
           "tm_wday", "tm_yday", "tm_isdst")


class struct_time(_Record):
    n_fields = 11
    n_sequence_fields = 9
    __match_args__ = _fields = _fields
    _extra = ("tm_zone", "tm_gmtoff")


class _TimeField:
    # Non-data descriptor. The record constructor provides the instance values.
    def __init__(self, name):
        self.__name__ = name

    def __get__(self, obj, owner=None):
        if obj is None:
            return self
        return vars(obj)[self.__name__]


for _key in _fields + struct_time._extra:
    setattr(struct_time, _key, _TimeField(_key))


def tzset():
    global timezone, altzone, daylight, tzname
    timezone, altzone, daylight, tzname = _timezone()


tzset()


def strftime(format, t=None, /):
    return _format(format, localtime() if t is None else t)


def strptime(string, format="%a %b %d %H:%M:%S %Y", /):
    import _strptime
    return _strptime._strptime_time(string, format)


def asctime(t=None, /):
    return strftime("%a %b %e %H:%M:%S %Y", t)

