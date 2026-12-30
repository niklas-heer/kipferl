# behaviour: sqlite3.Connection.execute.raises-the-database-errors
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
connection.execute("CREATE TABLE t (x INTEGER PRIMARY KEY, y TEXT NOT NULL)")
connection.execute("INSERT INTO t VALUES (1, 'a')")
connection.commit()

for statement, values in (
    ("INSERT INTO t VALUES (?, ?)", (1, "b")),
    ("INSERT INTO t VALUES (?, ?)", (2, None)),
    ("INSERT INTO t VALUES (?, ?)", ("text", "b")),
    ("INSERT INTO t VALUES (?, ?)", (1,)),
    ("INSERT INTO t VALUES (?, ?)", (1, 2, 3)),
    ("INSERT INTO t VALUES (?, ?)", (3, {})),
    ("INSERT INTO t VALUES (?, ?)", {"x": 1}),
    ("INSERT INTO t VALUES (:x, :y)", {"x": 1}),
    ("INSERT INTO t VALUES (?, ?)", None),
    ("INSERT INTO missing VALUES (?)", (1,)),
    ("SELEC 1", ()),
    ("DELETE FROM t; DELETE FROM t", ()),
    ("COMMIT", ()),
):
    try:
        connection.execute(statement, values)
    except sqlite3.Error as error:
        print(type(error).__name__, error.args, connection.in_transaction)
    connection.rollback()

print(connection.execute("SELECT * FROM t").fetchall())
for name in (sqlite3.DatabaseError, sqlite3.InterfaceError, sqlite3.IntegrityError, sqlite3.OperationalError):
    print(name.__name__, issubclass(name, sqlite3.Error), issubclass(name, sqlite3.DatabaseError))

cursor = connection.cursor()
cursor.close()
try:
    cursor.execute("SELECT 1")
except sqlite3.ProgrammingError as error:
    print(type(error).__name__, error.args)
connection.close()
try:
    connection.commit()
except sqlite3.ProgrammingError as error:
    print(type(error).__name__, error.args)
try:
    sqlite3.connect("missing/data.db")
except sqlite3.OperationalError as error:
    print(type(error).__name__, error.args)
