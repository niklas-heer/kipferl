use crate::native::{NativeModule, NativeModuleKind, Value, execute_module};

const COMPATIBILITY_SOURCE: &str = r#"
QUOTE_MINIMAL = 0
QUOTE_ALL = 1
QUOTE_NONNUMERIC = 2
QUOTE_NONE = 3


class Error(Exception):
    pass


class reader:
    def __init__(self, csvfile):
        self._lines = iter(csvfile)
        self.line_num = 0

    def __iter__(self):
        return self

    def _next_line(self):
        line = next(self._lines)
        if not isinstance(line, str):
            raise Error(f"iterator should return strings, not {type(line).__name__} (the file should be opened in text mode)")
        self.line_num += 1
        return line

    def __next__(self):
        line = self._next_line()
        if '"' not in line:
            line = line.rstrip("\r\n")
            if "\n" in line or "\r" in line:
                raise Error("new-line character seen in unquoted field - do you need to open the file with newline=''?")
            return line.split(",") if line else []
        # A quoted field can continue on the next lines.
        fields = []
        field = []
        state = "start"
        while True:
            for char in line:
                if state == "quoted":
                    if char == '"':
                        state = "quote"
                    else:
                        field.append(char)
                elif state == "end":
                    if char not in "\r\n":
                        raise Error("new-line character seen in unquoted field - do you need to open the file with newline=''?")
                elif char == '"' and state == "start":
                    state = "quoted"
                elif char == '"' and state == "quote":
                    field.append(char)
                    state = "quoted"
                elif char == ",":
                    fields.append("".join(field))
                    field = []
                    state = "start"
                elif char in "\r\n":
                    state = "end"
                else:
                    field.append(char)
                    state = "field"
            if state == "quoted":
                try:
                    line = self._next_line()
                    continue
                except StopIteration:
                    pass
            fields.append("".join(field))
            return fields


def _rust_csv_field(value):
    value = "" if value is None else str(value)
    if ',' in value or '"' in value or '\n' in value or '\r' in value:
        return '"' + value.replace('"', '""') + '"'
    return value


class writer:
    def __init__(self, output):
        self._output = output

    def writerow(self, row):
        fields = []
        for value in row:
            fields.append(_rust_csv_field(value))
        # A lone empty field needs quotes, or it reads back as an empty row.
        if fields == [""]:
            fields = ['""']
        return self._output.write(",".join(fields) + "\r\n")

    def writerows(self, rows):
        for row in rows:
            self.writerow(row)


class DictReader:
    def __init__(self, data, fieldnames=None, restkey=None, restval=None):
        self.reader = reader(data)
        self._fieldnames = fieldnames
        self.restkey = restkey
        self.restval = restval

    @property
    def line_num(self):
        return self.reader.line_num

    @property
    def fieldnames(self):
        if self._fieldnames is None:
            try:
                self._fieldnames = next(self.reader)
            except StopIteration:
                pass
        return self._fieldnames

    def __iter__(self):
        return self

    def __next__(self):
        names = self.fieldnames
        row = next(self.reader)
        while row == []:
            row = next(self.reader)
        value = dict(zip(names, row))
        if len(row) > len(names):
            value[self.restkey] = row[len(names):]
        for name in names[len(row):]:
            value[name] = self.restval
        return value


class DictWriter:
    def __init__(self, output, fieldnames, restval="", extrasaction="raise"):
        if extrasaction not in ("raise", "ignore"):
            raise ValueError(f"extrasaction ({extrasaction}) must be 'raise' or 'ignore'")
        self._writer = writer(output)
        self.fieldnames = fieldnames
        self.restval = restval
        self.extrasaction = extrasaction

    def writeheader(self):
        return self._writer.writerow(self.fieldnames)

    def writerow(self, row):
        if self.extrasaction == "raise":
            wrong = [repr(name) for name in row if name not in self.fieldnames]
            if wrong:
                raise ValueError("dict contains fields not in fieldnames: " + ", ".join(wrong))
        values = []
        for field in self.fieldnames:
            if field in row:
                values.append(row[field])
            else:
                values.append(self.restval)
        return self._writer.writerow(values)

    def writerows(self, rows):
        for row in rows:
            self.writerow(row)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"csv",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_module(module, COMPATIBILITY_SOURCE),
        "embedded csv compatibility layer failed"
    );
}
