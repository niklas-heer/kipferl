# behaviour: csv.Sniffer.finds-the-dialect
# behaviour: csv.Sniffer.finds-a-header
import csv

SAMPLES = [
    "name;age\nann;3\nbob;14\n", "a\tb\tc\n1\t2\t3\n", "x, y, z\n1, 2, 3\n4, 5, 6\n",
    '"a","b"\n"c,d","e""f"\n', "'a'|'b'\n'c'|'d'\n", "1:2:3\n4:5:6\n",
]
for sample in SAMPLES:
    dialect = csv.Sniffer().sniff(sample)
    print(repr(dialect.delimiter), dialect.quotechar, dialect.doublequote, bool(dialect.skipinitialspace))
    print("   ", list(csv.reader(sample.splitlines(), dialect)), csv.Sniffer().has_header(sample))
print(repr(csv.Sniffer().sniff("a;b,c\nd;e,f\n", delimiters=",").delimiter))
try:
    csv.Sniffer().sniff("")
except csv.Error as error:
    print(type(error).__name__, error)
