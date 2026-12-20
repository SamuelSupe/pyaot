"""Select a precompiled backend at run time. A missing backend is optional."""
import importlib
import json
import sys
from pathlib import Path
from engines import fallback

def choose(name):
    try:
        return importlib.import_module("engines." + name)
    except ModuleNotFoundError as exc:
        if exc.name != "engines." + name:
            raise
        return fallback

with Path(__file__).with_name("defaults.json").open(encoding="utf-8") as data:
    config = json.load(data)
for name in sys.argv[1:] or [config["backend"]]:
    try:
        backend = choose(name)
    except RuntimeError:
        print(name, "retry")
        backend = choose(name)
    print(name, backend.transform(config["text"]))
