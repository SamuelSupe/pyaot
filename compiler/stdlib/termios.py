"""POSIX terminal control for Linux."""
from operator import index as _index
from posix import _terminal, _terminal_constants

globals().update(_terminal_constants)

# The Python interface retains numeric fallback speeds and traditional
# control characters, separate from tcsetattr's encoded speed constants.
B7200, B14400, B28800, B76800 = 7200, 14400, 28800, 76800
EXTA, EXTB = 19200, 38400
CINTR, CQUIT, CERASE, CKILL, CEOF, CEOL = 3, 28, 127, 21, 4, 0
CEOT = CEOF
CSTART, CSTOP, CSUSP, CDSUSP = 17, 19, 26, 25
CRPRNT, CFLUSH, CWERASE, CLNEXT = 18, 15, 23, 22
VSWTCH = VSWTC
N_TTY, N_SLIP, N_MOUSE, N_PPP, N_STRIP = range(5)
IOCSIZE_SHIFT = 16
IOCSIZE_MASK = 0x3fff << IOCSIZE_SHIFT
TIOCPKT_DATA, TIOCPKT_FLUSHREAD, TIOCPKT_FLUSHWRITE = 0, 1, 2
TIOCPKT_STOP, TIOCPKT_START, TIOCPKT_NOSTOP, TIOCPKT_DOSTOP = 4, 8, 16, 32
TIOCSER_TEMT = 1


class error(Exception):
    pass


def _fd(value):
    if not isinstance(value, int):
        try:
            value = value.fileno()
        except AttributeError:
            raise TypeError('argument must be an int, or have a fileno() method.') from None
        if not isinstance(value, int):
            raise TypeError('fileno() returned a non-integer')
    if value < 0:
        raise ValueError(f'file descriptor cannot be a negative integer ({value})')
    return value


def _call(fd, command, action=0, data=None):
    try:
        return _terminal(_fd(fd), command, _index(action), data)
    except OSError as exc:
        raise error(*exc.args) from None


def tcgetattr(fd, /):
    attrs = _call(fd, 'getattr')
    canonical = attrs[3] & ICANON
    attrs[6] = [code if not canonical and i in (VMIN, VTIME) else bytes([code])
                for i, code in enumerate(attrs[6])]
    return attrs


def _cc(value):
    if isinstance(value, int):
        if value > 0x7fffffff or value < -0x80000000:
            raise OverflowError('control character too large')
        return value & 255
    if isinstance(value, bytes) and len(value) == 1:
        return value[0]
    raise TypeError('tcsetattr: elements of attributes must be characters or integers')


def tcsetattr(fd, when, attributes, /):
    fd = _fd(fd)
    if not isinstance(attributes, list) or len(attributes) != 7:
        raise TypeError('tcsetattr, arg 3: must be 7 element list')
    cc = attributes[6]
    if not isinstance(cc, list) or len(cc) != NCCS:
        raise TypeError(f'tcsetattr: attributes must be {NCCS} element list')
    fields = tuple(_index(value) for value in attributes[:6])
    _call(fd, 'setattr', when, fields + (bytes(_cc(x) for x in cc),))


def tcsendbreak(fd, duration, /):
    _call(fd, 'sendbreak', duration)


def tcdrain(fd, /):
    _call(fd, 'drain')


def tcflush(fd, queue, /):
    _call(fd, 'flush', queue)


def tcflow(fd, action, /):
    _call(fd, 'flow', action)


def tcgetwinsize(fd, /):
    return _call(fd, 'getsize')


def tcsetwinsize(fd, winsize, /):
    fd = _fd(fd)
    if len(winsize) != 2:
        raise TypeError('tcsetwinsize, arg 2: must be a two-item sequence')
    _call(fd, 'setsize', winsize[0], _index(winsize[1]))
