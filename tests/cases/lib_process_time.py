import subprocess as sp
import os, signal
p = sp.Popen(["/bin/sleep","20"], start_new_session=True)
try:
    p.wait(timeout=0.02)
except sp.TimeoutExpired as e:
    print(e.timeout, e.cmd[0])
finally:
    p.terminate()
    print(p.wait(timeout=5), p.returncode == -signal.SIGTERM)
try:
    os.waitpid(p.pid, os.WNOHANG)
except ChildProcessError as e:
    print(type(e).__name__)
try:
    sp.run(["/bin/sleep","20"], capture_output=True, timeout=0.02)
except sp.TimeoutExpired as e:
    print(e.cmd, e.timeout, e.output, e.stderr)

