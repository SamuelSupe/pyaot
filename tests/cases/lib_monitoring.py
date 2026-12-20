import sys

m = sys.monitoring
e = m.events
seen = []

def worker(flag):
    if flag:
        return len((1, 2))
    return 0

def record(code, offset, *values):
    assert code is worker.__code__
    assert any(a <= offset < b for a, b, line in code.co_lines())
    seen.append((code.co_name, *values))
    return m.DISABLE

def watch_call(code, offset, callee, first):
    seen.append((callee.__name__, first))

def branch(code, offset, dest):
    assert any(src == offset and dest in (left, right) for src, left, right in code.co_branches())
    seen.append("branch")

for tool in [0, 4]:
    m.use_tool_id(tool, "local" + str(tool))
    m.register_callback(tool, e.PY_START, lambda *a, tag=tool: seen.append(tag))
    m.set_local_events(tool, worker.__code__, e.PY_START)
m.register_callback(0, e.PY_RETURN, record)
m.register_callback(0, e.CALL, watch_call)
m.register_callback(0, e.BRANCH, branch)
m.set_local_events(0, worker.__code__, e.PY_START | e.PY_RETURN | e.CALL | e.BRANCH)
try:
    print(worker(True), worker(True), worker(False))
    m.restart_events()
    print(worker(True), seen)
    def fail(code, line):
        raise RuntimeError("callback")
    m.register_callback(4, e.LINE, fail)
    m.set_local_events(4, worker.__code__, e.LINE)
    try:
        worker(False)
    except RuntimeError as exc:
        print(type(exc).__name__, str(exc))
    m.clear_tool_id(4)
    print(m.get_tool(4), m.get_local_events(4, worker.__code__), worker(False))
finally:
    for tool in (0, 4):
        m.free_tool_id(tool)
print(m.get_tool(0), m.get_tool(4), sys.gettrace(), sys.getprofile())
