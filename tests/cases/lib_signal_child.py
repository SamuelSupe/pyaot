import os, signal, subprocess
class Deadline(Exception):
    pass

def expired(signum, frame):
    raise Deadline

before = signal.signal(signal.SIGALRM, expired)
try:
    with subprocess.Popen(['/bin/sh', '-c', 'read value; exit 12'], stdin=subprocess.PIPE) as child:
        signal.setitimer(signal.ITIMER_REAL, 0.03)
        try:
            os.waitpid(child.pid, 0)
        except Deadline:
            print('interrupted', child.poll() is None)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            child.stdin.close()
        print(child.wait())
finally:
    signal.signal(signal.SIGALRM, before)
