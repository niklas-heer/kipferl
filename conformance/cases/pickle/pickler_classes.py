# behaviour: pickle.Pickler.keeps-its-memo-between-calls
# behaviour: pickle.Pickler.asks-its-own-hooks
# behaviour: pickle.Unpickler.asks-its-own-hooks
import copyreg
import io
import pickle


class Row:
    def __init__(self, number):
        self.number = number


class Other:
    pass


file = io.BytesIO()
pickler = pickle.Pickler(file)
shared = ["shared"]
pickler.dump(shared)
pickler.dump(shared)
pickler.clear_memo()
pickler.dump(shared)
print(file.getvalue())
file.seek(0)
reader = pickle.Unpickler(file)
first, second = reader.load(), reader.load()
print(first is second, reader.load() is first)


class ById(pickle.Pickler):
    def persistent_id(self, value):
        return f"row {value.number}" if isinstance(value, Row) else None


class FromId(pickle.Unpickler):
    def persistent_load(self, name):
        return "loaded", name

    def find_class(self, module, name):
        if module != "__main__":
            raise pickle.UnpicklingError(f"{module}.{name} is forbidden")
        return super().find_class(module, name)


for protocol in range(6):
    file = io.BytesIO()
    ById(file, protocol).dump([Row(5), {"key": Row(6)}, Other])
    print(file.getvalue())
    print(FromId(io.BytesIO(file.getvalue())).load())
    try:
        pickle.loads(file.getvalue())
    except pickle.UnpicklingError as error:
        print(error)
for data in (b"cbuiltins\neval\n(V1+1\ntR.", b"\x80\x04\x8c\x02os\x8c\x06system\x93\x8c\x02id\x85R."):
    try:
        FromId(io.BytesIO(data)).load()
    except pickle.UnpicklingError as error:
        print(error)


class Overrides(pickle.Pickler):
    def reducer_override(self, value):
        if isinstance(value, Row):
            return str, ("row",)
        return "Other" if value is Other else NotImplemented


class OwnTable(pickle.Pickler):
    dispatch_table = copyreg.dispatch_table.copy()
    dispatch_table[Row] = lambda row: (int, (str(row.number),))


for kind in (Overrides, OwnTable):
    file = io.BytesIO()
    kind(file).dump([Row(7), Other, {2}])
    print(kind.__name__, pickle.loads(file.getvalue()))


class NoSetup(pickle.Pickler):
    def __init__(self):
        pass


class NoReader(pickle.Unpickler):
    def __init__(self):
        pass


try:
    NoSetup().dump(1)
except pickle.PicklingError as error:
    print(error)
try:
    NoReader().load()
except pickle.UnpicklingError as error:
    print(error)
print(issubclass(pickle.PicklingError, pickle.PickleError), issubclass(pickle.UnpicklingError, pickle.PickleError))
print(pickle.HIGHEST_PROTOCOL, pickle.DEFAULT_PROTOCOL)
