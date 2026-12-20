"""Both the oracle and each ELF act as a producer and as a consumer."""
import marshal
import sys


def sample(version):
    shared = [True, False, ..., None, StopIteration, -0.0, 1e-280, 2+3j,
              b"\x00\x01\xfe", "a\udfff中", "b" * 301,
              (2**33 + 1, -2**127 + 23, (2**4197) - 1),
              {"pairs": [("x", 1), ("y", 2)]},
              {11, "eleven", (2, 3)}, frozenset({"a", "z"})]
    if version >= 5:
        shared.append(slice(-1, 10, 2))
    if version >= 6:
        shared.append(frozendict(left=5, right=2))
    root = (shared, shared, [])
    if version >= 3:
        root[2].append(root)
    return root


action, path = sys.argv[1:]
with open(path, "wb" if action == "write" else "rb") as stream:
    for version in range(7):
        if action == "write":
            marshal.dump(sample(version), stream, version, allow_code=False)
            stream.write(b"!")
        else:
            root = marshal.load(stream, allow_code=False)
            assert stream.read(1) == b"!"
            assert type(root) is tuple and len(root) == 3
            assert root[0] == root[1] == sample(version)[0]
            assert root[0][5].hex() == "-0x0.0p+0"
            assert (root[0] is root[1]) == (version >= 3)
            if version >= 3:
                assert root[2][0] is root
            else:
                assert not root[2]
            print("verified", version)
    if action != "write":
        assert not stream.read()

