import sqlite3
conn=sqlite3.connect(':memory:')
conn.executescript("""
CREATE TABLE items(id INTEGER PRIMARY KEY, name TEXT, payload BLOB);
INSERT INTO items VALUES (1, 'one', X'0001FF');
INSERT INTO items VALUES (2, 'two', NULL);
CREATE INDEX by_name ON items(name);
""")
sql="\n".join(conn.iterdump())
print(sql)
other=sqlite3.connect(':memory:')
other.executescript(sql)
print(other.execute("SELECT * FROM items ORDER BY id").fetchall())
print(other.execute("SELECT json_extract(?, '$.value')", ('{"value": 17}',)).fetchone())
other.close()
conn.close()

