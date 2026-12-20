"""worker"""
import sys
from . import visits
visits.append(__name__)

class Record:
    pass

def name():
    return __name__, __package__, __spec__.name

info = (name(), __name__ in sys.modules, sys.argv[0] == __file__)
result = initial * 3

if initial < 0:
    raise ValueError('negative')
