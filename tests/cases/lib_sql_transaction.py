import sqlite3 as s,os
db=s.connect('a.db')
db.executescript("""CREATE TABLE costs(day TEXT NOT NULL, amount REAL CHECK(amount>=0));
                INSERT INTO costs VALUES ('A', 2), ('B',3.5);""")
try:
    with db:
        db.execute('INSERT INTO costs VALUES (?,?)',('A',4))
        db.execute('INSERT INTO costs VALUES (?,?)',('X',-7))
except s.IntegrityError as e:
    print(e.sqlite_errorcode,e.sqlite_errorname, db.in_transaction)
with db:
    db.execute('INSERT INTO costs VALUES (:day,:x)', {'day':'A','x':1.5})
    cs=db.execute("UPDATE costs SET amount=amount+1 WHERE day='B' RETURNING day, amount")
    print(cs.rowcount,cs.fetchall(),cs.rowcount)
print(db.execute("SELECT day, SUM(amount) AS total FROM costs GROUP BY day ORDER BY day").fetchall())
db.close()
again=s.connect('a.db',isolation_level="immediate")
print(again.isolation_level,again.execute('select count(*) from costs').fetchone())
again.execute("DELETE FROM costs")
again.rollback()
print(again.execute("select count(*) from costs").fetchone())
again.close()
os.remove('a.db')
for auto in [False,True,-1]:
    c=s.connect(':memory:',autocommit=auto)
    print(c.autocommit,c.in_transaction)
    c.execute('create table t(a)')
    c.commit()
    c.execute('insert into t values(42)')
    print(c.in_transaction)
    c.rollback()
    print(c.in_transaction,c.execute('select * from t').fetchall())
    c.autocommit = True
    print(c.in_transaction)
    c.close()

