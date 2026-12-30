# behaviour: csv.reader.options-as-keywords
# behaviour: csv.writer.options-as-keywords
import csv
import io

ROWS = [["a", "b c", "d;e", 'f"g', "h\ni", "", None, 1, 2.5, "j,k"], ["é", " lead", "tail ", "'q'"]]


def both(rows, **options):
    output = io.StringIO()
    csv.writer(output, **options).writerows(rows)
    text = output.getvalue()
    print(options, repr(text))
    print("   ", list(csv.reader(io.StringIO(text, newline=""), **options)))


both(ROWS)
both(ROWS, delimiter=";")
both(ROWS, delimiter="\t", lineterminator="\n")
both(ROWS, delimiter="→", quotechar="«")
both(ROWS, quotechar="'")
both(ROWS, doublequote=False, escapechar="\\")
both(ROWS, quoting=csv.QUOTE_ALL)
both(ROWS, quoting=csv.QUOTE_NONE, escapechar="\\", quotechar=None)
both(ROWS, quoting=csv.QUOTE_STRINGS)
both(ROWS, quoting=csv.QUOTE_NOTNULL)
both([["a", 1, 2.5]], quoting=csv.QUOTE_NONNUMERIC)
both([["a", " b"]], skipinitialspace=True, delimiter=" ")
print(list(csv.reader(["a, b,  c"], skipinitialspace=True)), list(csv.reader(["a|b,c", ""], delimiter="|")))
print(list(csv.reader(['a\\,b,"c\\"d"', "e\\"], escapechar="\\")))
reader = csv.reader(['"a', 'b",c', "d"])
print(next(reader), reader.line_num, next(reader), reader.line_num)
