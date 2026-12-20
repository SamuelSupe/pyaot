import sqlite3
db = sqlite3.connect(":memory:")
db.executescript("create table data(id); insert into data values(1),(2),(3),(4)")
cursor = db.execute("select id from data order by id")
print(cursor.fetchmany(0), cursor.fetchone())
db.__init__(":memory:")
db.executescript("create table data(id); insert into data values(8)")
print(cursor.fetchmany(1), cursor.fetchall())
print(cursor.execute("select id from data").fetchall())
try:
    db.execute("select 1").fetchmany(-1)
except Exception as e:
    print(type(e).__name__)
db.close()
