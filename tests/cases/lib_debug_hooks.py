import sys
from io import StringIO
import pdb

def increment(x):
    return x + 1

def run(x):
    out = StringIO()
    debugger = pdb.Pdb(readrc=False, stdin=StringIO("p x\nn\np x\nn\ns\np x\nu\np x\nc\n"), stdout=out)
    debugger.set_trace()
    x += 2
    x = increment(x)
    x += 10
    print(x, sys.gettrace())
    trace = out.getvalue()
    print('increment()' in trace, 'run()' in trace, trace.count('(Pdb) 3'), trace.count('(Pdb) 5'))
run(3)
sys.breakpointhook = lambda **kw: print(kw)
breakpoint(value=7)
sys.breakpointhook = sys.__breakpointhook__
import os
os.environ["PYTHONBREAKPOINT"] = "int"
print(breakpoint("2a", base=16))
os.environ["PYTHONBREAKPOINT"] = "0"
print(breakpoint())
