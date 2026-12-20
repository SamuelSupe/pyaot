"""Inspect source sites and control flow of compiled Python functions.

Offsets identify positions in co_positions(), as they do in f_lasti. Branches
refer to source sites. A site may have multiple outgoing edges. Opcodes in
this module describe AOT debug records, not a CPython instruction stream.
Use the retained object file for CPU-level disassembly.
"""
from collections import namedtuple
from _inspect import _edges
import sys
import types

__all__ = ["Bytecode", "Instruction", "Positions", "code_info", "dis",
           "disassemble", "distb", "findlinestarts", "get_instructions",
           "show_code", "hasjump", "opmap", "opname"]
COMPILER_FLAG_NAMES = {1:"OPTIMIZED", 2:"NEWLOCALS", 4:"VARARGS", 8:"VARKEYWORDS",
                       16:"NESTED", 32:"GENERATOR", 64:"NOFREE", 128:"COROUTINE",
                       256:"ITERABLE_COROUTINE", 512:"ASYNC_GENERATOR",
                       0x4000000:"HAS_DOCSTRING", 0x8000000:"METHOD"}
opname = ["NATIVE_SITE", "JUMP", "BRANCH_TRUE", "BRANCH_FALSE", "YIELD", "RETURN"]
opmap = {n:i for i,n in enumerate(opname)}
hasjump = [1,2,3,4]
hasjabs = hasjump
hasjrel = []
hasname = hasconst = haslocal = hasfree = hascompare = []
Positions = namedtuple("Positions", "lineno end_lineno col_offset end_col_offset")


class Instruction(namedtuple("_Instruction", "opname opcode arg argval argrepr offset start_offset starts_line line_number label positions cache_info")):
    __slots__ = ()

    @property
    def is_jump_target(self):
        return self.label is not None

    @property
    def baseopcode(self):
        return self.opcode

    @property
    def baseopname(self):
        return self.opname

    @property
    def jump_target(self):
        return self.argval if self.opcode in hasjump else None

    @property
    def end_offset(self):
        return self.offset + 2

    @property
    def cache_offset(self):
        return self.end_offset


def _get_code_object(x):
    if isinstance(x, types.CodeType):
        return x
    for field in ("__code__", "gi_code", "cr_code", "ag_code"):
        code = getattr(x, field, None)
        if isinstance(code, types.CodeType):
            return code
    raise TypeError("native debug information requires a compiled function or code object")


def findlinestarts(code):
    previous = None
    for start, _, line in _get_code_object(code).co_lines():
        if line != previous:
            yield start, line
            previous = line


def get_instructions(x, *, first_line=None, show_caches=False, adaptive=False):
    code = _get_code_object(x)
    delta = first_line - code.co_firstlineno if first_line is not None else 0
    edges = {}
    labels = {}
    for source, kind, destination in _edges(code):
        edges.setdefault(source, []).append((kind, destination))
        if kind in hasjump:
            labels.setdefault(destination, len(labels) + 1)
    previous = None
    for site, (ln, end, col, last) in enumerate(code.co_positions()):
        line = ln + delta
        pos = Positions(line, end + delta, col, last)
        for kind, target in edges.get(site, [(0, None)]):
            dest = 2 * target if kind in hasjump else None
            yield Instruction(opname[kind], kind, dest, dest,
                              f"to {dest}" if dest is not None else "", 2*site, 2*site,
                              line != previous, line, labels.get(site), pos, None)
            previous = line


def code_info(x):
    c = _get_code_object(x)
    return (f"Name:              {c.co_name}\nFilename:          {c.co_filename}\n"
            f"Argument count:    {c.co_argcount}\nNumber of locals:  {c.co_nlocals}\n"
            f"Flags:             {c.co_flags:#x}\nNative source sites: {len(list(c.co_positions()))}")


def show_code(co, *, file=None):
    print(code_info(co), file=file)


class Bytecode:
    def __init__(self, x, *, first_line=None, current_offset=None, **options):
        self.codeobj = _get_code_object(x)
        self.first_line = first_line if first_line is not None else self.codeobj.co_firstlineno
        self.current_offset = current_offset

    def __iter__(self):
        return get_instructions(self.codeobj, first_line=self.first_line)

    def info(self):
        return code_info(self.codeobj)

    @classmethod
    def from_traceback(cls, tb, **options):
        while tb.tb_next:
            tb = tb.tb_next
        return cls(tb.tb_frame.f_code, current_offset=tb.tb_lasti, **options)

    def dis(self):
        lines = ["Native source and control-flow sites"]
        for ins in self:
            here = "-->" if ins.offset == self.current_offset else "   "
            line = str(ins.line_number) if ins.starts_line else ""
            lines.append(f"{line:>5} {here} {ins.offset:>5} {ins.opname:<15} {ins.argrepr}".rstrip())
        return "\n".join(lines)+"\n"


def disassemble(co, lasti=-1, *, file=None, **options):
    print(Bytecode(co, current_offset=lasti).dis(), end="", file=file)


def distb(tb=None, *, file=None, **options):
    if tb is None:
        tb = getattr(sys, "last_traceback", None)
    if tb is None:
        raise RuntimeError("no last traceback to disassemble")
    print(Bytecode.from_traceback(tb).dis(), end="", file=file)


def dis(x=None, *, file=None, depth=None, **options):
    if x is None:
        return distb(file=file)
    if isinstance(x, (types.ModuleType, type)):
        for name, item in sorted(vars(x).items()):
            if hasattr(item, "__code__"):
                print(f"Disassembly of {name}:", file=file)
                disassemble(item, file=file)
        return
    disassemble(x, file=file)

