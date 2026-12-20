from checks import verify
from pathlib import Path
import json

def compute(n):
    manifest = Path('payload.json')
    total = 0
    for i in range(n):
        with manifest.open(encoding='utf-8') as stream:
            expected = json.load(stream)
        for name, valid in verify(manifest.parent, expected):
            if valid:
                total += 1
    return total
