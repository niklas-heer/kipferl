# behaviour: sqlite3.connect.attaches-a-shared-database-in-memory
# profiles: full
# known-failure: ATTACH with cache=shared opens a separate empty database, share one connection or attach a file
# known-signature: stdout line 1: expected "[('t',)]", got '[]'
import sqlite3

URI = "file:attached?mode=memory&cache=shared"
connections = [sqlite3.connect("file::memory:", uri=True) for _ in range(2)]
for connection in connections:
    connection.execute("ATTACH ? AS other", (URI,))
connections[0].execute("CREATE TABLE other.t (x)")
connections[0].commit()
print(connections[1].execute("SELECT name FROM other.sqlite_master").fetchall())
for connection in connections:
    connection.close()
