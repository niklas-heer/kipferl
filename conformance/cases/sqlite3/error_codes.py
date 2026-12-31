# behaviour: sqlite3.Error.has-the-code-of-sqlite
# profiles: full
# known-failure: errors of sqlite3 have no sqlite_errorcode and no sqlite_errorname
# known-about: sqlite3.Error
# known-signature: AttributeError: 'IntegrityError' object has no attribute 'sqlite_errorcode'
# known-when: the program reads the code or the name of an error
# known-words: sqlite_errorcode, sqlite_errorname
import sqlite3

connection = sqlite3.connect(":memory:")
connection.execute("CREATE TABLE t (x UNIQUE)")
connection.execute("INSERT INTO t VALUES (1)")
for statement in ("INSERT INTO t VALUES (1)", "SELECT nothing"):
    try:
        connection.execute(statement)
    except sqlite3.Error as error:
        print(type(error).__name__, error, error.sqlite_errorcode, error.sqlite_errorname)
connection.close()
