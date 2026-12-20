import os, select, selectors, signal

print(selectors.DefaultSelector.__name__)
r, w = os.pipe()
try:
    with select.epoll() as ep:
        print(ep.closed, os.get_inheritable(ep.fileno()))
        ep.register(r, select.EPOLLIN | select.EPOLLONESHOT)
        os.write(w, b"12")
        print(ep.poll(1, 1) == [(r, select.EPOLLIN)], ep.poll(0))
        print(os.read(r, 1))
        ep.modify(r, select.EPOLLIN | select.EPOLLET)
        print(ep.poll(1, 1) == [(r, select.EPOLLIN)], ep.poll(0))
        print(os.read(r, 1))
        def wake(signum, frame):
            os.write(w, b"x")
        old = signal.signal(signal.SIGALRM, wake)
        signal.setitimer(signal.ITIMER_REAL, 0.03)
        try:
            print(ep.poll(2) == [(r, select.EPOLLIN)], os.read(r, 1))
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, old)
        ep.unregister(r)
    print(ep.closed)
finally:
    os.close(r)
    os.close(w)
