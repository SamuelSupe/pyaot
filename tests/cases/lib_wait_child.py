import os, subprocess, resource, signal
def process(code):
    return subprocess.Popen(['/bin/sh','-c',code], stdin=subprocess.PIPE)
with process('read line; exit 17') as p:
    print(os.waitid(os.P_PID, p.pid, os.WNOHANG | os.WEXITED))
    print(os.waitpid(p.pid, os.WNOHANG))
    p.stdin.close()
    info = os.waitid(os.P_PID, p.pid, os.WNOWAIT | os.WEXITED)
    print(type(info).__name__, info.si_pid == p.pid, info.si_uid == os.getuid(),
          info.si_code == os.CLD_EXITED, info.si_status, info.si_signo == signal.SIGCHLD)
    print(p.wait(), p.returncode)
    try:
        os.waitid(os.P_PID, p.pid, os.WEXITED)
    except ChildProcessError as e:
        print(type(e).__name__, e.errno)
for method in (os.wait3, os.wait4, os.wait):
    with process('exit 5') as p:
        args = (0,) if method is os.wait3 else ((p.pid,0) if method is os.wait4 else ())
        pid, state, *usage = method(*args)
        p.returncode = os.waitstatus_to_exitcode(state)
        print(p.pid == pid, p.returncode, os.WIFEXITED(state), os.WEXITSTATUS(state))
        if usage:
            r = usage[0]
            print(type(r) is resource.struct_rusage, len(r), r.ru_utime >= 0.0, r.ru_maxrss >= 0)
with process('read line') as p:
    fd = os.pidfd_open(p.pid)
    try:
        print(os.waitid(os.P_PIDFD, fd, os.WNOHANG | os.WEXITED))
        p.terminate()
        info = os.waitid(os.P_PIDFD, fd, os.WNOWAIT | os.WEXITED)
        print(info.si_code == os.CLD_KILLED, info.si_status == signal.SIGTERM, p.wait())
    finally:
        os.close(fd)
