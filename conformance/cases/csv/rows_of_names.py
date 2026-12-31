# behaviour: csv.DictWriter.writeheader.writes-the-names-once
# behaviour: csv.DictWriter.writerow.refuses-unknown-names
# behaviour: csv.DictReader.fieldnames.comes-from-the-first-row
# behaviour: csv.Writer.writerow.quotes-only-what-needs-it
# behaviour: csv.Writer.writerows.writes-every-row
# behaviour: csv.Reader.__next__.gives-one-row-at-a-time
# behaviour: csv.Error.is-raised-for-wrong-input
import csv
import io

out = io.StringIO()
writer = csv.DictWriter(out, fieldnames=["name", "size"])
print(writer.writeheader(), writer.writerow({"name": "a,b", "size": 1}), writer.writerow({"size": None}))
try:
    writer.writerow({"name": "x", "other": 1})
except ValueError as error:
    print(error)
print(repr(out.getvalue()))
reader = csv.DictReader(io.StringIO(out.getvalue()))
print(reader.fieldnames, list(reader), csv.DictReader(io.StringIO("")).fieldnames)
plain = io.StringIO()
rows = csv.writer(plain)
print(rows.writerow(["a", 1, 2.5, None, True, 'say "hi"', "two\nlines", " x "]), rows.writerow([]), rows.writerow([""]))
print(rows.writerows([[1, 2], ("a", "b")]), repr(plain.getvalue()))
lines = csv.reader(io.StringIO('a,"b\nc"\n\nlast\n'))
print(next(lines), lines.line_num, next(lines), next(lines), next(lines, "end"))
for action in (lambda: rows.writerow(5), lambda: next(csv.reader(['"open'], strict=True)), lambda: next(csv.reader([b"a"]))):
    try:
        action()
    except csv.Error as error:
        print(type(error) is csv.Error, error)
