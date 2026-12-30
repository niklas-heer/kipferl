# behaviour: sqlite3.Connection.close.discards-uncommitted-changes
# profiles: full
import os
import sqlite3


def rows():
    connection = sqlite3.connect("data.db")
    found = connection.execute("SELECT x FROM t ORDER BY x").fetchall()
    connection.close()
    return found


connection = sqlite3.connect("data.db")
connection.execute("CREATE TABLE t (x)")
connection.execute("INSERT INTO t VALUES (1)")
connection.commit()
connection.execute("INSERT INTO t VALUES (2)")
print("other connection", rows())
print("own connection", connection.execute("SELECT x FROM t ORDER BY x").fetchall())
connection.close()
connection.close()
print("after close", rows())

connection = sqlite3.connect("data.db")
connection.execute("UPDATE t SET x = 9")
connection.commit()
connection.close()
print("after commit", rows())
os.remove("data.db")
