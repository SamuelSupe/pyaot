"""Linux resource limits and accounting."""
from _resource import *
from _resource import usage as _usage
from _osrecords import struct_rusage

del usage
error = OSError

def getrusage(who, /):
    return struct_rusage(_usage(who))

