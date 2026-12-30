# behaviour: sqlite3.Cursor.fetchmany.shares-its-position-with-the-other-ways-to-read
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
cursor = connection.cursor()
print(cursor.rowcount, cursor.lastrowid, cursor.description, cursor.fetchone(), cursor.fetchall())
cursor.execute("CREATE TABLE t (x INTEGER PRIMARY KEY, y)")
cursor.execute("INSERT INTO t VALUES (10, ?)", (True,))
print(cursor.rowcount, cursor.lastrowid)
cursor.execute("INSERT INTO t VALUES (:x, :y)", {"x": 11, "y": b"\x00\xff", "z": 0})
cursor.execute("INSERT INTO t VALUES (?, ?)", [12, 1.5])
cursor.execute("UPDATE t SET y = NULL WHERE x > 11")
print(cursor.rowcount, connection.total_changes)
cursor.execute("SELECT x, y AS other FROM t")
print(cursor.rowcount, cursor.description)
print(cursor.fetchone(), cursor.fetchmany(1), list(cursor), cursor.fetchone())

connection.row_factory = lambda cursor, row: {column[0]: value for column, value in zip(cursor.description, row)}
print(connection.execute("SELECT x, y FROM t WHERE x = 10").fetchall())
print([row["x"] for row in connection.execute("SELECT x FROM t")])
connection.close()
