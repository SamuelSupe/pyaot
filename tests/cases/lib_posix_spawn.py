import os, signal
def reap(pid):
    who, status = os.waitpid(pid, 0)
    print(pid == who, os.waitstatus_to_exitcode(status))

rd, wr = os.pipe()
actions = [(os.POSIX_SPAWN_CLOSE, rd),
           (os.POSIX_SPAWN_DUP2, wr, 1),
           (os.POSIX_SPAWN_DUP2, 1, 2),
           (os.POSIX_SPAWN_CLOSEFROM, 3)]
pid = os.posix_spawnp('sh', ['sh', '-c', 'printf "%s" "$TOKEN"; printf "|err" >&2; exit 4'],
                      {'TOKEN':'héllo'}, file_actions=actions,
                      resetids=True, setsid=True, setsigdef=[signal.SIGPIPE], setsigmask=())
os.close(wr)
reap(pid)
print(os.read(rd, 128).decode())
os.close(rd)

with open('source-data', 'wb') as f:
    f.write(b'file actions')
pid = os.posix_spawn(b'/bin/cat', [b'cat'], None, setpgroup=0,
    scheduler=(os.SCHED_OTHER, os.sched_param(0)),
    file_actions=[(os.POSIX_SPAWN_OPEN, 9, 'source-data', os.O_RDONLY, 0),
                  (os.POSIX_SPAWN_DUP2, 9, 0),
                  (os.POSIX_SPAWN_CLOSE, 9),
                  (os.POSIX_SPAWN_OPEN, 1, 'copy-data', os.O_WRONLY | os.O_CREAT, 0o600)])
reap(pid)
with open('copy-data','rb') as f:
    print(f.read())
for argv, kw in [
    ([], {}), ([''], {}), (['sh'], {'file_actions':[(os.POSIX_SPAWN_CLOSE,)]}),
    (['sh'], {'setsigdef':[0]}), (['sh'], {'scheduler':(0, None)}),
    (['sh'], {'file_actions':[(os.POSIX_SPAWN_DUP2, 90000, 5)]}),
    (['sh'], {}),
]:
    try:
        os.posix_spawn('./does-not-exist', argv, {}, **kw)
    except (TypeError,ValueError,OSError) as e:
        print(type(e).__name__, getattr(e,'errno',None))
