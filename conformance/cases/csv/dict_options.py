# behaviour: csv.DictReader.options-as-keywords
# behaviour: csv.DictWriter.options-as-keywords
# behaviour: csv.DictWriter.accepts-an-iterator-of-field-names
# behaviour: csv.DictWriter.extrasaction-ignores-case
import csv
import io

print(list(csv.DictReader(["a;b", "1;'2;3'"], delimiter=";", quotechar="'")))
print(list(csv.DictReader(["a\tb", "1\t2"], dialect="excel-tab")))
reader = csv.DictReader(["1,2,3", "", "4"], fieldnames=(name for name in "ab"), restkey="more", restval="-")
print(reader.fieldnames, list(reader), reader.line_num)
output = io.StringIO()
writer = csv.DictWriter(output, (name for name in ("x", "y")), delimiter=";", lineterminator="\n", quoting=csv.QUOTE_ALL)
writer.writeheader()
writer.writerows([{"x": 1, "y": "a;b"}, {"y": 2}])
writer = csv.DictWriter(output, ["x"], extrasaction="IGNORE", dialect="unix")
writer.writerow({"x": 1, "z": 2})
print(repr(output.getvalue()), writer.fieldnames, writer.extrasaction)
try:
    csv.DictWriter(output, ["x"], extrasaction="drop")
except ValueError as error:
    print(type(error).__name__, error)
for make in (csv.DictReader, csv.DictWriter):
    try:
        make(io.StringIO(), ["x"], delimiter="::")
    except TypeError as error:
        print(type(error).__name__, error)
