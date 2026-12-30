# behaviour: sqlite3.Connection.executescript.commits-first
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
connection.execute("CREATE TABLE t (x)")
connection.execute("INSERT INTO t VALUES (1)")
connection.executescript("INSERT INTO t VALUES (2); CREATE TABLE u (y); INSERT INTO u VALUES ('a;b');")
print(connection.in_transaction)
connection.rollback()
print(connection.execute("SELECT x FROM t").fetchall(), connection.execute("SELECT y FROM u").fetchall())

connection.executescript("BEGIN; INSERT INTO t VALUES (3);")
print(connection.in_transaction)
connection.rollback()

try:
    connection.executescript("INSERT INTO t VALUES (4); INSERT INTO missing VALUES (5); INSERT INTO t VALUES (6);")
except sqlite3.OperationalError as error:
    print(type(error).__name__, error.args)
print(connection.execute("SELECT x FROM t").fetchall())
connection.close()
