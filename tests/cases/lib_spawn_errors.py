import os, subprocess
env = {"PATH": "/bin:/usr/bin"}
close = [(os.POSIX_SPAWN_CLOSEFROM, 3)]
for fn, item, actions in [
    (os.posix_spawn, "/missing/pyaot123", []),
    (os.posix_spawnp, "does-not-exist-pyaot123", close),
    (os.posix_spawn, "/tmp", close),
    (os.posix_spawn, "/bin/true", [(os.POSIX_SPAWN_OPEN, 4, "no-data.123", os.O_RDONLY, 0)]),
]:
    try:
        pid = fn(item, ["program"], env, file_actions=actions)
    except OSError as exc:
        print(type(exc).__name__, exc.errno, exc.filename)
    else:
        print('unexpected', os.waitpid(pid, 0)[1])
actions = [(os.POSIX_SPAWN_OPEN, n, '/dev/null', os.O_RDONLY, 0) for n in range(3, 12)] + close
pid = os.posix_spawnp("sh", ["shell", "-c", "exit 127"], env, file_actions=actions)
print(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
print(subprocess.run(['/bin/sh', '-c', 'exit 127']).returncode)
try:
    subprocess.run(["no-such-thing-pyaot-1234"], env=env)
except OSError as err:
    print(type(err).__name__, err.filename)
