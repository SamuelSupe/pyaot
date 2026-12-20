import dbm, dbm.dumb, os, tempfile
from pathlib import Path
with tempfile.TemporaryDirectory() as root:
    for tag, impl in [('primary', dbm), ('fallback', dbm.dumb)]:
        path = Path(root) / tag
        with impl.open(str(path), 'n') as database:
            database[b'a'] = b'hello\x00'
            database['树'] = 'hello'
            database[b'b'] = b'world'
            del database[b'b']
            print(tag, database[b'a'], database['树'], len(database))
        print(dbm.whichdb(str(path)))
        with dbm.open(str(path), 'r') as db:
            print(sorted(db.keys()), db.get(b'missing'))

