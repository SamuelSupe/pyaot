"""Linux user database."""
from posix import _getuser
import _posixrecords as _records
from operator import itemgetter as _item


class struct_passwd(_records.Entry):
    __slots__ = ()
    _fields = ('pw_name', 'pw_passwd', 'pw_uid', 'pw_gid', 'pw_gecos', 'pw_dir', 'pw_shell')
    n_fields = n_sequence_fields = 7
    pw_name = property(_item(0))
    pw_passwd = property(_item(1))
    pw_uid = property(_item(2))
    pw_gid = property(_item(3))
    pw_gecos = property(_item(4))
    pw_dir = property(_item(5))
    pw_shell = property(_item(6))


def getpwuid(uid, /):
    return _records.by_id(_getuser, struct_passwd, 'getpwuid', 'uid', uid)


def getpwnam(name, /):
    return _records.by_name(_getuser, struct_passwd, 'getpwnam', name)


def getpwall():
    return [struct_passwd(row) for row in _getuser(None)]
