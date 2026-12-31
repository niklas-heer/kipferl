# behaviour: sqlite3.connect.detect-types-converts-columns
# profiles: full
# known-failure: connect() rejects detect_types with NotSupportedError
# known-signature: sqlite3.NotSupportedError: Kipferl does not support the detect_types option of connect()
# known-when: a call passes the detect_types option
# known-words: detect_types
import sqlite3

connection = sqlite3.connect(":memory:", detect_types=1)
sqlite3.register_converter("twice", lambda value: int(value) * 2)
connection.execute("CREATE TABLE t (x twice)")
connection.execute("INSERT INTO t VALUES (21)")
print(connection.execute("SELECT x FROM t").fetchall())
connection.close()
