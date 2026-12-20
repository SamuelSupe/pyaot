"""Linux tuple records used by both the posix and os modules."""


_missing = object()
_dict_type = dict


class _Record(tuple):
    n_unnamed_fields = 0
    _extra = ()

    def __new__(cls, sequence, dict=_missing):
        items = tuple(sequence)
        count = cls.n_sequence_fields
        if not count <= len(items) <= cls.n_fields:
            raise TypeError(f'{cls.__module__}.{cls.__name__}() takes a {count} to {cls.n_fields} item sequence ({len(items)}-sequence given)')
        fields = {} if dict is _missing else dict
        if not isinstance(fields, _dict_type):
            raise TypeError(f'{cls.__module__}.{cls.__name__}() takes a dict as second arg, if any')
        if fields and any(key not in cls._extra[len(items) - count:] for key in fields):
            raise TypeError(f'{cls.__module__}.{cls.__name__}() got duplicate or unexpected field name(s)')
        result = tuple.__new__(cls, items[:count])
        for key, value in zip(cls._fields, items):
            object.__setattr__(result, key, value)
        for index, key in enumerate(cls._extra, count):
            value = items[index] if index < len(items) else fields.get(key)
            if value is not None or key not in cls._fields:
                object.__setattr__(result, key, value)
        return result

    def __setattr__(self, name, value):
        raise AttributeError('readonly attribute')

    def __delattr__(self, name):
        raise AttributeError('readonly attribute')

    def __repr__(self):
        fields = ', '.join(f'{key}={value!r}' for key, value in zip(self._fields, self))
        cls = type(self)
        return f'{cls.__module__}.{cls.__name__}({fields})'

    def __reduce__(self):
        return type(self), (tuple(self), {k: getattr(self, k) for k in self._extra})

    def __replace__(self, /, **changes):
        cls = type(self)
        if cls.n_unnamed_fields:
            raise TypeError(f'__replace__() is not supported for {cls.__module__}.{cls.__name__} because it has unnamed field(s)')
        values = [changes.pop(k, getattr(self, k)) for k in cls._fields + cls._extra]
        if changes:
            raise TypeError(f'Got unexpected field name(s): {list(changes)}')
        # sys.flags and similar records disallow direct construction.
        return _Record.__new__(cls, values)


class stat_result(_Record):
    __module__ = 'os'
    __match_args__ = ('st_mode', 'st_ino', 'st_dev', 'st_nlink', 'st_uid', 'st_gid', 'st_size')
    _fields = __match_args__ + ('st_atime', 'st_mtime', 'st_ctime')
    _extra = ('st_atime', 'st_mtime', 'st_ctime', 'st_atime_ns', 'st_mtime_ns',
              'st_ctime_ns', 'st_blksize', 'st_blocks', 'st_rdev')
    n_sequence_fields = 10
    n_unnamed_fields = 3
    n_fields = 19


class statvfs_result(_Record):
    __module__ = 'os'
    __match_args__ = _fields = ('f_bsize', 'f_frsize', 'f_blocks', 'f_bfree', 'f_bavail',
                              'f_files', 'f_ffree', 'f_favail', 'f_flag', 'f_namemax')
    _extra = ('f_fsid',)
    n_sequence_fields = 10
    n_fields = 11


class uname_result(_Record):
    __module__ = 'posix'
    __match_args__ = _fields = ('sysname', 'nodename', 'release', 'version', 'machine')
    n_sequence_fields = n_fields = 5


class times_result(_Record):
    __module__ = 'posix'
    __match_args__ = _fields = ('user', 'system', 'children_user', 'children_system', 'elapsed')
    n_sequence_fields = n_fields = 5


class statx_result:
    __module__ = 'os'

    def __new__(cls, *args, **kw):
        raise TypeError("cannot create 'os.statx_result' instances")

    def __setattr__(self, key, value):
        raise AttributeError('readonly attribute')

    def __delattr__(self, key):
        raise AttributeError('readonly attribute')

    def __repr__(self):
        fields = ', '.join(f'{key}={value!r}' for key, value in vars(self).items()
                           if value is not None)
        return f'os.statx_result({fields})'

    def __reduce_ex__(self, protocol):
        raise TypeError("cannot pickle 'os.statx_result' object")


class sched_param(_Record):
    __module__ = 'posix'
    __match_args__ = _fields = ('sched_priority',)
    n_sequence_fields = n_fields = 1

    def __new__(cls, sched_priority):
        return super().__new__(cls, (sched_priority,))

    def __reduce__(self):
        return type(self), (self.sched_priority,)



class waitid_result(_Record):
    __module__ = 'posix'
    __match_args__ = _fields = ('si_pid', 'si_uid', 'si_signo', 'si_status', 'si_code')
    n_sequence_fields = n_fields = 5


class struct_rusage(_Record):
    __module__ = 'resource'
    __match_args__ = _fields = (
        'ru_utime', 'ru_stime', 'ru_maxrss', 'ru_ixrss', 'ru_idrss', 'ru_isrss',
        'ru_minflt', 'ru_majflt', 'ru_nswap', 'ru_inblock', 'ru_oublock', 'ru_msgsnd',
        'ru_msgrcv', 'ru_nsignals', 'ru_nvcsw', 'ru_nivcsw',
    )
    n_sequence_fields = n_fields = 16


class struct_siginfo(_Record):
    __module__ = 'signal'
    __match_args__ = _fields = ('si_signo', 'si_code', 'si_errno', 'si_pid',
                               'si_uid', 'si_status', 'si_band')
    n_sequence_fields = n_fields = 7


class ItimerError(OSError):
    __module__ = 'signal'


class asyncgen_hooks(_Record):
    __module__ = 'builtins'
    __match_args__ = _fields = ('firstiter', 'finalizer')
    n_sequence_fields = n_fields = 2

    def __repr__(self):
        return f'asyncgen_hooks(firstiter={self.firstiter!r}, finalizer={self.finalizer!r})'


class _SystemRecord(_Record):
    def __new__(cls, *args, **kwargs):
        raise TypeError(f"cannot create 'sys.{cls.__name__}' instances")

    def __reduce__(self):
        raise TypeError(f"cannot pickle 'sys.{type(self).__name__}' object")


def _system_record(name, fields, values, extra):
    # Python 3.15 exposes new sys.flags fields by name only, keeping its
    # 18-element tuple layout stable.
    keys = tuple(fields.split())
    extra = tuple(extra.split())
    cls = type(name, (_SystemRecord,), {
        '__module__': 'sys',
        '__match_args__': keys,
        '_fields': keys,
        '_extra': extra,
        'n_fields': len(keys) + len(extra),
        'n_sequence_fields': len(keys),
    })
    return _Record.__new__(cls, values)
