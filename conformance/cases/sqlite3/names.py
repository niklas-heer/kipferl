# behaviour: sqlite3.connect.reads-a-uri-only-when-asked
# profiles: full
import os
import pathlib
import sqlite3

for name in ("file:plain.db", b"bytes.db", pathlib.Path("path.db")):
    connection = sqlite3.connect(name, timeout=1, check_same_thread=False, cached_statements=10)
    connection.execute("CREATE TABLE t (x)")
    connection.close()
print(sorted(os.listdir(".")))

connection = sqlite3.connect("file:path.db?mode=ro", uri=True)
print(connection.execute("SELECT name FROM sqlite_master").fetchall())
try:
    connection.execute("INSERT INTO t VALUES (1)")
except sqlite3.OperationalError as error:
    print(type(error).__name__, error.args)
connection.close()
for name in sorted(os.listdir(".")):
    if name.endswith(".db"):
        os.remove(name)
