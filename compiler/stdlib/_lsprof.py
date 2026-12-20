"""Deterministic profiler built on the native program's monitoring events."""

import operator
import sys
import time
import types
from _types import _report_unraisable
from collections import namedtuple

profiler_entry = namedtuple("profiler_entry", "code callcount reccallcount totaltime inlinetime calls")
profiler_subentry = namedtuple("profiler_subentry", "code callcount reccallcount totaltime inlinetime")

_monitor = sys.monitoring
_id = _monitor.PROFILER_ID
_event = _monitor.events


class _Counter:
    __slots__ = ("code", "calls", "recursive", "total", "direct", "active", "children")

    def __init__(self, code):
        self.code = code
        self.calls = self.recursive = self.active = 0
        self.total = self.direct = 0.0
        self.children = {}

    def finish(self, elapsed, direct):
        self.calls += 1
        self.active -= 1
        if self.active:
            self.recursive += 1
        else:
            self.total += elapsed
        self.direct += direct

    def fields(self):
        return self.code, self.calls, self.recursive, self.total, self.direct


def _native_name(func, first):
    if not isinstance(func, (types.BuiltinFunctionType, types.MethodDescriptorType)):
        return None
    name = getattr(func, "__name__", "").lstrip("@")
    owner = getattr(func, "__objclass__", None)
    if owner is None and first is not _monitor.MISSING:
        receiver = getattr(func, "__self__", None)
        if receiver is not None and not isinstance(receiver, types.ModuleType):
            owner = type(receiver)
        elif isinstance(func, types.MethodDescriptorType):
            owner = type(first)
    if owner is not None:
        return f"<method '{name}' of '{owner.__name__}' objects>"
    module = getattr(func, "__module__", None) or "builtins"
    return f"<built-in method {module}.{name}>"


class Profiler:
    _timing = _enabled = False

    def __init__(self, timer=None, timeunit=0.0, subcalls=True, builtins=True):
        self._check_timer()
        if self._enabled:
            self.disable()
        self._timer = timer
        self._unit = float(timeunit)
        self._subcalls = bool(subcalls)
        self._builtins = bool(builtins)
        self.clear()

    def _check_timer(self):
        if self._timing:
            raise RuntimeError("cannot modify profiler from an external timer")

    def _clock(self):
        if self._timer is None:
            return time.perf_counter()
        self._timing = True
        try:
            value = self._timer()
            if self._unit > 0:
                return operator.index(value) * self._unit
            if isinstance(value, (str, bytes, bytearray)):
                raise TypeError("expected a numeric timer result")
            return float(value)
        except BaseException as exc:
            _report_unraisable("Exception ignored in external timer", exc, self._timer)
            return 0.0
        finally:
            self._timing = False

    def _enter(self, code):
        t = self._clock()
        counter = self._entries.get(code)
        if counter is None:
            counter = self._entries[code] = _Counter(code)
        counter.active += 1
        edge = None
        if self._stack and self._subcalls:
            children = self._stack[-1][0].children
            edge = children.get(code)
            if edge is None:
                edge = children[code] = _Counter(counter.code)
            edge.active += 1
        self._stack.append([counter, edge, t, 0.0])

    def _leave(self, code):
        # Enabling, disabling and clearing are legal inside a profiled
        # function. Its return may not have a corresponding entry.
        if not self._stack or self._stack[-1][0].code != code:
            return
        end = self._clock()
        counter, edge, start, children = self._stack.pop()
        elapsed = end - start
        if self._stack:
            self._stack[-1][3] += elapsed
        counter.finish(elapsed, elapsed - children)
        if edge is not None:
            edge.finish(elapsed, elapsed - children)

    def _pystart_callback(self, code, offset, exc=None):
        if code.co_filename != __file__:
            self._enter(code)

    def _pyreturn_callback(self, code, offset, value):
        if code.co_filename != __file__:
            self._leave(code)

    def _ccall_callback(self, code, offset, func, first):
        if code.co_filename != __file__:
            label = _native_name(func, first)
            if label is not None:
                self._enter(label)

    def _creturn_callback(self, code, offset, func, first):
        if code.co_filename != __file__:
            label = _native_name(func, first)
            if label is not None:
                self._leave(label)

    def enable(self, subcalls=None, builtins=None):
        self._check_timer()
        if subcalls is not None:
            self._subcalls = bool(subcalls)
        if builtins is not None:
            self._builtins = bool(builtins)
        if self._enabled:
            return
        _monitor.use_tool_id(_id, "cProfile")
        try:
            mask = 0
            for event in (_event.PY_START, _event.PY_RESUME, _event.PY_THROW):
                _monitor.register_callback(_id, event, self._pystart_callback)
                mask |= event
            for event in (_event.PY_RETURN, _event.PY_YIELD, _event.PY_UNWIND):
                _monitor.register_callback(_id, event, self._pyreturn_callback)
                mask |= event
            if self._builtins:
                mask |= _event.CALL
                _monitor.register_callback(_id, _event.CALL, self._ccall_callback)
                _monitor.register_callback(_id, _event.C_RETURN, self._creturn_callback)
                _monitor.register_callback(_id, _event.C_RAISE, self._creturn_callback)
            self._enabled = True
            _monitor.set_events(_id, mask)
        except BaseException:
            self._enabled = False
            _monitor.free_tool_id(_id)
            raise

    def disable(self):
        self._check_timer()
        if self._enabled:
            _monitor.free_tool_id(_id)
            self._enabled = False
            if self._builtins:
                self._enter("<method 'disable' of '_lsprof.Profiler' objects>")
            while self._stack:
                self._leave(self._stack[-1][0].code)

    def clear(self):
        self._check_timer()
        self._entries = {}
        self._stack = []

    def getstats(self):
        self._check_timer()
        result = []
        for entry in self._entries.values():
            if entry.calls:
                children = [profiler_subentry(*c.fields())
                            for c in entry.children.values() if c.calls]
                result.append(profiler_entry(*entry.fields(), children or None))
        return result
