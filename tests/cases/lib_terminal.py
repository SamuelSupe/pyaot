import os
import termios
import tty

master, slave = os.openpty()
try:
    print(os.isatty(master), os.isatty(slave), os.ttyname(slave).startswith('/dev/pts/'))
    print(os.get_inheritable(master), os.get_inheritable(slave))
    termios.tcsetwinsize(slave, (32, 107))
    print(termios.tcgetwinsize(master), os.get_terminal_size(slave))
    saved = tty.setraw(slave)
    try:
        os.write(master, b'a\rb')
        print(os.read(slave, 3))
        os.set_blocking(slave, False)
        termios.tcflow(slave, termios.TCOOFF)
        try:
            os.write(slave, b'not ready')
        except BlockingIOError:
            print('paused')
        finally:
            termios.tcflow(slave, termios.TCOON)
        os.write(slave, b'go')
        print(os.read(master, 2))
    finally:
        termios.tcsetattr(slave, termios.TCSANOW, saved)
    print(termios.tcgetattr(slave) == saved)
finally:
    os.close(slave)
    os.close(master)
