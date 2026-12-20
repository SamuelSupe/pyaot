import sqlite3 as s
c=s.connect(':memory:')
c.execute("CREATE TABLE t(k TEXT,x INT)")
c.executemany('insert into t values(?,?)',[('a',1),('a',2),('b',5),('b',8)])
class Product:
    def __init__(self):self.val=1
    def step(self,x):self.val*=x
    def finalize(self):return self.val
c.create_aggregate("prod",1,Product)
print(c.execute('select k,prod(x) from t group by k order by k').fetchall())
print(c.execute("select prod(x) from t where 0").fetchone())
class Total:
    def __init__(self):self.total=0
    def step(self,x):self.total+=x
    def inverse(self,x):self.total-=x
    def value(self):return self.total
    def finalize(self):return self.value()
c.create_window_function("local_sum",1,Total)
print(c.execute('select x,local_sum(x) over(order by x rows between 1 preceding and 1 following) from t order by x').fetchall())
c.close()

