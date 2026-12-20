import sys
from importlib.metadata import entry_points, version


def main():
    filters = entry_points(group="pyaot_text.filters")
    if sys.argv[1:] == ["--version"]:
        print("pyaot-text", version("pyaot-text"))
        return 0
    if len(sys.argv) < 3 or sys.argv[1] not in filters.names:
        print("usage: pyaot-text {" + ",".join(sorted(filters.names)) + "} TEXT", file=sys.stderr)
        return 2
    transform = filters[sys.argv[1]].load()
    print(transform(" ".join(sys.argv[2:])))
    return 0
