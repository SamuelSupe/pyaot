"""Refresh Argument Clinic metadata from the isolated Linux 3.15.3 oracle.

This is a maintainer tool. The Rust build consumes only the checked-in table.
"""
import builtins
import importlib
import json
import sys
from pathlib import Path

assert sys.version_info[:3] == (3, 15, 3)
entries = {}
shared = {}


def add(key, obj):
    signature = getattr(obj, "__text_signature__", None)
    if isinstance(signature, str) and signature:
        entries[key] = signature
        return signature


for name, obj in vars(builtins).items():
    if callable(obj):
        add(name, obj)
for cls in (type(None), type(NotImplemented), type(Ellipsis), type(sys),
            type(lambda: None), type((lambda: None).__code__), type(object.__init__)):
    add(cls.__name__, cls)
for module in ("_functools", "_io", "_operator", "_stat", "_uuid", "_struct", "_thread",
               "_weakref", "_tracemalloc", "faulthandler", "binascii", "cmath", "errno", "gc", "itertools",
               "math", "os", "posix", "select", "signal", "sys", "time",
               "unicodedata", "zlib"):
    for name, obj in vars(importlib.import_module(module)).items():
        if callable(obj):
            add(module + "." + name, obj)
for cls in (object, type, int, bool, float, complex, str, bytes, bytearray,
            list, tuple, dict, frozendict, set, frozenset, memoryview, slice,
            range, enumerate, zip, map, filter, reversed, property, classmethod,
            staticmethod, super, type(len), type(str.join), type(int.__add__),
            type(lambda: None), type((x for x in []))):
    for name, obj in vars(cls).items():
        sig = add("@base:" + cls.__name__ + ":" + name, obj)
        if sig:
            shared.setdefault(name, set()).add(sig)
            if cls is object or cls is type:
                entries.setdefault("@" + name, sig)
for name, sigs in shared.items():
    if len(sigs) == 1:
        entries.setdefault("@" + name, next(iter(sigs)))
entries["@__type_new__"] = entries["@base:type:__new__"]
entries["@__get__"] = entries["@base:function:__get__"]
dest = Path(__file__).resolve().parents[1] / "runtime/src/object/signatures.inc"
with dest.open("w", encoding="utf8") as output:
    print("// CPython 3.15.3 metadata. Regenerate with scripts/native-signatures.py.\n&[", file=output)
    for key, val in sorted(entries.items()):
        print(f"    ({json.dumps(key)}, {json.dumps(val, ensure_ascii=False)}),", file=output)
    print("]", file=output)
