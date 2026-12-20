import sqlite3 as s
for cache in [0,1,4]:
    c=s.connect(':memory:',cached_statements=cache)
    c.executescript('create table t(id INTEGER PRIMARY KEY,info TEXT);insert into t values(1,"a"),(2,"b"),(3,"c");')
    calls=[]
    def prepare(action,a,b,db,src):
        if action==s.SQLITE_SELECT:calls.append(1)
        return s.SQLITE_OK
    c.set_authorizer(prepare)
    sql='select * from t where id>? order by id'
    a=c.execute(sql,(0,))
    b=c.execute(sql,(1,))
    print(a.fetchone(),b.fetchall(),a.fetchall(),len(calls))
    print(c.execute(sql,(2,)).fetchall(),len(calls))
    c.set_authorizer(None)
    c.execute('ALTER TABLE t ADD COLUMN num int DEFAULT 9')
    cur=c.execute(sql,(2,))
    print([h[0] for h in cur.description],cur.fetchall())
    print(c.getconfig(s.SQLITE_DBCONFIG_ENABLE_FKEY))
    c.close()

