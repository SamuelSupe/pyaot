"""Line debugger for linked Python code. Expressions are limited to name paths."""

import sys

__all__ = ['Pdb', 'set_trace', 'post_mortem', 'pm', 'runcall']


class Pdb:
    prompt = '(Pdb) '

    def __init__(self, completekey='tab', stdin=None, stdout=None, *, skip=None,
                 nosigint=False, readrc=True, mode=None, backend=None, colorize=False):
        self.stdin = sys.stdin if stdin is None else stdin
        self.stdout = sys.stdout if stdout is None else stdout
        self.cmdqueue = []
        self._breaks = set()
        self._frames = {}
        self._stop = None
        self._mode = 'continue'
        self._previous = None
        self._active = False
        self._last = ''

    def message(self, text):
        print(text, file=self.stdout)

    def _location(self, frame):
        code = frame.f_code
        return f'{code.co_filename}({frame.f_lineno}){code.co_name}()'

    def _detach(self):
        if self._active:
            sys.settrace(self._previous)
        self._active = False
        self._previous = None
        self._stop = None
        for frame, callback in self._frames.values():
            frame.f_trace = callback
        self._frames.clear()

    def _attach(self, frame):
        if not self._active:
            self._previous = sys.gettrace()
            self._active = True
        while frame is not None:
            self._frames.setdefault(id(frame), (frame, frame.f_trace))
            frame.f_trace = self.trace_dispatch
            frame = frame.f_back
        sys.settrace(self.trace_dispatch)

    def trace_dispatch(self, frame, event, arg):
        if not self._active or frame.f_globals is globals():
            return None
        if event == 'call':
            self._frames.setdefault(id(frame), (frame, frame.f_trace))
        elif event == 'line':
            if (self._mode == 'step' or (self._mode == 'next' and frame is self._stop)
                    or (frame.f_code.co_filename, frame.f_lineno) in self._breaks):
                self._interact(frame)
        elif event == 'return':
            self._frames.pop(id(frame), None)
            if frame is self._stop:
                self._stop = frame.f_back
                if self._mode != 'continue':
                    self._mode = 'next'
                if self._stop is None:
                    self._detach()
        return self.trace_dispatch if self._active else None

    def _display(self, frame, path):
        parts = path.split('.')
        if not all(key.isidentifier() for key in parts):
            self.message('*** Expected a variable name or dotted attribute path')
            return
        root = parts[0]
        for scope in (frame.f_locals, frame.f_globals, frame.f_builtins):
            if root in scope:
                obj = scope[root]
                break
        else:
            self.message(f'*** NameError: {root}')
            return
        for key in parts[1:]:
            obj = getattr(obj, key)
        self.message(repr(obj))

    def _interact(self, frame, *, postmortem=False):
        stack = []
        current = frame
        while current is not None:
            stack.append(current)
            current = current.f_back
        index = 0
        self.message('> ' + self._location(frame))
        while True:
            if self.cmdqueue:
                line = self.cmdqueue.pop(0)
            else:
                self.stdout.write(self.prompt)
                self.stdout.flush()
                line = self.stdin.readline()
                if not line:
                    self._detach()
                    return
            line = line.strip() or self._last
            if not line:
                continue
            self._last = line
            cmd, _, arg = line.partition(' ')
            arg = arg.strip()
            selected = stack[index]
            try:
                if cmd in ('q', 'quit', 'exit'):
                    self._detach()
                    if postmortem:
                        return
                    raise SystemExit(0)
                if cmd in ('c', 'cont', 'continue', 'n', 'next', 's', 'step', 'r', 'return'):
                    if postmortem:
                        return
                    self._mode = {'s':'step', 'n':'next', 'r':'return'}.get(cmd[0], 'continue')
                    self._stop = selected
                    if self._mode == 'continue' and not self._breaks:
                        self._detach()
                    elif not self._active:
                        self._attach(frame)
                    return
                if cmd in ('b', 'break'):
                    if not arg:
                        for filename, number in sorted(self._breaks):
                            self.message(f'{filename}:{number}')
                        continue
                    filename, _, number = arg.rpartition(':')
                    self._breaks.add((filename or selected.f_code.co_filename, int(number)))
                elif cmd in ('cl', 'clear'):
                    self._breaks.clear()
                elif cmd in ('w', 'where', 'bt'):
                    for i in reversed(range(len(stack))):
                        self.message(('> ' if i == index else '  ') + self._location(stack[i]))
                elif cmd in ('u', 'up', 'd', 'down'):
                    delta = int(arg or '1') * (1 if cmd[0] == 'u' else -1)
                    index = min(max(0, index + delta), len(stack) - 1)
                    self.message('> ' + self._location(stack[index]))
                elif cmd in ('args', 'a', 'locals'):
                    values = selected.f_locals
                    for key in sorted(values):
                        self.message(f'{key} = {values[key]!r}')
                elif cmd in ('h', 'help', '?'):
                    self.message('where up down locals p name break [file:]line clear step next return continue quit')
                else:
                    self._display(selected, arg if cmd in ('p', 'pp') else line)
            except Exception as exc:
                self.message(f'*** {type(exc).__name__}: {exc}')

    def set_trace(self, frame=None, *, commands=None):
        if commands:
            self.cmdqueue.extend(commands)
        self._interact(sys._getframe(1) if frame is None else frame)

    def runcall(self, func, /, *args, **kwargs):
        self._mode = 'step'
        self._attach(None)
        try:
            return func(*args, **kwargs)
        finally:
            self._detach()


def set_trace(*, header=None, commands=None):
    debugger = Pdb()
    if header is not None:
        debugger.message(header)
    debugger.set_trace(sys._getframe(1), commands=commands)


def post_mortem(t=None):
    if t is None:
        t = sys.exc_info()[2]
    elif isinstance(t, BaseException):
        t = t.__traceback__
    if t is None:
        raise ValueError('A valid traceback must be passed if no exception is being handled')
    while t.tb_next is not None:
        t = t.tb_next
    Pdb()._interact(t.tb_frame, postmortem=True)


def pm():
    post_mortem(sys.last_traceback)


def runcall(func, /, *args, **kwargs):
    return Pdb().runcall(func, *args, **kwargs)
