# behaviour: sqlite3.Connection.execute.opens-a-transaction-before-changes
# behaviour: sqlite3.Connection.rollback.discards-uncommitted-changes
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
print(repr(connection.isolation_level), connection.in_transaction)
connection.execute("CREATE TABLE item (name TEXT PRIMARY KEY, amount INTEGER)")
print("create", connection.in_transaction)
connection.execute("SELECT * FROM item")
print("select", connection.in_transaction)

for statement in (
    "INSERT INTO item VALUES ('a', 1)",
    "  -- a comment\n /* and another */ insert into item values ('b', 2)",
    "UPDATE item SET amount = 5 WHERE name = 'none'",
    "DELETE FROM item WHERE name = 'none'",
    "REPLACE INTO item VALUES ('c', 3)",
    "WITH source AS (SELECT 'd', 4) INSERT INTO item SELECT * FROM source",
):
    connection.execute(statement)
    print(statement.split()[0], connection.in_transaction)
    connection.rollback()
    print("rolled back", connection.in_transaction, connection.execute("SELECT * FROM item").fetchall())

connection.execute("INSERT INTO item VALUES ('e', 5)")
connection.commit()
connection.execute("INSERT INTO item VALUES ('f', 6)")
connection.execute("CREATE TABLE other (x)")
print("create keeps it open", connection.in_transaction)
connection.rollback()
print(connection.execute("SELECT * FROM item ORDER BY name").fetchall())
connection.commit()
connection.rollback()
print("nothing to do", connection.in_transaction)
connection.close()
