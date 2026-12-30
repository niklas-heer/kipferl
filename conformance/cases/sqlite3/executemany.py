# behaviour: sqlite3.Connection.executemany.uses-one-transaction
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
connection.execute("CREATE TABLE t (x PRIMARY KEY, y)")
cursor = connection.executemany("INSERT INTO t VALUES (?, ?)", [(1, "a"), (2, "b")])
print(cursor.rowcount, connection.in_transaction)
connection.rollback()
print(connection.execute("SELECT * FROM t").fetchall())

connection.executemany("INSERT INTO t VALUES (:x, :y)", ({"x": x, "y": x * x} for x in range(3)))
connection.commit()
print(connection.execute("SELECT * FROM t").fetchall())

try:
    connection.executemany("INSERT INTO t VALUES (?, ?)", [(7, 7), (1, 1), (8, 8)])
except sqlite3.IntegrityError as error:
    print(type(error).__name__, error.args)
print(connection.in_transaction, connection.execute("SELECT count(*) FROM t").fetchone())
connection.rollback()
print(connection.execute("SELECT count(*) FROM t").fetchone())

try:
    connection.executemany("SELECT ?", [(1,)])
except sqlite3.ProgrammingError as error:
    print(type(error).__name__, error.args)
connection.close()
