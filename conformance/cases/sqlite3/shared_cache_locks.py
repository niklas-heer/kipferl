# behaviour: sqlite3.connect.locks-tables-of-a-shared-database
# behaviour: sqlite3.connect.drops-a-shared-database-with-its-last-connection
# profiles: full
import os
import sqlite3


def connect(name, **options):
    return sqlite3.connect(name, uri=True, **options)


first = connect("file:one?mode=memory&cache=shared")
second = connect("file:one?mode=memory&cache=shared", timeout=0)
other = connect("file:two?mode=memory&cache=shared")
private = connect("file:one?mode=memory&cache=private")
first.execute("CREATE TABLE t (x)")
first.commit()
first.execute("INSERT INTO t VALUES (1)")
for query in ("SELECT x FROM t", "INSERT INTO t VALUES (2)"):
    try:
        print(second.execute(query).fetchall())
    except sqlite3.OperationalError as error:
        print(type(error).__name__, error)
second.execute("PRAGMA read_uncommitted = 1")
print(second.execute("SELECT x FROM t").fetchall())
first.rollback()
print(second.execute("SELECT x FROM t").fetchall())
for connection in (other, private):
    print(connection.execute("SELECT name FROM sqlite_master").fetchall())
    connection.close()
first.close()
print(second.execute("SELECT count(*) FROM sqlite_master").fetchone())
second.close()
again = connect("file:one?mode=memory&cache=shared")
print(again.execute("SELECT count(*) FROM sqlite_master").fetchone())
again.close()
memory = [connect("file::memory:?cache=shared"), connect("file::memory:?cache=shared")]
memory[0].execute("CREATE TABLE m (x)")
print(memory[1].execute("SELECT name FROM sqlite_master").fetchall())
for connection in memory:
    connection.close()
files = [connect("file:data.db?cache=shared"), connect("file:data.db?cache=shared")]
files[0].executescript("CREATE TABLE f (x); INSERT INTO f VALUES (7);")
print(files[1].execute("SELECT x FROM f").fetchall())
for connection in files:
    connection.close()
os.remove("data.db")
