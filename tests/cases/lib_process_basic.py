import os, sys
import subprocess as sp
print(sp.check_output(["/bin/echo", "hello"], text=True).strip())
print(sp.getstatusoutput("printf hi"))
p = sp.run(["/bin/sh", "-c", 'printf "%s" "$TOKEN"; printf "error" >&2; exit 5'], env={"TOKEN":"值"}, capture_output=True, text=True)
print(p.returncode, p.stdout, p.stderr)
try:
    p.check_returncode()
except sp.CalledProcessError as exc:
    print(exc.output, exc.stdout, exc.stderr, exc.returncode)
print(sp.run(["/bin/pwd"], capture_output=True, cwd="/tmp").stdout)
print(sp.run(["/bin/false"], stdout=sp.DEVNULL).returncode)
try:
    sp.run(["/pyaot/no-such-binary.abc"])
except FileNotFoundError as e:
    print(e.errno, e.filename)

class Command:
    def __fspath__(self):
        return "exit 19"

events = []
def audit(event, args):
    if event == "os.system":
        events.append(args)
        if args[0] == b"exit 77":
            raise RuntimeError("blocked command")
sys.addaudithook(audit)
print(os.system(command="exit 3"), os.waitstatus_to_exitcode(os.system(b"exit 11")))
for command in (Command(), "exit 77", None, "printf \0oops", 20, bytearray(b"exit 9")):
    try:
        print(os.system(command))
    except (TypeError, ValueError, RuntimeError) as exc:
        print(type(exc).__name__)
print(events)
print(os.ctermid(), os.nice(0) == os.getpriority(os.PRIO_PROCESS, 0))
print(os.EX_OK, os.EX_USAGE, os.EX_DATAERR, os.EX_SOFTWARE, os.EX_TEMPFAIL, os.EX_CONFIG)
for fn, args in ((os.setpgid, (-1, 0)), (os.setpgid, (0, -1)),
                 (os.nice, (1 << 60,)), (os.nice, ("0",)), (os.setsid, (1,))):
    try:
        fn(*args)
    except Exception as exc:
        print(type(exc).__name__, getattr(exc, "errno", None))
print(sp.check_output("printf out;printf err >&2", shell=True, stderr=sp.STDOUT))

