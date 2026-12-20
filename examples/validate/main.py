"""Verify the SHA-256 checksums in a JSON manifest relative to its directory."""
import json
import sys
from pathlib import Path
from checks import verify

def main(argv):
    if len(argv) != 2:
        print("usage: validate MANIFEST.json", file=sys.stderr)
        return 64
    manifest = Path(argv[1])
    try:
        with manifest.open(encoding="utf-8") as stream:
            expected = json.load(stream)
        results = list(verify(manifest.parent, expected))
    except FileNotFoundError as exc:
        print(f"missing: {exc.filename}", file=sys.stderr)
        return 2
    except json.JSONDecodeError as exc:
        print(f"invalid JSON at {exc.lineno}:{exc.colno}", file=sys.stderr)
        return 3
    for name, valid in results:
        print("OK" if valid else "FAIL", name)
    return 0 if all(valid for _, valid in results) else 1

if __name__ == "__main__":
    sys.exit(main(sys.argv))
