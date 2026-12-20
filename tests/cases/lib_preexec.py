import gc, os, subprocess
from subprocess import PIPE, run

r, w = os.pipe()
origin = os.getcwd()
events = []

def before():
    events.append("before")
def parent():
    events.append("parent")
def child():
    os.write(w, b"hook ")
def prepare():
    events.append("in child")
    os.write(1, b"stdout ")
    os.write(2, b"stderr ")
    os.write(w, b"prepared " if os.get_inheritable(w) else b"blocked ")
    os.environ["PYAOT_PREEXEC_VALUE"] = "set"
    os.chdir("here")
os.mkdir("here")
os.register_at_fork(before=before, after_in_parent=parent, after_in_child=child)
p = run(["/bin/sh", "-c", 'printf "%s" "$PYAOT_PREEXEC_VALUE"; printf err >&2; test -f marker && exit 7; exit 3'],
        stdout=PIPE, stderr=PIPE, preexec_fn=prepare, pass_fds=(w,))
print(p.returncode, p.stdout, p.stderr, events)
print(os.getcwd() == origin, "PYAOT_PREEXEC_VALUE" in os.environ)
with open("here/marker", "wb") as marker:
    marker.write(b"ok")
p = run(["/bin/sh", "-c", 'printf "%s" "$PYAOT_PREEXEC_VALUE"; test -f marker && exit 7; exit 3'],
        stdout=PIPE, stderr=PIPE, preexec_fn=prepare, pass_fds=(w,),
        env={"PYAOT_PREEXEC_VALUE":"original"})
print(p.returncode, p.stdout, p.stderr, events)
def raises():
    raise ValueError("private details")
for _ in range(2):
    try:
        run(["/bin/true"], stdin=PIPE, stdout=PIPE, stderr=PIPE, preexec_fn=raises)
    except subprocess.SubprocessError as exc:
        print(type(exc).__name__, str(exc))
for cmd in ["pyaot-does-not-exist", "/tmp"]:
    try:
        run([cmd], preexec_fn=lambda: None)
    except OSError as exc:
        print(type(exc).__name__, exc.errno, exc.filename)
os.close(w)
print(os.read(r, 4096), gc.isenabled())
os.close(r)
os.unlink("here/marker")
os.rmdir("here")
