import sqlite3 as s
db=s.connect(':memory:',cached_statements=0)
events=[]
db.set_trace_callback(events.append)
db.execute("create table t(value text)")
db.execute("insert into t values (?)",("a'b",))
db.commit()
db.set_trace_callback(None)
print([e.strip() for e in events])
def authorize(code,first,second,db_name,context):
    if code==s.SQLITE_DELETE:return s.SQLITE_DENY
    if code==s.SQLITE_READ and first=='t':return s.SQLITE_IGNORE
    return s.SQLITE_OK
db.set_authorizer(authorize)
print(db.execute("select value from t").fetchall())
try:db.execute("delete from t")
except s.DatabaseError as e:print(e.sqlite_errorname,str(e))
db.set_authorizer(None)
calls=[]
def progress():
    calls.append(1)
    return len(calls)>5
db.set_progress_handler(progress,10)
try:db.execute("WITH RECURSIVE n(i) AS (select 1 UNION ALL select i+1 from n where i<1000) select sum(i) from n").fetchone()
except s.OperationalError as e:print(e.sqlite_errorname,str(e))
db.set_progress_handler(None,0)
print(db.execute('select value from t').fetchall())
db.close()

