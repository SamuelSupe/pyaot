import os, pty
seen = []
def collect(fd):
    chunk = os.read(fd, 4096)
    seen.append(chunk)
    return chunk
status = pty.spawn(['sh', '-c', 'test -t 0 && test -t 1 && test -t 2 && printf tty-ok; exit 7'], master_read=collect, stdin_read=lambda _: b'')
print(os.waitstatus_to_exitcode(status), b''.join(seen))

# Each terminal or group change is local to a fresh child.
def separate(action):
    r, w = os.pipe()
    pid = os.fork()
    if not pid:
        os.close(r)
        try:
            me = os.getpid()
            if action == 'failure':
                read_end, write_end = os.pipe()
                try:
                    os.login_tty(read_end)
                except OSError:
                    os.write(write_end, b'open')
                    ok = os.read(read_end, 4) == b'open'
                else:
                    ok = False
            elif action == 'tty':
                master, slave = os.openpty()
                os.login_tty(slave)
                try:
                    os.fstat(slave)
                    closed = False
                except OSError as exc:
                    closed = exc.errno == 9
                ok = (closed and os.getsid(0) == me and
                      all(os.isatty(fd) for fd in (0,1,2)) and
                      os.tcgetpgrp(0) == me)
                os.write(1, b'tty')
                ok = ok and os.read(master, 3) == b'tty'
            elif action == 'session':
                os.setsid()
                ok = os.getsid(0) == me and os.getpgid(0) == me
            else:
                if action == 'group':
                    os.setpgrp()
                else:
                    os.setpgid(0, 0)
                ok = os.getpgrp() == me and os.getpgid(me) == me
            os.write(w, b'ok' if ok else b'bad')
        except BaseException as exc:
            os.write(w, repr(exc).encode())
        os._exit(0)
    os.close(w)
    message = os.read(r, 4096)
    os.close(r)
    print(action, message, os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
for name in ('session', 'group', 'setpgid', 'tty', 'failure'):
    separate(name)
