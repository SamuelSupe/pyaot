import sqlite3 as s
class Vector:
    def __init__(self,*args):self.coords=args
    def __conform__(self,protocol):
        if protocol is s.PrepareProtocol:
            return '|'.join(map(str,self.coords))
class Flag:
    def __init__(self,x):self.x=x
s.register_adapter(Flag,lambda v:int(v.x))
s.register_converter('vector',lambda b:tuple(map(int,b.split(b'|'))))
s.register_converter('token',lambda b:b.hex())
d=s.connect(':memory:',detect_types=s.PARSE_DECLTYPES|s.PARSE_COLNAMES)
d.execute('create table data(name TEXT, v VECTOR, enabled INT)')
d.execute('insert into data values (?,?,?)',('test',Vector(-2,5),Flag(True)))
d.row_factory=s.Row
r=d.execute('select name,v,enabled,name as "raw [token]" from data').fetchone()
print(r.keys(),r['NaME'],r[1],r[-1],len(r),r[:2],dict(r))
print(r==r,r==tuple(r))
d.text_factory=bytes
d.row_factory=lambda cur, row: {info[0]: v for info,v in zip(cur.description,row)}
print(d.execute('select name,v,enabled from data').fetchone())
print(s.adapt(Vector(1,2)),s.adapt(Flag(3)),s.adapt(object(),s.PrepareProtocol,'other'))
d.close()

