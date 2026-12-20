import os, sys
shell = '/bin/sh'
command = ['sh','-c','printf "%s/%s" "$0" "$DATA"; exit 7']
env = {'DATA':'child', 'PATH':'/bin'}
mode = sys.argv[1]
if mode == 'path':
    os.execvpe('sh', command, env)
elif mode == 'fd':
    fd = os.open(shell, os.O_RDONLY)
    os.execve(fd, command, env)
else:
    os.execl(shell, 'sh', '-c', 'printf replaced')
raise AssertionError('exec returned')
