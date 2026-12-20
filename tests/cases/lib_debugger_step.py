import bdb
import sys
import trace
import weakref

def sample(a):
    first = a + 1
    second = first + 1
    return second

class Debugger(bdb.Bdb):
    def user_line(self, frame):
        events.append((frame.f_code.co_name, frame.f_lineno - line, frame.f_locals.get("first")))
        self.set_continue()

code = sample.__code__
line = code.co_firstlineno
print(weakref.ref(code)() is code)
print(all(line + delta in trace._find_executable_linenos(code.co_filename) for delta in (1, 2, 3)))
for backend in ("settrace", "monitoring"):
    events = []
    debugger = Debugger(backend=backend)
    print(debugger.set_break(code.co_filename, line+2))
    try:
        print(debugger.runcall(sample, 6), events)
        print(sys.gettrace(), sys.monitoring.get_tool(sys.monitoring.DEBUGGER_ID))
    finally:
        debugger.clear_all_breaks()
