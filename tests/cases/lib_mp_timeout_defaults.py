"""A process startup channel must ignore application socket defaults."""
import multiprocessing as mp
import socket
import time

def sender(pipe):
    with pipe:
        time.sleep(0.05)
        pipe.send('ready')

def check(method, timeout):
    ctx = mp.get_context(method)
    saved = socket.getdefaulttimeout()
    socket.setdefaulttimeout(timeout)
    try:
        with socket.socket() as ordinary:
            parent, child = ctx.Pipe()
            with parent, child:
                proc = ctx.Process(target=sender, args=(child,))
                proc.start()
                child.close()
                try:
                    assert parent.poll(15)
                    print(method, parent.recv(), socket.getdefaulttimeout() == timeout,
                          ordinary.gettimeout() == timeout)
                finally:
                    proc.join(15)
                    if proc.is_alive():
                        proc.terminate()
                        proc.join(15)
                    assert proc.exitcode == 0
                    proc.close()
    finally:
        socket.setdefaulttimeout(saved)

if __name__ == '__main__':
    check('spawn', 0.0)
    check('forkserver', 0.000001)
    check('spawn', 0.000001)
    check('forkserver', 0.0)
