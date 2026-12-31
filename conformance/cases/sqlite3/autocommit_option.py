# behaviour: sqlite3.connect.autocommit-option-controls-transactions
# profiles: full
# known-failure: connect() rejects autocommit=True and False with NotSupportedError
# known-signature: sqlite3.NotSupportedError: Kipferl does not support the autocommit option of connect(), use isolation_level=None
# known-when: a call passes the autocommit option
# known-words: autocommit
import sqlite3

connection = sqlite3.connect(":memory:", autocommit=True)
connection.execute("CREATE TABLE t (x)")
connection.execute("INSERT INTO t VALUES (1)")
print(connection.autocommit, connection.in_transaction)
connection.close()
