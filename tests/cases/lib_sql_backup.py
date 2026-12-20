import sqlite3 as s
src=s.connect(':memory:')
with src:
    src.execute("CREATE TABLE records(id INTEGER PRIMARY KEY, payload BLOB)")
    src.executemany('INSERT INTO records(payload) VALUES (?)',[(b'a'*3000,)]*8)
dst=s.connect(':memory:')
def error(*args):
    raise RuntimeError('stop')
try:src.backup(dst,pages=1,progress=error)
except RuntimeError as e:print(e)
print(dst.execute("select count(*) from sqlite_master").fetchone())
progress=[]
src.backup(dst,pages=1,progress=lambda code,left,total:progress.append((code,left,total)))
print(len(progress)>1,progress[-1][0]==s.SQLITE_DONE,progress[-1][1])
print(dst.execute('SELECT COUNT(*),sum(length(payload)) FROM records').fetchone())
src.close()
blob=dst.serialize()
print(blob.startswith(b'SQLite format 3'))
copy=s.connect(':memory:')
copy.deserialize(blob)
print(copy.execute("select id,substr(payload,1,3) from records limit 2").fetchall())
copy.execute("delete from records")
print(dst.execute("select count(*) from records").fetchone())
try:dst.backup(dst)
except ValueError as e:print(str(e))
copy.close()
dst.close()

