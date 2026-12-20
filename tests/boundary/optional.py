import importlib
import sys

for name in sys.argv[1:]:
    try:
        print(importlib.import_module(name).value)
    except ModuleNotFoundError as exc:
        print("missing", exc.name)
