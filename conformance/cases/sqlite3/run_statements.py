# behaviour: sqlite3.Connection.cursor.gives-independent-cursors
# behaviour: sqlite3.Cursor.execute.fills-in-parameters
# behaviour: sqlite3.IntegrityError.is-raised-for-broken-rules
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
cursor = connection.cursor()
print(cursor.execute("CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, size REAL)") is cursor)
for name, size in (("a", 1.5), ("b", None), ("it's", 3)):
    cursor.execute("INSERT INTO item (name, size) VALUES (?, ?)", (name, size))
    print(cursor.lastrowid, cursor.rowcount)
other = connection.cursor()
cursor.execute("SELECT name, size FROM item ORDER BY id")
print(other.execute("SELECT count(*) FROM item").fetchone(), cursor.fetchone(), cursor.fetchall(), cursor.fetchone())
print(cursor.execute("SELECT :low + 1, :text", {"low": 1, "text": "x"}).fetchall(), [column[0] for column in cursor.description])
for statement, values in (("INSERT INTO item (name) VALUES (?)", ("a",)), ("INSERT INTO item (name) VALUES (?)", (None,)), ("SELECT ?", ()), ("SELEC 1", ()), ("SELECT * FROM missing", ())):
    try:
        cursor.execute(statement, values)
    except sqlite3.Error as error:
        print(type(error) is sqlite3.IntegrityError, type(error).__name__, error)
connection.close()
