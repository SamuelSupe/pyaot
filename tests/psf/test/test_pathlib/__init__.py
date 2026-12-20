import os
# This harness imports each module alone. Full package discovery imports
# pathlib.types via the other test modules before checking path docstrings.
import pathlib.types
from test.support import load_package_tests

def load_tests(*args):
    return load_package_tests(os.path.dirname(__file__), *args)
