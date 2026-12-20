"""Linux group database."""
from posix import _getgroup
import _posixrecords as _records
from operator import itemgetter as _item


class struct_group(_records.Entry):
    __slots__ = ()
    _fields = ('gr_name', 'gr_passwd', 'gr_gid', 'gr_mem')
    n_fields = n_sequence_fields = 4
    gr_name = property(_item(0))
    gr_passwd = property(_item(1))
    gr_gid = property(_item(2))
    gr_mem = property(_item(3))


def getgrgid(id, /):
    return _records.by_id(_getgroup, struct_group, 'getgrgid', 'gid', id)


def getgrnam(name, /):
    return _records.by_name(_getgroup, struct_group, 'getgrnam', name)


def getgrall():
    return [struct_group(row) for row in _getgroup(None)]
