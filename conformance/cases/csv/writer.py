# behaviour: csv.writer.writes-none-as-an-empty-field
# behaviour: csv.DictWriter.rejects-unknown-fields
import csv
import io

output = io.StringIO()
writer = csv.writer(output)
writer.writerow([None, 1, 1.5, True, "", "a b", "a,b", 'q"q', "n\nn", "r\rr", 1e16, " x "])
for row in ([], [""], [None], ["", ""], "ab"):
    writer.writerow(row)
writer.writerows([[1], [2, None]])
print(repr(output.getvalue()))
output = io.StringIO()
writer = csv.DictWriter(output, ["a", "b"])
writer.writeheader()
writer.writerow({"a": 1})
writer.writerow({"a": None, "b": 2})
try:
    writer.writerow({"a": 1, "z": 2})
except ValueError as error:
    print(error)
csv.DictWriter(output, ["a", "b"], restval="-", extrasaction="ignore").writerows([{"b": 1, "z": 2}])
print(repr(output.getvalue()))
