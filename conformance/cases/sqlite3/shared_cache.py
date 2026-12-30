# behaviour: sqlite3.connect.shares-a-database-in-memory
# profiles: full
import sqlite3

first = sqlite3.connect("file:shared?mode=memory&cache=shared", uri=True)
second = sqlite3.connect("file:shared?mode=memory&cache=shared", uri=True)
first.execute("CREATE TABLE t (x)")
first.execute("INSERT INTO t VALUES (1)")
first.commit()
print(second.execute("SELECT x FROM t").fetchall())
second.close()
first.close()
