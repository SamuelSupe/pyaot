import sqlite3 as s
c=s.connect(':memory:')
c.create_function('combine',-1,lambda *args:','.join(map(str,args)),deterministic=True)
c.create_function('nested',1,lambda x:c.execute('SELECT ? * 4',(x,)).fetchone()[0])
c.create_function('blob',1,lambda b:b[::-1])
print(c.execute("SELECT combine('中',1,2.5,NULL),nested(3),blob(X'0102FF')").fetchone())
c.create_function('oops',1,lambda x:1//x)
for i in [0,2]:
    try:print(c.execute('select oops(?)',(i,)).fetchone())
    except s.OperationalError as e:print(e.sqlite_errorname,e)
c.create_function('combine',-1,lambda *args:len(args))
print(c.execute("select combine(1,2,3)").fetchone())
c.create_collation("reverse",lambda a,b:(a<b)-(a>b))
print(c.execute("select 'a' as x union all select 'z' order by x collate reverse").fetchall())
c.close()

