# behaviour: sqlite3.Connection.isolation_level.none-means-autocommit
# profiles: full
import os
import sqlite3

connection = sqlite3.connect("data.db", isolation_level=None)
print(connection.isolation_level)
connection.execute("CREATE TABLE t (x)")
connection.execute("INSERT INTO t VALUES (1)")
print("autocommit", connection.in_transaction)
connection.rollback()
connection.execute("BEGIN")
connection.execute("INSERT INTO t VALUES (2)")
print("explicit", connection.in_transaction)
connection.rollback()
connection.close()

connection = sqlite3.connect("data.db")
print(connection.execute("SELECT x FROM t").fetchall())
for level in ("deferred", "IMMEDIATE", "Exclusive", ""):
    connection.isolation_level = level
    connection.execute("INSERT INTO t VALUES (3)")
    print(repr(connection.isolation_level), connection.in_transaction)
    connection.rollback()

connection.execute("INSERT INTO t VALUES (4)")
connection.isolation_level = None
print("setting None commits", connection.in_transaction)
connection.close()

connection = sqlite3.connect("data.db")
print(connection.execute("SELECT x FROM t").fetchall())
connection.close()

try:
    sqlite3.connect("data.db", isolation_level="SERIAL")
except ValueError as error:
    print(type(error).__name__, error.args)
try:
    sqlite3.connect("data.db", isolation_level=5)
except TypeError as error:
    print(type(error).__name__, error.args)
os.remove("data.db")
