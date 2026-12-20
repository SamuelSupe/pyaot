import builtins
import sys

def indirect():
    call = getattr(builtins, sys.argv[1])
    call('print(42)')

class Manager:
    def __enter__(self):
        print("enter")
    def __exit__(self, *args):
        print("exit")
        return True

def protected():
    try:
        with Manager():
            indirect()
        print("swallowed")
    except BaseException:
        print("caught")
    except:
        print("bare")
    finally:
        print("finally")
        return 0

protected()
print("continued")
