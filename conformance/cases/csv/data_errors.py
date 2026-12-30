# behaviour: csv.reader.strict-reports-bad-input
# behaviour: csv.writer.reports-values-it-cannot-write
# behaviour: csv.field_size_limit.limits-a-field
import csv
import io

for lines in (['"a"b,c'], ['"a', "b"], ["a,b"]):
    for strict in (False, True):
        try:
            print(lines, strict, list(csv.reader(lines, strict=strict)))
        except csv.Error as error:
            print(lines, strict, type(error).__name__, error)
for options, row in (
    ({"quoting": csv.QUOTE_NONE}, ["a,b"]),
    ({"doublequote": False}, ['a"b']),
    ({"quoting": csv.QUOTE_NONE}, [""]),
    ({}, 5),
    ({"quoting": csv.QUOTE_NOTNULL}, [None]),
):
    try:
        csv.writer(io.StringIO(), **options).writerow(row)
    except csv.Error as error:
        print(options, row, type(error).__name__, error)
try:
    list(csv.reader(["1,x"], quoting=csv.QUOTE_NONNUMERIC))
except ValueError as error:
    print(type(error).__name__, error)
print(list(csv.reader(["\\1,\"2\""], quoting=csv.QUOTE_NONNUMERIC, escapechar="\\")))
for lines in ([b"a,b"], [1], ["a\rb"]):
    try:
        list(csv.reader(lines))
    except csv.Error as error:
        print(lines, type(error).__name__, error)
print(csv.field_size_limit(5), csv.field_size_limit())
try:
    list(csv.reader(["abcdef"]))
except csv.Error as error:
    print(type(error).__name__, error)
