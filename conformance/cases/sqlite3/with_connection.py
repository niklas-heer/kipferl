# behaviour: sqlite3.connect.with-commits-or-rolls-back
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
connection.execute("CREATE TABLE t (x PRIMARY KEY)")

with connection as same:
    print(same is connection)
    connection.execute("INSERT INTO t VALUES (1)")
    print("inside", connection.in_transaction)
print("after", connection.in_transaction)
connection.rollback()
print(connection.execute("SELECT x FROM t").fetchall())

try:
    with connection:
        connection.execute("INSERT INTO t VALUES (2)")
        raise KeyError("stop")
except KeyError as error:
    print(type(error).__name__, error.args)
print("after error", connection.in_transaction, connection.execute("SELECT x FROM t").fetchall())

try:
    with connection:
        connection.execute("INSERT INTO t VALUES (3)")
        connection.execute("INSERT INTO t VALUES (1)")
except sqlite3.IntegrityError as error:
    print(type(error).__name__, error.args)
print("after duplicate", connection.in_transaction, connection.execute("SELECT x FROM t").fetchall())

# A failing commit is undone too.
connection.execute("PRAGMA foreign_keys = ON")
connection.execute("CREATE TABLE child (x REFERENCES t(x) DEFERRABLE INITIALLY DEFERRED)")
try:
    with connection:
        connection.execute("INSERT INTO child VALUES (77)")
except sqlite3.IntegrityError as error:
    print(type(error).__name__, error.args)
print("after failed commit", connection.in_transaction, connection.execute("SELECT * FROM child").fetchall())
connection.close()
