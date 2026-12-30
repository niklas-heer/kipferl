# behaviour: sqlite3.connect.leaves-foreign-keys-off
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
print(connection.execute("PRAGMA foreign_keys").fetchone())
connection.execute("CREATE TABLE parent (x PRIMARY KEY)")
connection.execute("CREATE TABLE child (x REFERENCES parent(x) ON DELETE CASCADE)")
connection.execute("INSERT INTO parent VALUES (1)")
connection.execute("INSERT INTO child VALUES (1)")
connection.execute("INSERT INTO child VALUES (2)")
connection.execute("DELETE FROM parent")
print(connection.execute("SELECT x FROM child").fetchall())
connection.close()
