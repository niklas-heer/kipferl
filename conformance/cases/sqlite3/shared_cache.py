# behaviour: sqlite3.connect.shares-a-database-in-memory
# profiles: full
# known-failure: cache=shared for a database in memory raises NotSupportedError, share one connection or use a file
# known-signature: NotSupportedError: Kipferl does not support cache=shared for a database in memory, share one connection or use a file
import sqlite3

first = sqlite3.connect("file:shared?mode=memory&cache=shared", uri=True)
second = sqlite3.connect("file:shared?mode=memory&cache=shared", uri=True)
first.execute("CREATE TABLE t (x)")
first.execute("INSERT INTO t VALUES (1)")
first.commit()
print(second.execute("SELECT x FROM t").fetchall())
second.close()
first.close()
