//! The reader and writer of `csv`, following `Modules/_csv.c` of `CPython` 3.12.
//!
//! The private module `_csv` has the parts that look at every character. The
//! classes that people use are in `python/csv.py`.

use std::cell::{Cell, RefCell};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, Obj, Py, PyResult, Raised, attempt, bind, callback, property};
use crate::native::{NativeModule, NativeModuleKind, Value, predefined_type};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"csv",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize_classes),
};

pub(super) const CORE: NativeModule = NativeModule {
    name: c"_csv",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

const QUOTE_MINIMAL: i64 = 0;
const QUOTE_ALL: i64 = 1;
const QUOTE_NONNUMERIC: i64 = 2;
const QUOTE_NONE: i64 = 3;
const QUOTE_STRINGS: i64 = 4;
const QUOTE_NOTNULL: i64 = 5;

thread_local! {
    static TYPES: Cell<Types> = const { Cell::new(Types { dialect: 0, parser: 0 }) };
    static FIELD_LIMIT: Cell<i64> = const { Cell::new(131_072) };
}

#[derive(Clone, Copy)]
struct Types {
    dialect: ffi::py_Type,
    parser: ffi::py_Type,
}

/// A dialect. Every special character is one encoded character.
#[derive(Clone)]
struct Dialect {
    delimiter: Vec<u8>,
    quote: Option<Vec<u8>>,
    escape: Option<Vec<u8>>,
    terminator: Vec<u8>,
    quoting: i64,
    double_quote: bool,
    skip_initial_space: bool,
    strict: bool,
}

fn initialize_classes(_module: Value) {
    if let Some(module) = py_api::module(c"csv") {
        py_api::run_source(module, c"csv", include_str!("python/csv.py"));
    }
}

fn initialize(_module: Value) {
    let Some(module) = py_api::module(c"_csv") else {
        return;
    };
    py_api::run_source(module, c"_csv", "class Error(Exception): pass\n");
    let types = Types {
        dialect: py_api::new_type(
            module,
            c"Dialect",
            py_api::object_type(),
            Some(py_api::drop_state::<Dialect>),
        ),
        parser: py_api::new_type(
            module,
            c"Parser",
            py_api::object_type(),
            Some(py_api::drop_state::<Parser>),
        ),
    };
    TYPES.set(types);
    property(types.dialect, c"delimiter", dialect_delimiter);
    property(types.dialect, c"quotechar", dialect_quote);
    property(types.dialect, c"escapechar", dialect_escape);
    property(types.dialect, c"lineterminator", dialect_terminator);
    property(types.dialect, c"quoting", dialect_quoting);
    property(types.dialect, c"doublequote", dialect_double_quote);
    property(types.dialect, c"skipinitialspace", dialect_skip_space);
    property(types.dialect, c"strict", dialect_strict);
    let parser = py_api::type_object(types.parser);
    bind(parser, c"feed(self, line)", parser_feed);
    bind(parser, c"finish(self)", parser_finish);
    bind(module, c"dialect(options)", new_dialect);
    bind(module, c"parser(dialect)", new_parser);
    bind(module, c"join(dialect, row)", join);
    bind(module, c"field_size_limit(new=None)", field_size_limit);
}

fn error(message: &str) -> Raised {
    let class = py_api::module(c"_csv").and_then(|module| module.dict_attribute(c"Error"));
    let Some(class) = class else {
        return py_api::value_error(message);
    };
    match class.call(&[Py::from(message)]) {
        Ok(exception) => py_api::raise_object(exception),
        Err(raised) => raised,
    }
}

/// The length of the first character. Text is always complete.
fn character_length(text: &[u8]) -> usize {
    match text.first() {
        None => 0,
        Some(0..0x80) => 1,
        Some(0x80..0xe0) => 2,
        Some(0xe0..0xf0) => 3,
        Some(0xf0..) => 4,
    }
    .min(text.len())
}

fn characters(mut text: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let (first, rest) = text.split_at_checked(character_length(text))?;
        text = rest;
        (!first.is_empty()).then_some(first)
    })
}

/// Read an option that is one character. `Some(None)` stands for Python's None.
fn character_option(value: &Obj, name: &str, optional: bool) -> PyResult<Option<Vec<u8>>> {
    if optional && value.is_none() {
        return Ok(None);
    }
    let Some(text) = value.str_bytes() else {
        let expected = if optional { "string or None" } else { "string" };
        return Err(py_api::type_error(&format!(
            "\"{name}\" must be {expected}, not {}",
            value.type_name()
        )));
    };
    if text.is_empty() || character_length(&text) != text.len() {
        return Err(py_api::type_error(&format!(
            "\"{name}\" must be a 1-character string"
        )));
    }
    Ok(Some(text))
}

// Build a dialect from the options that have a value, by name.
callback!(new_dialect, |arguments| {
    let options = arguments.get(0)?;
    let option = |name: &str| -> PyResult<Option<Obj>> {
        // The type itself is no valid value, so it marks a missing option.
        let marker = TYPES.get().dialect;
        let missing = Py::Obj(py_api::type_object(marker));
        let value = options.call_method(c"get", &[Py::from(name), missing])?;
        Ok((value.as_type() != Some(marker)).then_some(value))
    };
    let flag =
        |name: &str, default: bool| option(name)?.map_or(Ok(default), |value| value.truthy());
    let delimiter = match option("delimiter")? {
        Some(value) => character_option(&value, "delimiter", false)?,
        None => None,
    };
    let double_quote = flag("doublequote", true)?;
    let escape = match option("escapechar")? {
        Some(value) => character_option(&value, "escapechar", true)?,
        None => None,
    };
    let terminator = match option("lineterminator")? {
        None => Some(b"\r\n".to_vec()),
        Some(value) if value.is_none() => None,
        Some(value) => Some(
            value
                .str_bytes()
                .ok_or_else(|| py_api::type_error("\"lineterminator\" must be a string"))?,
        ),
    };
    let quote = match option("quotechar")? {
        Some(value) => character_option(&value, "quotechar", true)?,
        None => Some(b"\"".to_vec()),
    };
    let quoting = match option("quoting")? {
        None if quote.is_none() => QUOTE_NONE,
        None => QUOTE_MINIMAL,
        Some(value) => value
            .value()
            .integer()
            .filter(|_| value.is(ffi::py_PredefinedType_tp_int))
            .ok_or_else(|| py_api::type_error("\"quoting\" must be an integer"))?,
    };
    let skip_initial_space = flag("skipinitialspace", false)?;
    let strict = flag("strict", false)?;
    if !(QUOTE_MINIMAL..=QUOTE_NOTNULL).contains(&quoting) {
        return Err(py_api::type_error("bad \"quoting\" value"));
    }
    if quoting != QUOTE_NONE && quote.is_none() {
        return Err(py_api::type_error(
            "quotechar must be set if quoting enabled",
        ));
    }
    let terminator = terminator.ok_or_else(|| py_api::type_error("lineterminator must be set"))?;
    Ok(Py::Obj(py_api::new_object(
        TYPES.get().dialect,
        Dialect {
            delimiter: delimiter.unwrap_or_else(|| b",".to_vec()),
            quote,
            escape,
            terminator,
            quoting,
            double_quote,
            skip_initial_space,
            strict,
        },
    )))
});

fn dialect_of(object: &Obj) -> PyResult<&Dialect> {
    if !object.is_instance(TYPES.get().dialect) {
        return Err(py_api::type_error("expected a dialect"));
    }
    // SAFETY: the check establishes the type, and only `new_dialect` creates
    // its objects.
    Ok(unsafe { object.state::<Dialect>() })
}

fn optional_text(value: Option<&Vec<u8>>) -> Py {
    value.map_or(Py::None, |text| Py::Str(text.clone()))
}

callback!(dialect_delimiter, |arguments| Ok(Py::Str(
    dialect_of(&arguments.get(0)?)?.delimiter.clone()
)));
callback!(dialect_quote, |arguments| Ok(optional_text(
    dialect_of(&arguments.get(0)?)?.quote.as_ref()
)));
callback!(dialect_escape, |arguments| Ok(optional_text(
    dialect_of(&arguments.get(0)?)?.escape.as_ref()
)));
callback!(dialect_terminator, |arguments| Ok(Py::Str(
    dialect_of(&arguments.get(0)?)?.terminator.clone()
)));
callback!(dialect_quoting, |arguments| Ok(Py::Int(
    dialect_of(&arguments.get(0)?)?.quoting
)));
callback!(dialect_double_quote, |arguments| Ok(Py::Bool(
    dialect_of(&arguments.get(0)?)?.double_quote
)));
callback!(dialect_skip_space, |arguments| Ok(Py::Bool(
    dialect_of(&arguments.get(0)?)?.skip_initial_space
)));
callback!(dialect_strict, |arguments| Ok(Py::Bool(
    dialect_of(&arguments.get(0)?)?.strict
)));

callback!(field_size_limit, |arguments| {
    let old = FIELD_LIMIT.get();
    let new = arguments.get(0)?;
    if !new.is_none() {
        let limit = new
            .value()
            .integer()
            .ok_or_else(|| py_api::type_error("limit must be an integer"))?;
        FIELD_LIMIT.set(limit);
    }
    Ok(Py::Int(old))
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    StartRecord,
    StartField,
    EscapedCharacter,
    AfterEscapedLineEnd,
    InField,
    InQuotedField,
    EscapeInQuotedField,
    QuoteInQuotedField,
    LineEnd,
}

enum Problem {
    Csv(String),
    /// Unquoted text of `QUOTE_NONNUMERIC` that has to become a float.
    Raised(Raised),
}

impl Problem {
    fn raise(self) -> Raised {
        match self {
            Self::Csv(message) => error(&message),
            Self::Raised(raised) => raised,
        }
    }
}

struct Record {
    state: State,
    fields: Vec<Py>,
    field: Vec<u8>,
    /// The characters in `field`.
    length: i64,
    numeric: bool,
}

impl Record {
    const fn new() -> Self {
        Self {
            state: State::StartRecord,
            fields: Vec::new(),
            field: Vec::new(),
            length: 0,
            numeric: false,
        }
    }
}

struct Parser {
    dialect: Dialect,
    record: RefCell<Record>,
}

callback!(new_parser, |arguments| {
    let dialect = dialect_of(&arguments.get(0)?)?.clone();
    Ok(Py::Obj(py_api::new_object(
        TYPES.get().parser,
        Parser {
            dialect,
            record: RefCell::new(Record::new()),
        },
    )))
});

fn parser_of(object: &Obj) -> PyResult<&Parser> {
    if !object.is_instance(TYPES.get().parser) {
        return Err(py_api::type_error("expected a parser"));
    }
    // SAFETY: the check establishes the type, and only `new_parser` creates
    // its objects.
    Ok(unsafe { object.state::<Parser>() })
}

// Read one line. The result is the finished row, or None when a quoted or
// escaped field continues on the next line.
callback!(parser_feed, |arguments| {
    let object = arguments.get(0)?;
    let parser = parser_of(&object)?;
    let line = arguments
        .get(1)?
        .str_bytes()
        .ok_or_else(|| py_api::type_error("a line must be a string"))?;
    // Taking the record out also forgets it when the line has an error.
    let mut record = parser.record.replace(Record::new());
    if record.state == State::StartRecord
        && let Some(fields) = plain_fields(&parser.dialect, &line)
    {
        return Ok(Py::List(fields));
    }
    for character in characters(&line) {
        record
            .process(&parser.dialect, Some(character))
            .map_err(Problem::raise)?;
    }
    record
        .process(&parser.dialect, None)
        .map_err(Problem::raise)?;
    if record.state == State::StartRecord {
        return Ok(Py::List(record.fields));
    }
    parser.record.replace(record);
    Ok(Py::None)
});

// The row that the end of the input completes, or None.
callback!(parser_finish, |arguments| {
    let object = arguments.get(0)?;
    let parser = parser_of(&object)?;
    let mut record = parser.record.replace(Record::new());
    if record.field.is_empty() && record.state != State::InQuotedField {
        return Ok(Py::None);
    }
    if parser.dialect.strict {
        return Err(error("unexpected end of data"));
    }
    record.save().map_err(Problem::raise)?;
    Ok(Py::List(record.fields))
});

/// Split a line without any character that needs the state machine.
fn plain_fields(dialect: &Dialect, line: &[u8]) -> Option<Vec<Py>> {
    let &[delimiter] = dialect.delimiter.as_slice() else {
        return None;
    };
    let end = line
        .iter()
        .rposition(|byte| !matches!(byte, b'\r' | b'\n'))
        .map_or(0, |index| index.saturating_add(1));
    let line = line.get(..end)?;
    let special = |character: &Option<Vec<u8>>| match character.as_deref() {
        None => false,
        Some([byte]) => line.contains(byte),
        Some(_) => true,
    };
    if dialect.skip_initial_space
        || dialect.quoting == QUOTE_NONNUMERIC
        || matches!(delimiter, b'\r' | b'\n')
        || i64::try_from(line.len()).map_or(true, |length| length > FIELD_LIMIT.get())
        || line.iter().any(|byte| matches!(byte, b'\r' | b'\n'))
        || special(&dialect.quote)
        || special(&dialect.escape)
    {
        return None;
    }
    if line.is_empty() {
        return Some(Vec::new());
    }
    Some(
        line.split(|&byte| byte == delimiter)
            .map(|field| Py::Str(field.to_vec()))
            .collect(),
    )
}

impl Record {
    fn save(&mut self) -> Result<(), Problem> {
        let text = Py::Str(std::mem::take(&mut self.field));
        self.length = 0;
        let field = if std::mem::take(&mut self.numeric) {
            to_float(&text).map_err(Problem::Raised)?
        } else {
            text
        };
        self.fields.push(field);
        Ok(())
    }

    fn add(&mut self, character: &[u8]) -> Result<(), Problem> {
        let limit = FIELD_LIMIT.get();
        if self.length >= limit {
            return Err(Problem::Csv(format!(
                "field larger than field limit ({limit})"
            )));
        }
        self.field.extend_from_slice(character);
        self.length = self.length.saturating_add(1);
        Ok(())
    }

    /// Save the field at the end of a line. `character` is None at the very end.
    fn end_line(&mut self, character: Option<&[u8]>) -> Result<(), Problem> {
        self.save()?;
        self.state = if character.is_none() {
            State::StartRecord
        } else {
            State::LineEnd
        };
        Ok(())
    }

    /// Handle the first character of a field.
    fn start_field(&mut self, dialect: &Dialect, character: Option<&[u8]>) -> Result<(), Problem> {
        if matches!(character, None | Some(b"\r" | b"\n")) {
            self.end_line(character)?;
        } else if dialect.quoting != QUOTE_NONE && character == dialect.quote.as_deref() {
            self.state = State::InQuotedField;
        } else if character == dialect.escape.as_deref() {
            self.numeric = dialect.quoting == QUOTE_NONNUMERIC;
            self.state = State::EscapedCharacter;
        } else if character == Some(b" ") && dialect.skip_initial_space {
            // Spaces before a field do not belong to it.
        } else if character == Some(dialect.delimiter.as_slice()) {
            self.save()?;
        } else {
            self.numeric = dialect.quoting == QUOTE_NONNUMERIC;
            self.add(character.unwrap_or_default())?;
            self.state = State::InField;
        }
        Ok(())
    }

    /// Handle one character, or the end of the line that the file gave.
    fn process(&mut self, dialect: &Dialect, character: Option<&[u8]>) -> Result<(), Problem> {
        let ends_line = matches!(character, None | Some(b"\r" | b"\n"));
        let is_quote = dialect.quoting != QUOTE_NONE
            && character.is_some()
            && character == dialect.quote.as_deref();
        let is_escape = character.is_some() && character == dialect.escape.as_deref();
        let is_delimiter = character == Some(dialect.delimiter.as_slice());
        let written = character.unwrap_or(b"\n");
        if self.state == State::StartRecord {
            match character {
                None => return Ok(()),
                Some(_) if ends_line => {
                    self.state = State::LineEnd;
                    return Ok(());
                }
                Some(_) => self.state = State::StartField,
            }
        }
        match self.state {
            State::StartField => self.start_field(dialect, character)?,
            State::EscapedCharacter => {
                self.add(written)?;
                self.state = if ends_line && character.is_some() {
                    State::AfterEscapedLineEnd
                } else {
                    State::InField
                };
            }
            State::AfterEscapedLineEnd if character.is_none() => {}
            State::InField | State::AfterEscapedLineEnd => {
                if ends_line {
                    self.end_line(character)?;
                } else if is_escape {
                    self.state = State::EscapedCharacter;
                } else if is_delimiter {
                    self.save()?;
                    self.state = State::StartField;
                } else {
                    // CPython stays in its state after an escaped line end.
                    self.add(written)?;
                }
            }
            State::InQuotedField => {
                if character.is_none() {
                    // The field continues on the next line.
                } else if is_escape {
                    self.state = State::EscapeInQuotedField;
                } else if is_quote {
                    self.state = if dialect.double_quote {
                        State::QuoteInQuotedField
                    } else {
                        State::InField
                    };
                } else {
                    self.add(written)?;
                }
            }
            State::EscapeInQuotedField => {
                self.add(written)?;
                self.state = State::InQuotedField;
            }
            State::QuoteInQuotedField => {
                if is_quote {
                    self.add(written)?;
                    self.state = State::InQuotedField;
                } else if is_delimiter {
                    self.save()?;
                    self.state = State::StartField;
                } else if ends_line {
                    self.end_line(character)?;
                } else if dialect.strict {
                    return Err(Problem::Csv(format!(
                        "'{}' expected after '{}'",
                        String::from_utf8_lossy(&dialect.delimiter),
                        String::from_utf8_lossy(dialect.quote.as_deref().unwrap_or_default())
                    )));
                } else {
                    self.add(written)?;
                    self.state = State::InField;
                }
            }
            State::LineEnd | State::StartRecord => {
                if character.is_none() {
                    self.state = State::StartRecord;
                } else if !ends_line {
                    return Err(Problem::Csv(
                        "new-line character seen in unquoted field - do you need to open the file with newline=''?"
                            .to_owned(),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn to_float(text: &Py) -> PyResult<Py> {
    let text = py_api::Kept::build(text)?;
    let float = py_api::builtin(c"float")
        .ok_or_else(|| py_api::type_error("float is unavailable"))?
        .call(&[Py::Obj(text.get())])?;
    Ok(Py::Float(float.float()?))
}

/// A row under construction.
struct Line<'a> {
    dialect: &'a Dialect,
    output: Vec<u8>,
    count: usize,
    ends_with_null: bool,
}

// The text of one row, with its line ending.
callback!(join, |arguments| {
    let object = arguments.get(0)?;
    let dialect = dialect_of(&object)?;
    let row = arguments.get(1)?;
    let mut line = Line {
        dialect,
        output: Vec::new(),
        count: 0,
        ends_with_null: false,
    };
    let type_error = predefined_type(ffi::py_PredefinedType_tp_TypeError);
    // Only a value without an iterator is a problem of the row. Errors of its
    // items keep their type.
    let fields = if row.sequence().is_some() {
        row
    } else {
        attempt(type_error, || {
            py_api::builtin(c"iter")
                .ok_or_else(|| py_api::type_error("iter is unavailable"))?
                .call(&[row.to_py()])
        })?
        .ok_or_else(|| error(&format!("iterable expected, not {}", row.type_name())))?
    };
    let fields = py_api::Kept::new(fields);
    fields.get().for_each(|field| line.field(&field))?;
    if line.count > 0 && line.output.is_empty() {
        if dialect.quoting == QUOTE_NONE || line.ends_with_null && quotes_no_null(dialect.quoting) {
            return Err(error("single empty field record must be quoted"));
        }
        line.count = 0;
        line.append(None, true)?;
    }
    line.output.extend_from_slice(&dialect.terminator);
    Ok(Py::Str(line.output))
});

const fn quotes_no_null(quoting: i64) -> bool {
    matches!(quoting, QUOTE_STRINGS | QUOTE_NOTNULL)
}

fn is_number(value: &Obj) -> PyResult<bool> {
    if value.is(ffi::py_PredefinedType_tp_int)
        || value.is(ffi::py_PredefinedType_tp_float)
        || value.is(ffi::py_PredefinedType_tp_bool)
    {
        return Ok(true);
    }
    if value.is_str() || value.is_none() {
        return Ok(false);
    }
    for name in [c"__index__", c"__int__", c"__float__", c"__complex__"] {
        if value.lookup(name)?.is_some() {
            return Ok(true);
        }
    }
    Ok(value.type_name() == "complex")
}

impl Line<'_> {
    fn field(&mut self, field: &Obj) -> PyResult<()> {
        let quoted = match self.dialect.quoting {
            QUOTE_NONNUMERIC => !is_number(field)?,
            QUOTE_ALL => true,
            QUOTE_STRINGS => field.is_str(),
            QUOTE_NOTNULL => !field.is_none(),
            _ => false,
        };
        self.ends_with_null = field.is_none();
        if field.is_none() {
            return self.append(None, quoted);
        }
        let text = match field.str_bytes() {
            Some(text) => text,
            None => field.str()?.str_bytes().unwrap_or_default(),
        };
        self.append(Some(&text), quoted)
    }

    fn append(&mut self, field: Option<&[u8]>, mut quoted: bool) -> PyResult<()> {
        let dialect = self.dialect;
        if self.count > 0 {
            self.output.extend_from_slice(&dialect.delimiter);
        }
        let text = field.unwrap_or_default();
        if text.is_empty() && dialect.delimiter == b" " && dialect.skip_initial_space {
            if dialect.quoting == QUOTE_NONE || field.is_none() && quotes_no_null(dialect.quoting) {
                return Err(error(
                    "empty field must be quoted if delimiter is a space and skipinitialspace is true",
                ));
            }
            quoted = true;
        }
        let mut content = Vec::with_capacity(text.len());
        for character in characters(text) {
            let is_quote = Some(character) == dialect.quote.as_deref();
            let is_escape = Some(character) == dialect.escape.as_deref();
            if is_quote
                || is_escape
                || character == dialect.delimiter
                || matches!(character, b"\r" | b"\n")
                || characters(&dialect.terminator).any(|other| other == character)
            {
                let mut escaped = is_escape;
                if dialect.quoting == QUOTE_NONE {
                    escaped = true;
                } else if is_quote {
                    escaped = !dialect.double_quote;
                    if dialect.double_quote {
                        content.extend_from_slice(character);
                    }
                }
                if escaped {
                    let escape = dialect
                        .escape
                        .as_deref()
                        .ok_or_else(|| error("need to escape, but no escapechar set"))?;
                    content.extend_from_slice(escape);
                } else {
                    quoted = true;
                }
            }
            content.extend_from_slice(character);
        }
        let quote = dialect.quote.as_deref().filter(|_| quoted);
        for part in [
            quote.unwrap_or_default(),
            &content,
            quote.unwrap_or_default(),
        ] {
            self.output.extend_from_slice(part);
        }
        self.count = self.count.saturating_add(1);
        Ok(())
    }
}
