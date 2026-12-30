# behaviour: sqlite3.Row.reads-columns-by-index-and-by-name
# profiles: full
import sqlite3

connection = sqlite3.connect(":memory:")
connection.row_factory = sqlite3.Row
row = connection.execute("SELECT 1 AS Name, 'x' AS b, NULL AS b, 2.5 AS 'größe'").fetchone()
print(type(row).__name__, row.keys(), len(row), bool(row))
print(row[0], row[-1], row[1:3], row["Name"], row["NAME"], row["b"], row["größe"])
print(list(row), tuple(row), "x" in row, "Name" in row, dict(row))
name, *rest = row
print(name, rest)
for key in (4, -5, "missing", "GRößE", 1.0, None):
    try:
        print(row[key])
    except IndexError as error:
        print(repr(key), type(error).__name__, error.args)

same = connection.execute("SELECT 1 AS Name, 'x' AS b, NULL AS b, 2.5 AS 'größe'").fetchone()
other_names = connection.execute("SELECT 1 AS id, 'x' AS b, NULL AS b, 2.5 AS 'größe'").fetchone()
other_values = connection.execute("SELECT 2 AS Name, 'x' AS b, NULL AS b, 2.5 AS 'größe'").fetchone()
print(row == same, row != same, row == other_names, row == other_values, row == tuple(row))
print(hash(row) == hash(same), len({row, same, other_names}))

cursor = connection.execute("SELECT 5 AS five UNION SELECT 6")
print([item["five"] for item in cursor])
print([item.keys() for item in connection.execute("SELECT 1 AS a, 2 AS c")])
print(sqlite3.Row(connection.execute("SELECT 1 AS a"), (7,))["A"])
for arguments in ((5, (1,)), (cursor, [1])):
    try:
        print(sqlite3.Row(*arguments))
    except TypeError as error:
        print(type(error).__name__, error.args)
connection.close()
