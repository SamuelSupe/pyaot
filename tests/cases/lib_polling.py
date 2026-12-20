import os, select, selectors
r, w = os.pipe()
try:
    print(select.select([r], [], [], 0))
    p = select.poll()
    p.register(r, select.POLLIN)
    p.register(w, select.POLLOUT)
    print([(fd==w,mask) for fd,mask in p.poll(0)])
    p.unregister(w)
    with selectors.PollSelector() as s:
        k = s.register(r, selectors.EVENT_READ, data=42)
        print(k.fd == r, s.select(0))
        os.write(w, b"x")
        print([(key.data,mask) for key, mask in s.select(1)])
        print([(fd==r,mask) for fd,mask in p.poll(0)])
        print(select.select([r, r], [w], [], 0) == ([r, r], [w], []))
        print(os.read(r, 50))
finally:
    os.close(r)
    os.close(w)
