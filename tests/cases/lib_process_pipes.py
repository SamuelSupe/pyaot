import subprocess as sp
data = bytes(range(256)) * 1024
proc = sp.run(["/bin/cat"], input=data, capture_output=True, timeout=10, check=True)
print(proc.returncode, len(proc.stdout), proc.stdout == data, proc.stderr)
p=sp.Popen(["/bin/cat"], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.PIPE, text=True)
print(p.communicate("测试\nline\r\n", timeout=10))
print(p.poll(), p.stdin.closed, p.stdout.closed, p.stderr.closed)
with sp.Popen(["/bin/echo", "one"], stdout=sp.PIPE) as p:
    print(p.stdout.readline())
print(p.returncode)

