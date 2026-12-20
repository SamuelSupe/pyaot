import os
import logging
import random
import sys

for option in ({}, {'before': False}, {'after_in_parent': 1}, {'after_in_child': None}):
    try:
        os.register_at_fork(**option)
    except TypeError:
        print('invalid callback')

events = []
r, w = os.pipe()
for i in [1, 2]:
    os.register_at_fork(before=lambda n=i: events.append(('before', n)),
                        after_in_parent=lambda n=i: events.append(('parent', n)),
                        after_in_child=lambda n=i: events.append(('child', n)))

parent = os.getpid()
sys.stdout.flush()
pid = os.fork()
if pid == 0:
    try:
        os.close(r)
        logging.getLogger('child').info('forked')
        data = (events, parent == os.getppid(), random.getrandbits(256))
        os.write(w, repr(data).encode())
        os.close(w)
    finally:
        os._exit(7)
os.close(w)
raw = os.read(r, 4096)
os.close(r)
child, status = os.waitpid(pid, 0)
print(events, child == pid, os.waitstatus_to_exitcode(status))
import ast
child_events, was_parent, nonce = ast.literal_eval(raw.decode())
print(child_events, was_parent, nonce != random.getrandbits(256))
