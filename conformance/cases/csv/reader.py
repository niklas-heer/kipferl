# behaviour: csv.reader.removes-line-ends-and-joins-quoted-lines
# behaviour: csv.DictReader.handles-short-and-long-rows
import csv
import io

for text in (
    "a,b\r\nc,d\r\n", "a,b\nc,d", 'a,"x\ny"\nc,d\n', 'a,"x ""q"" y",\n\nz\n', '"a"b,c"d"\n', '"a', '"a\n', '"a""\nb",\r\n',
    ",\n", '""\n', ' "a", b \n', '"a,b"\r\n"c"\r\n',
):
    print(repr(text), list(csv.reader(io.StringIO(text, newline=""))))
print(list(csv.reader([""])), list(csv.reader(["a,b", 'c,"d'])))
for lines in (["a,b\nc"], ['"a"\nb'], [b"a"]):
    try:
        print(list(csv.reader(lines)))
    except csv.Error as error:
        print(error)
reader = csv.reader(io.StringIO('h\n"x\ny"\n'))
print(next(reader), reader.line_num, next(reader), reader.line_num)
rows = csv.DictReader(io.StringIO("a,b\n1,2,3\n4\n\n5,6\n"))
print(rows.fieldnames, list(rows))
print(list(csv.DictReader(["1,2,3", "4"], ["a", "b"], restkey="more", restval="-")))
