# behaviour: csv.register_dialect.names-a-set-of-options
# behaviour: csv.Dialect.can-be-subclassed
import csv
import io


class Pipes(csv.Dialect):
    delimiter = "|"
    quotechar = "'"
    lineterminator = "\n"
    quoting = csv.QUOTE_MINIMAL
    doublequote = True
    skipinitialspace = True


csv.register_dialect("pipes", Pipes)
csv.register_dialect("semi", delimiter=";", quoting=csv.QUOTE_ALL)
csv.register_dialect("semi2", "semi", lineterminator="!")
print(csv.list_dialects())
for dialect in ("excel", "excel-tab", "unix", "pipes", "semi", "semi2", Pipes, Pipes(), csv.excel_tab):
    output = io.StringIO()
    writer = csv.writer(output, dialect)
    writer.writerow(["a", "b|c", "d'e", 1])
    used = writer.dialect
    print(repr(output.getvalue()), repr(used.delimiter), used.quotechar, used.escapechar, used.quoting, used.strict)
print(list(csv.reader(["a| 'b|c'"], dialect="pipes")), list(csv.reader(["a;b"], "excel", delimiter=";")))
csv.unregister_dialect("semi")
for action in (lambda: csv.get_dialect("semi"), lambda: csv.unregister_dialect("semi"), lambda: csv.reader([], "none"), csv.Dialect):
    try:
        action()
    except csv.Error as error:
        print(type(error).__name__, error)
try:
    csv.register_dialect(1)
except TypeError as error:
    print(type(error).__name__, error)
