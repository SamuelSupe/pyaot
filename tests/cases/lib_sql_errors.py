import sqlite3 as s
c=s.connect(':memory:')
for sql,params in [('select :x', (1,)),('select ?',{}),('select ?',[]),('select :x',{}),('select 42; select 4',()),('select 1',None),('select 1', (4,)),('select ?',[object()]),('select ?',[2**63]),('select 1\0',()),('select * from missing',()),('selekt 7',())]:
    try:print(c.execute(sql,params).fetchall())
    except (s.Error,OverflowError) as e:print(type(e).__name__, str(e), getattr(e,'sqlite_errorname',''))
print(c.execute('select 1; -- comment').fetchall())
print([s.complete_statement(x) for x in ('','select 1', 'select 1;', "select ';'")])
was=c.getlimit(s.SQLITE_LIMIT_ATTACHED)
print(c.setlimit(s.SQLITE_LIMIT_ATTACHED,1)==was,c.getlimit(s.SQLITE_LIMIT_ATTACHED))
c.setconfig(s.SQLITE_DBCONFIG_ENABLE_FKEY, True)
print(c.getconfig(s.SQLITE_DBCONFIG_ENABLE_FKEY))
c.close()

