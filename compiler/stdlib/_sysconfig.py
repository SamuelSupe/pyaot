"""Build flags for the PyAOT Linux target.

There is no CPython extension ABI, debug build or free-threaded ABI tag.
The native runtime owns its objects on a single execution thread.
"""


def config_vars():
    return {'Py_GIL_DISABLED': 0, 'Py_DEBUG': 0}
