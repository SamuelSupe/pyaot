from .digest import sha256_file

def verify(root, expected):
    for filename in sorted(expected):
        yield filename, sha256_file(root / filename) == expected[filename]
