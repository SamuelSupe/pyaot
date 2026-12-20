import sqlite3 as s
db=s.connect(':memory:')
db.execute('CREATE TABLE chunks(id INTEGER PRIMARY KEY, data BLOB)')
db.execute('INSERT INTO chunks(data) VALUES(zeroblob(10))')
with db.blobopen('chunks','data',1) as b:
    print(len(b),b.read(2),b.tell())
    b.write(b'abc')
    b[-1]=255
    b[1:7:2]=b'XYZ'
    print(b[:],b[1:8:3],b[2],b[-1],b.tell())
    b.seek(-3,2)
    print(b.read(),b.tell())
    for f in [lambda:b.write(b'overflow'),lambda:b.seek(11),lambda:b[-20],lambda:b[::-1],lambda:b.__setitem__(slice(1,3),b'x')]:
        try:f()
        except (IndexError, ValueError) as e:print(type(e).__name__,e)
try:b.read()
except s.ProgrammingError as e:print(e)
db.commit()
print(db.execute('select data from chunks').fetchone())
with db.blobopen('chunks','data',1,readonly=True) as b:
    try:b.write(b'x')
    except s.OperationalError as e:print(e.sqlite_errorname)
db.close()

