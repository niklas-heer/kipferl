# behaviour: csv.Sniffer.sniff.finds-the-delimiter
import csv

for sample in ("a;b;c\n1;2;3\n", "name\tsize\nx\t1\n", "'a','b'\n'c','d'\n", "a, b, c\n1, 2, 3\n", "x|y\n1|2\n3|4\n"):
    found = csv.Sniffer().sniff(sample)
    print(repr(found.delimiter), repr(found.quotechar), found.skipinitialspace, list(csv.reader(sample.splitlines(), found)))
print(csv.Sniffer().sniff("a:b,c\nd:e,f\n", delimiters=":").delimiter)
try:
    csv.Sniffer().sniff("one\ntwo words\n\n", delimiters=";")
except csv.Error as error:
    print(error)
