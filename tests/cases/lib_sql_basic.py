import sqlite3 as db
conn=db.connect(':memory:')
print(db.apilevel, db.paramstyle, db.threadsafety)
print(conn.autocommit,conn.in_transaction,conn.isolation_level)
c=conn.execute("CREATE TABLE docs (id INTEGER PRIMARY KEY, title TEXT UNIQUE, raw BLOB, score REAL)")
print(c.rowcount, c.lastrowid,c.description)
c.executemany("insert into docs(title,raw,score) values (?,?,?)", ((x, memoryview(y),z) for x,y,z in [('测试',b'\0\xff',2.5),('ab',b'',3),('empty',b'abc',None)]))
print(c.rowcount,c.lastrowid,conn.total_changes,conn.in_transaction)
conn.commit()
print(conn.in_transaction)
cur=conn.execute('SELECT id,title,raw,score FROM docs where id>:n order by id',{'n':0})
print(cur.description,cur.rowcount,cur.arraysize)
cur.arraysize=2
print(cur.fetchmany(),cur.fetchone(),cur.fetchone(),cur.fetchall())
print(conn.execute("select ?2, ?1, ?1, ?, ?",(1,'a\0b', None,-(1<<63))).fetchone())
print(conn.execute('select 9223372036854775807, X\'\', NULL, "", true, false').fetchall())
c.close()
try:c.execute('select 1')
except db.ProgrammingError as e:print(e)
c=conn.execute('select * from docs')
print(type(db.SQLITE_KEYWORDS).__name__, len(db.SQLITE_KEYWORDS), db.SQLITE_KEYWORDS[:4],
      {'RETURNING', 'MATERIALIZED', 'WITH'} <= set(db.SQLITE_KEYWORDS))
for field in ('connection', 'description', 'rowcount', 'lastrowid'):
    before = getattr(c, field)
    try:
        setattr(c, field, None)
    except AttributeError:
        print(field, getattr(c, field) is before)
conn.close()
conn.close()
for fn in [c.fetchone, c.close, conn.commit]:
    try:fn()
    except db.ProgrammingError as e:print(e)

