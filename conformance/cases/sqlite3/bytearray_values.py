# behaviour: sqlite3.connect.stores-a-bytearray-as-a-blob
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
connection.execute("CREATE TABLE t (x)")
connection.execute("INSERT INTO t VALUES (?)", (bytearray(b"a\x00b"),))
connection.execute("INSERT INTO t VALUES (:x)", {"x": bytearray()})
connection.executemany("INSERT INTO t VALUES (?)", [(bytearray(b"1"),), (b"2",)])
print(connection.execute("SELECT x, typeof(x), length(x) FROM t").fetchall())
connection.close()
