import os
shell = '/bin/sh'
print(os.spawnl(os.P_WAIT, shell, 'child', '-c', 'exit 3'))
print(os.spawnlp(os.P_WAIT, 'sh', 'child', '-c', 'exit 4'))
print(os.spawnve(os.P_WAIT, shell, ['child','-c','exit "$CODE"'], {'CODE':'9'}))
print(os.spawnvpe(os.P_WAIT, b'sh', [b'child',b'-c',b'exit "$CODE"'], {b'PATH':b'/bin',b'CODE':b'2'}))
for executable in (shell, './no-such-executable'):
    pid = os.spawnv(os.P_NOWAIT, executable, ['child','-c','exit 42'])
    who, status = os.waitpid(pid, 0)
    print(who == pid, os.waitstatus_to_exitcode(status))
for invalid in ([], [''], None):
    try:
        os.spawnv(os.P_WAIT, shell, invalid)
    except (TypeError, ValueError) as e:
        print(type(e).__name__)
