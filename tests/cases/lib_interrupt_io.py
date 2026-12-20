"""A returning signal handler retries a blocked call. Exceptions unwind it."""
import os
import signal
import socket

class Alarm(Exception):
    pass

def wake(function, action):
    def handler(sig, frame):
        action()
    previous = signal.signal(signal.SIGALRM, handler)
    try:
        signal.setitimer(signal.ITIMER_REAL, .04)
        return function()
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)

def interrupt():
    raise Alarm('interrupted')

r, w = os.pipe()
try:
    print(wake(lambda: os.read(r, 8), lambda: os.write(w, b'pipe')))
    try:
        wake(lambda: os.read(r, 8), interrupt)
    except Alarm as exc:
        print(str(exc))
    os.write(w, b'ready')
    print(os.read(r, 5))
finally:
    os.close(r)
    os.close(w)

reader, writer = socket.socketpair()
with reader, writer:
    print(wake(lambda: reader.recv(8), lambda: writer.sendall(b'pair')))
    try:
        wake(lambda: reader.recv(8), interrupt)
    except Alarm as exc:
        print(str(exc))
    writer.sendall(b'next')
    print(reader.recv(4))
