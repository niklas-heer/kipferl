use std::collections::BTreeMap;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicI16, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use kipferl_pocketpy_sys as ffi;
use rusqlite::OpenFlags;
use rusqlite::config::DbConfig;
use rusqlite::types::Value as SqlValue;

use super::random::bytearray_content;
use crate::native::{
    Arguments, NativeModule, NativeModuleKind, NativeSignature, RootFrame, Value,
    create_type_with_destructor, execute_inline_module, return_value, type_error, value_error,
};

static HANDLE_TYPE: AtomicI16 = AtomicI16::new(0);

/// The open connections by the number in their handle. The list outlives the
/// handles, because the VM runs no destructors when the program ends.
static CONNECTIONS: Mutex<BTreeMap<u64, rusqlite::Connection>> = Mutex::new(BTreeMap::new());

const MAX_RESULT_ROWS: usize = 100_000;
const MAX_RESULT_BYTES: usize = 64 * 1024 * 1024;

/// Codes for failures that `SQLite` itself does not report. `_ERRORS` in the
/// Python source maps them to exception classes.
const PROGRAMMING_ERROR: i64 = -1;
/// The message is the index of the parameter with an unsupported type.
const PARAMETER_ERROR: i64 = -2;
const NOT_SUPPORTED_ERROR: i64 = -4;
const DATA_ERROR: i64 = -3;

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"_open(database, timeout, uri)",
        callback: open,
    },
    NativeSignature {
        signature: c"_close(handle)",
        callback: close,
    },
    NativeSignature {
        signature: c"_open_count()",
        callback: open_count,
    },
    NativeSignature {
        signature: c"_close_all()",
        callback: close_all,
    },
    NativeSignature {
        signature: c"_status(handle)",
        callback: status,
    },
    NativeSignature {
        signature: c"_start(handle, sql, begin)",
        callback: start,
    },
    NativeSignature {
        signature: c"_run(handle, sql, parameters, begin)",
        callback: run,
    },
    NativeSignature {
        signature: c"_script(handle, sql)",
        callback: script,
    },
];

/// The parts of the DB-API that need no access to `SQLite`. The native functions
/// return a pair of a code and a message when `SQLite` reports an error.
#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r#"
import atexit as _atexit
import gc as _gc

# Closing undoes open transactions, as when CPython frees the connections.
# The native functions are added after this source runs, hence the lambda.
_atexit.register(lambda: _close_all())

LEGACY_TRANSACTION_CONTROL = -1
apilevel = "2.0"
paramstyle = "qmark"


class Warning(Exception):
    pass


class Error(Exception):
    pass


class InterfaceError(Error):
    pass


class DatabaseError(Error):
    pass


class InternalError(DatabaseError):
    pass


class OperationalError(DatabaseError):
    pass


class ProgrammingError(DatabaseError):
    pass


class IntegrityError(DatabaseError):
    pass


class DataError(DatabaseError):
    pass


class NotSupportedError(DatabaseError):
    pass


# Codes that are not listed raise DatabaseError.
_ERRORS = {
    -4: NotSupportedError, -3: DataError, -1: ProgrammingError,
    1: OperationalError, 2: InternalError, 3: OperationalError, 4: OperationalError,
    5: OperationalError, 6: OperationalError, 7: MemoryError, 8: OperationalError,
    9: OperationalError, 10: OperationalError, 12: InternalError, 13: OperationalError,
    14: OperationalError, 15: OperationalError, 16: OperationalError, 17: OperationalError,
    18: DataError, 19: IntegrityError, 20: IntegrityError, 21: InterfaceError,
    25: InterfaceError,
}


def _check(result):
    if isinstance(result, tuple) and len(result) == 2:
        raise _ERRORS.get(result[0], DatabaseError)(result[1])
    return result


def _begin_statement(level):
    if level is None:
        return None
    if not isinstance(level, str):
        raise TypeError("isolation_level must be str or None")
    if level.upper() not in ("", "DEFERRED", "IMMEDIATE", "EXCLUSIVE"):
        raise ValueError("isolation_level string must be '', 'DEFERRED', 'IMMEDIATE', or 'EXCLUSIVE'")
    return "BEGIN " + level.upper()


def _database_name(database):
    if hasattr(database, "__fspath__"):
        database = database.__fspath__()
    if isinstance(database, bytes):
        database = database.decode()
    if not isinstance(database, str):
        raise TypeError(f"expected str, bytes or os.PathLike object, not {type(database).__name__}")
    return database


class Connection:
    def __init__(self, database, timeout=5.0, detect_types=0, isolation_level="", check_same_thread=True, factory=None, cached_statements=128, uri=False, autocommit=LEGACY_TRANSACTION_CONTROL):
        # check_same_thread, factory and cached_statements need no work here:
        # connect() calls the factory, and the other two change no result.
        self._handle = None
        database = _database_name(database)
        if not isinstance(timeout, (int, float)):
            raise TypeError(f"must be real number, not {type(timeout).__name__}")
        self._begin = _begin_statement(isolation_level)
        if detect_types != 0:
            raise NotSupportedError("Kipferl does not support the detect_types option of connect()")
        if autocommit is True or autocommit is False:
            raise NotSupportedError("Kipferl does not support the autocommit option of connect(), use isolation_level=None")
        if autocommit != LEGACY_TRANSACTION_CONTROL:
            raise ValueError("autocommit must be True, False, or sqlite3.LEGACY_TRANSACTION_CONTROL")
        self.row_factory = None
        if _open_count():
            # CPython closes a connection with its last reference. Look for
            # such connections here, because they may still hold a lock.
            _gc.collect()
        self._handle = _check(_open(database, float(timeout), bool(uri)))

    def _open_handle(self):
        if self._handle is None:
            raise ProgrammingError("Cannot operate on a closed database.")
        return self._handle

    @property
    def in_transaction(self):
        return _status(self._open_handle())[0]

    @property
    def total_changes(self):
        return _status(self._open_handle())[1]

    @property
    def autocommit(self):
        self._open_handle()
        return LEGACY_TRANSACTION_CONTROL

    @autocommit.setter
    def autocommit(self, value):
        self._open_handle()
        raise NotSupportedError("Kipferl does not support Connection.autocommit, use isolation_level = None")

    @property
    def text_factory(self):
        self._open_handle()
        return str

    @text_factory.setter
    def text_factory(self, value):
        self._open_handle()
        if value is not str:
            raise NotSupportedError("Kipferl does not support Connection.text_factory")

    @property
    def isolation_level(self):
        self._open_handle()
        return None if self._begin is None else self._begin[6:]

    @isolation_level.setter
    def isolation_level(self, level):
        self._open_handle()
        begin = _begin_statement(level)
        if begin is None:
            self.commit()
        self._begin = begin

    def cursor(self, factory=None):
        self._open_handle()
        cursor = Cursor(self) if factory is None else factory(self)
        if self.row_factory is not None:
            cursor.row_factory = self.row_factory
        return cursor

    def execute(self, sql, parameters=()):
        return self.cursor().execute(sql, parameters)

    def executemany(self, sql, parameters):
        return self.cursor().executemany(sql, parameters)

    def executescript(self, sql_script):
        return self.cursor().executescript(sql_script)

    def _end(self, statement):
        handle = self._open_handle()
        if _status(handle)[0]:
            _check(_script(handle, statement))

    def commit(self):
        self._end("COMMIT")

    def rollback(self):
        self._end("ROLLBACK")

    def close(self):
        # SQLite rolls back an open transaction when the connection closes.
        if self._handle is not None:
            _close(self._handle)
            self._handle = None

    def __enter__(self):
        self._open_handle()
        return self

    def __exit__(self, exc_type, exc_value, traceback):
        if exc_type is not None:
            self.rollback()
            return False
        try:
            self.commit()
        except Error:
            self.rollback()
            raise
        return False


class Cursor:
    def __init__(self, connection):
        if not isinstance(connection, Connection):
            raise TypeError(f"Cursor() argument 1 must be sqlite3.Connection, not {type(connection).__name__}")
        self.connection = connection
        self.arraysize = 1
        self.row_factory = None
        self.lastrowid = None
        self._closed = False
        self._reset()

    def _reset(self):
        self.description = None
        self.rowcount = -1
        self._rows = []
        self._index = 0

    def _open_handle(self):
        if self._closed:
            raise ProgrammingError("Cannot operate on a closed cursor.")
        return self.connection._open_handle()

    def _parameters(self, parameters):
        if isinstance(parameters, (tuple, list, dict)):
            return parameters
        if not hasattr(parameters, "__getitem__") or not hasattr(parameters, "__len__"):
            raise ProgrammingError("parameters are of unsupported type")
        return [parameters[index] for index in range(len(parameters))]

    def _run(self, handle, sql, parameters, begin):
        parameters = self._parameters(parameters)
        result = _run(handle, sql, parameters, begin)
        if len(result) == 3:
            index, name = result[1:]
            value = parameters[name if isinstance(parameters, dict) else index]
            raise ProgrammingError(f"Error binding parameter {index + 1}: type '{type(value).__name__}' is not supported")
        return _check(result)

    def execute(self, sql, parameters=()):
        if not isinstance(sql, str):
            raise TypeError(f"execute() argument 1 must be str, not {type(sql).__name__}")
        handle = self._open_handle()
        self._reset()
        begin = self.connection._begin
        if not isinstance(parameters, (tuple, list, dict)):
            # A wrong container fails after the transaction started.
            _check(_start(handle, sql, begin))
        is_change, columns, rows, changes, self.lastrowid = self._run(handle, sql, parameters, begin)
        if columns:
            self.description = tuple([(name, None, None, None, None, None, None) for name in columns])
        self._rows = rows
        self.rowcount = changes if is_change else -1
        return self

    def executemany(self, sql, parameters):
        if not isinstance(sql, str):
            raise TypeError(f"executemany() argument 1 must be str, not {type(sql).__name__}")
        handle = self._open_handle()
        self._reset()
        parameters = iter(parameters)
        is_change, read_only = _check(_start(handle, sql, self.connection._begin))[:2]
        if read_only:
            raise ProgrammingError("executemany() can only execute DML statements.")
        count = 0
        for values in parameters:
            result = self._run(handle, sql, values, None)
            if result[1]:
                raise NotSupportedError("Kipferl does not support executemany() with RETURNING")
            count += result[3]
        self.rowcount = count if is_change else -1
        return self

    def executescript(self, sql_script):
        if not isinstance(sql_script, str):
            raise TypeError(f"executescript() argument must be str, not {type(sql_script).__name__}")
        handle = self._open_handle()
        self.connection.commit()
        _check(_script(handle, sql_script))
        return self

    def _row(self, row):
        return row if self.row_factory is None else self.row_factory(self, row)

    def fetchone(self):
        self._open_handle()
        if self._index >= len(self._rows):
            return None
        row = self._rows[self._index]
        self._index += 1
        return self._row(row)

    def fetchmany(self, size=None):
        self._open_handle()
        size = self.arraysize if size is None else size
        # CPython reads everything for 0 and for negative numbers.
        end = len(self._rows) if size <= 0 else min(self._index + size, len(self._rows))
        rows = self._rows[self._index:end]
        self._index = end
        return rows if self.row_factory is None else [self.row_factory(self, row) for row in rows]

    def fetchall(self):
        return self.fetchmany(0)

    def __iter__(self):
        return self

    def __next__(self):
        self._open_handle()
        if self._index >= len(self._rows):
            raise StopIteration
        row = self._rows[self._index]
        self._index += 1
        return self._row(row)

    def close(self):
        self.connection._open_handle()
        self._closed = True
        self._rows = []


def _fold(name):
    # As in CPython, only names without other letters than ASCII ignore the case.
    return name.lower() if name.isascii() else name


class Row:
    def __init__(self, cursor, data):
        if not isinstance(cursor, Cursor):
            raise TypeError(f"Row() argument 1 must be sqlite3.Cursor, not {type(cursor).__name__}")
        if not isinstance(data, tuple):
            raise TypeError(f"Row() argument 2 must be tuple, not {type(data).__name__}")
        self._description = cursor.description or ()
        self._data = data

    def keys(self):
        return [column[0] for column in self._description]

    def __getitem__(self, key):
        if isinstance(key, slice):
            return self._data[key]
        if isinstance(key, int):
            if key < -len(self._data) or key >= len(self._data):
                raise IndexError("tuple index out of range")
            return self._data[key]
        if not isinstance(key, str):
            raise IndexError("Index must be int or string")
        folded = _fold(key)
        for index in range(len(self._description)):
            if _fold(self._description[index][0]) == folded:
                return self._data[index]
        raise IndexError("No item with that key")

    def __len__(self):
        return len(self._data)

    def __iter__(self):
        return iter(self._data)

    def __contains__(self, value):
        return value in self._data

    def __eq__(self, other):
        if not isinstance(other, Row):
            return NotImplemented
        return self._description == other._description and self._data == other._data

    def __ne__(self, other):
        equal = self.__eq__(other)
        return equal if equal is NotImplemented else not equal

    def __hash__(self):
        return hash((self._description, self._data))


def connect(database, timeout=5.0, detect_types=0, isolation_level="", check_same_thread=True, factory=None, cached_statements=128, uri=False, autocommit=LEGACY_TRANSACTION_CONTROL):
    if factory is None:
        factory = Connection
    return factory(database, timeout, detect_types, isolation_level, check_same_thread, factory, cached_statements, uri, autocommit=autocommit)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"sqlite3",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

#[derive(Clone, Copy)]
#[repr(C)]
struct HandleState {
    number: u64,
}

fn connections() -> MutexGuard<'static, BTreeMap<u64, rusqlite::Connection>> {
    CONNECTIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Failure {
    code: i64,
    message: String,
    /// The parameter that has a type without an `SQLite` form.
    parameter: Option<(usize, Option<String>)>,
}

impl Failure {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            parameter: None,
        }
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::SqliteFailure(error, message) => {
                let message = message.unwrap_or_else(|| error.to_string());
                Self::new(i64::from(error.extended_code & 0xff), message)
            }
            rusqlite::Error::SqlInputError { error, msg, .. } => {
                Self::new(i64::from(error.extended_code & 0xff), msg)
            }
            rusqlite::Error::MultipleStatement => Self::new(
                PROGRAMMING_ERROR,
                "You can only execute one statement at a time.",
            ),
            rusqlite::Error::NulError(_) => {
                Self::new(PROGRAMMING_ERROR, "the query contains a null character")
            }
            error => Self::new(1, error.to_string()),
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "The compiled SQLite version is a short ASCII string that fits the VM signed-int string length."
)]
fn initialize(module: Value) {
    let handle = create_type_with_destructor(module, c"_Handle", Some(handle_destructor));
    HANDLE_TYPE.store(handle, Ordering::Release);

    let mut roots = RootFrame::new();
    let version = roots
        .string(rusqlite::version())
        .expect("SQLite version string fits PocketPy");
    module.set_attribute(c"sqlite_version", version);
    assert!(
        execute_inline_module!(module, "inline/sqlite3.rs#SOURCE", SOURCE),
        "embedded sqlite3 module"
    );
}

unsafe extern "C" fn handle_destructor(userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    // SAFETY: every handle instance has exactly this userdata layout.
    let state = unsafe { &*userdata.cast::<HandleState>() };
    connections().remove(&state.number);
}

fn return_failure(failure: &Failure) -> bool {
    let mut roots = RootFrame::new();
    let length = if failure.parameter.is_some() { 3 } else { 2 };
    let Some(output) = roots.tuple(length) else {
        return value_error(c"sqlite3 error is too large");
    };
    let code = roots.integer(failure.code);
    output.tuple_set(0, code);
    if let Some((index, name)) = &failure.parameter {
        let index = roots.integer(i64::try_from(*index).unwrap_or(i64::MAX));
        output.tuple_set(1, index);
        let name = match name {
            Some(name) => roots.string(name),
            None => Some(roots.none()),
        };
        let Some(name) = name else {
            return value_error(c"sqlite3 parameter name is too large");
        };
        output.tuple_set(2, name);
    } else {
        let Some(message) = roots.string(&failure.message) else {
            return value_error(c"sqlite3 error is too large");
        };
        output.tuple_set(1, message);
    }
    return_value(output)
}

fn return_none() -> bool {
    let mut roots = RootFrame::new();
    let none = roots.none();
    return_value(none)
}

/// Whether a URI asks for a database in memory that several connections share.
/// The bundled library has no shared cache and would give each its own data.
fn shares_memory(uri: &str) -> bool {
    let Some(rest) = uri.strip_prefix("file:") else {
        return false;
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut memory = percent_decoded(path) == b":memory:";
    let mut shared = false;
    for parameter in query.split('&') {
        let (name, value) = parameter.split_once('=').unwrap_or((parameter, ""));
        match (&*percent_decoded(name), &*percent_decoded(value)) {
            (b"mode", mode) => memory = mode == b"memory" || path == ":memory:",
            (b"cache", cache) => shared = cache == b"shared",
            _ => {}
        }
    }
    memory && shared
}

fn percent_decoded(text: &str) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        decoded.push(escaped.unwrap_or(first));
        rest = if escaped.is_some() {
            after.get(2..).unwrap_or_default()
        } else {
            after
        };
    }
    decoded
}

fn open_database(
    database: &str,
    timeout: f64,
    uri: bool,
) -> Result<rusqlite::Connection, rusqlite::Error> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    flags.set(OpenFlags::SQLITE_OPEN_URI, uri);
    // The bundled library reads every name with this prefix as a URI.
    let plain = (!uri && database.starts_with("file:")).then(|| format!("./{database}"));
    let connection =
        rusqlite::Connection::open_with_flags(plain.as_deref().unwrap_or(database), flags)?;
    // The bundled library turns foreign keys on. CPython leaves them off.
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_FKEY, false)?;
    // SQLite stores the timeout as a C int of milliseconds.
    let timeout = Duration::try_from_secs_f64(timeout)
        .unwrap_or(Duration::ZERO)
        .min(Duration::from_hours(500));
    connection.busy_timeout(timeout)?;
    Ok(connection)
}

#[expect(
    clippy::expect_used,
    reason = "HandleState is one integer, with size and alignment guaranteed by the PocketPy userdata ABI on supported targets."
)]
unsafe extern "C" fn open(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let (Some(database), Some(timeout), Some(uri)) = (
        arguments.get(0).and_then(Value::string),
        arguments.get(1).and_then(Value::number),
        arguments.get(2).and_then(Value::boolean),
    ) else {
        return type_error(c"invalid sqlite3 connection arguments");
    };
    if database.contains('\0') {
        return value_error(c"embedded null byte");
    }
    if uri && shares_memory(&database) {
        return return_failure(&Failure::new(
            NOT_SUPPORTED_ERROR,
            "Kipferl does not support cache=shared for a database in memory, share one connection or use a file",
        ));
    }
    let connection = match open_database(&database, timeout, uri) {
        Ok(connection) => connection,
        Err(error) => {
            let mut failure = Failure::from(error);
            if failure.code == 14 {
                "unable to open database file".clone_into(&mut failure.message);
            }
            return return_failure(&failure);
        }
    };
    let mut open = connections();
    let number = open
        .last_key_value()
        .map_or(0, |(number, _)| number.wrapping_add(1));
    open.insert(number, connection);
    drop(open);
    let mut roots = RootFrame::new();
    let instance = roots
        .object_with_userdata(
            HANDLE_TYPE.load(Ordering::Acquire),
            0,
            HandleState { number },
        )
        .expect("sqlite3 handle state fits PocketPy userdata");
    return_value(instance)
}

/// The number in a handle, or a raised error.
fn handle_number(value: Option<Value>) -> Option<u64> {
    let Some(handle) = value.filter(|value| value.is_instance(HANDLE_TYPE.load(Ordering::Acquire)))
    else {
        type_error(c"expected a sqlite3 handle");
        return None;
    };
    // SAFETY: the exact type check establishes HandleState userdata.
    let state = unsafe { &*handle.userdata::<HandleState>() };
    Some(state.number)
}

/// Use the open connection of a handle, or raise an error.
fn with_connection<T>(
    handle: Option<Value>,
    action: impl FnOnce(&rusqlite::Connection) -> T,
) -> Option<T> {
    let number = handle_number(handle)?;
    let result = connections().get(&number).map(action);
    if result.is_none() {
        type_error(c"expected an open sqlite3 handle");
    }
    result
}

unsafe extern "C" fn close(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(number) = handle_number(arguments.get(0)) else {
        return false;
    };
    connections().remove(&number);
    return_none()
}

unsafe extern "C" fn open_count(_argc: c_int, _stack: ffi::py_StackRef) -> bool {
    let mut roots = RootFrame::new();
    let count = roots.integer(i64::try_from(connections().len()).unwrap_or(i64::MAX));
    return_value(count)
}

unsafe extern "C" fn close_all(_argc: c_int, _stack: ffi::py_StackRef) -> bool {
    connections().clear();
    return_none()
}

unsafe extern "C" fn status(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some((autocommit, changes)) = with_connection(arguments.get(0), |connection| {
        (connection.is_autocommit(), connection.total_changes())
    }) else {
        return false;
    };
    let mut roots = RootFrame::new();
    let Some(output) = roots.tuple(2) else {
        return value_error(c"sqlite3 status is too large");
    };
    let in_transaction = roots.boolean(!autocommit);
    output.tuple_set(0, in_transaction);
    let changes = roots.integer(i64::try_from(changes).unwrap_or(i64::MAX));
    output.tuple_set(1, changes);
    return_value(output)
}

/// Skip the spaces and comments before a statement.
fn statement_text(mut sql: &str) -> &str {
    loop {
        sql = sql.trim_start_matches([' ', '\t', '\x0c', '\n', '\r']);
        if let Some(rest) = sql.strip_prefix("--") {
            sql = rest.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(rest) = sql.strip_prefix("/*") {
            sql = rest.split_once("*/").map_or("", |(_, rest)| rest);
        } else {
            return sql;
        }
    }
}

/// Whether `CPython` opens a transaction for this statement.
fn is_change(sql: &str) -> bool {
    let sql = statement_text(sql).as_bytes();
    ["INSERT", "UPDATE", "DELETE", "REPLACE"]
        .iter()
        .any(|word| {
            sql.get(..word.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(word.as_bytes()))
        })
}

/// Prepare a statement and open the transaction that it needs.
fn prepare<'connection>(
    connection: &'connection rusqlite::Connection,
    sql: &str,
    begin: Option<&str>,
) -> Result<rusqlite::Statement<'connection>, Failure> {
    if sql.contains('\0') {
        return Err(Failure::new(
            PROGRAMMING_ERROR,
            "the query contains a null character",
        ));
    }
    let statement = connection.prepare(sql)?;
    if let Some(begin) = begin
        && is_change(sql)
        && connection.is_autocommit()
    {
        connection.execute_batch(begin)?;
    }
    Ok(statement)
}

unsafe extern "C" fn start(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(sql) = arguments.get(1).and_then(Value::string) else {
        return type_error(c"sql must be str");
    };
    let begin = arguments.get(2).and_then(Value::string);
    let started = with_connection(arguments.get(0), |connection| {
        prepare(connection, &sql, begin.as_deref()).map(|statement| statement.readonly())
    });
    let read_only = match started {
        Some(Ok(read_only)) => read_only,
        Some(Err(failure)) => return return_failure(&failure),
        None => return false,
    };
    let mut roots = RootFrame::new();
    let Some(output) = roots.tuple(3) else {
        return value_error(c"sqlite3 result is too large");
    };
    let change = roots.boolean(is_change(&sql));
    output.tuple_set(0, change);
    let read_only = roots.boolean(read_only);
    output.tuple_set(1, read_only);
    let none = roots.none();
    output.tuple_set(2, none);
    return_value(output)
}

unsafe extern "C" fn script(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(sql) = arguments.get(1).and_then(Value::string) else {
        return type_error(c"sql must be str");
    };
    if sql.contains('\0') {
        return value_error(c"embedded null character");
    }
    match with_connection(arguments.get(0), |connection| {
        connection.execute_batch(&sql)
    }) {
        Some(Ok(())) => return_none(),
        Some(Err(error)) => return_failure(&error.into()),
        None => false,
    }
}

unsafe extern "C" fn run(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(sql) = arguments.get(1).and_then(Value::string) else {
        return type_error(c"sql must be str");
    };
    let Some(parameters) = arguments.get(2) else {
        return type_error(c"missing parameters");
    };
    let begin = arguments.get(3).and_then(Value::string);
    // Binding reads only text keys and exact values, so no Python code runs
    // while the connection list is locked.
    match with_connection(arguments.get(0), |connection| {
        run_statement(connection, &sql, parameters, begin.as_deref())
    }) {
        Some(Ok(output)) => return_output(output),
        Some(Err(failure)) => return_failure(&failure),
        None => false,
    }
}

struct Output {
    is_change: bool,
    columns: Vec<String>,
    rows: Vec<Vec<SqlValue>>,
    changes: u64,
    last_row: i64,
}

fn run_statement(
    connection: &rusqlite::Connection,
    sql: &str,
    parameters: Value,
    begin: Option<&str>,
) -> Result<Output, Failure> {
    let mut statement = prepare(connection, sql, begin)?;
    bind_parameters(&mut statement, parameters)?;
    let columns: Vec<String> = statement.column_names().map(str::to_owned).collect();
    // A text without a statement, such as a lone comment, does nothing.
    let rows = if matches!(statement_text(sql).as_bytes().first(), None | Some(b';')) {
        Vec::new()
    } else {
        read_rows(statement.raw_query(), columns.len())?
    };
    Ok(Output {
        is_change: is_change(sql),
        columns,
        rows,
        changes: connection.changes(),
        last_row: connection.last_insert_rowid(),
    })
}

fn read_rows(
    mut query: rusqlite::Rows<'_>,
    column_count: usize,
) -> Result<Vec<Vec<SqlValue>>, Failure> {
    let mut rows = Vec::new();
    let mut result_bytes = 0_usize;
    while let Some(row) = query.next()? {
        if rows.len() >= MAX_RESULT_ROWS {
            return Err(Failure::new(DATA_ERROR, "sqlite3 result exceeds row limit"));
        }
        let mut values = Vec::with_capacity(column_count);
        for index in 0..column_count {
            let value: SqlValue = row.get(index).map_err(|_| {
                Failure::new(1, format!("Could not decode to UTF-8 column {index}"))
            })?;
            result_bytes = result_bytes.saturating_add(match &value {
                SqlValue::Null => 0,
                SqlValue::Integer(_) | SqlValue::Real(_) => 8,
                SqlValue::Text(value) => value.len(),
                SqlValue::Blob(value) => value.len(),
            });
            if result_bytes > MAX_RESULT_BYTES {
                return Err(Failure::new(
                    DATA_ERROR,
                    "sqlite3 result exceeds memory limit",
                ));
            }
            values.push(value);
        }
        rows.push(values);
    }
    Ok(rows)
}

fn return_output(output: Output) -> bool {
    let mut roots = RootFrame::new();
    let Some(result) = roots.tuple(5) else {
        return value_error(c"sqlite3 result is too large");
    };
    let is_change = roots.boolean(output.is_change);
    result.tuple_set(0, is_change);
    let columns = roots.list();
    result.tuple_set(1, columns);
    for name in output.columns {
        let mut roots = RootFrame::new();
        let Some(name) = roots.string(&name) else {
            return value_error(c"sqlite3 column name is too large");
        };
        columns.list_append(name);
    }
    let rows = roots.list();
    result.tuple_set(2, rows);
    for row in output.rows {
        // Give the stack space of each row back before the next one.
        let mut roots = RootFrame::new();
        let Some(tuple) = roots.tuple(row.len()) else {
            return value_error(c"sqlite3 row is too large");
        };
        for (index, value) in row.into_iter().enumerate() {
            let Some(value) = python_value(&mut roots, value) else {
                return value_error(c"sqlite3 value is too large");
            };
            tuple.tuple_set(index, value);
        }
        rows.list_append(tuple);
    }
    let changes = roots.integer(i64::try_from(output.changes).unwrap_or(i64::MAX));
    result.tuple_set(3, changes);
    let last_row = roots.integer(output.last_row);
    result.tuple_set(4, last_row);
    return_value(result)
}

fn bind_parameters(
    statement: &mut rusqlite::Statement<'_>,
    parameters: Value,
) -> Result<(), Failure> {
    let expected = statement.parameter_count();
    let supplied = parameters.tuple_len().or_else(|| parameters.list_len());
    if let Some(supplied) = supplied
        && supplied != expected
    {
        return Err(Failure::new(
            PROGRAMMING_ERROR,
            format!(
                "Incorrect number of bindings supplied. The current statement uses {expected}, and there are {supplied} supplied."
            ),
        ));
    }
    for index in 0..expected {
        let mut roots = RootFrame::new();
        let position = index.saturating_add(1);
        let mut name = None;
        let item = if supplied.is_some() {
            parameters
                .tuple_item(index)
                .or_else(|| parameters.list_item(index))
        } else {
            let Some(marker) = statement.parameter_name(position) else {
                return Err(Failure::new(
                    PROGRAMMING_ERROR,
                    format!(
                        "Binding {position} has no name, but you supplied a dictionary (which has only names)."
                    ),
                ));
            };
            let key = marker.get(1..).unwrap_or_default().to_owned();
            let item = roots
                .string(&key)
                .and_then(|key| roots.dict_get(parameters, key).ok().flatten());
            name = Some(key);
            item
        };
        let Some(item) = item else {
            return Err(Failure::new(
                PROGRAMMING_ERROR,
                format!(
                    "You did not supply a value for binding parameter :{}.",
                    name.unwrap_or_default()
                ),
            ));
        };
        let Some(value) = sql_value(item) else {
            return Err(Failure {
                parameter: Some((index, name)),
                ..Failure::new(PARAMETER_ERROR, "")
            });
        };
        statement.raw_bind_parameter(position, value)?;
    }
    Ok(())
}

fn sql_value(item: Value) -> Option<SqlValue> {
    if item.is_none() {
        Some(SqlValue::Null)
    } else if let Some(value) = item.boolean() {
        Some(SqlValue::Integer(i64::from(value)))
    } else if let Some(value) = item.integer() {
        Some(SqlValue::Integer(value))
    } else if item.is_type(ffi::py_PredefinedType_tp_float) {
        item.number().map(SqlValue::Real)
    } else if let Some(value) = item.string() {
        Some(SqlValue::Text(value))
    } else {
        item.bytes()
            .or_else(|| bytearray_content(item))
            .map(SqlValue::Blob)
    }
}

fn python_value(roots: &mut RootFrame, value: SqlValue) -> Option<Value> {
    match value {
        SqlValue::Null => Some(roots.none()),
        SqlValue::Integer(value) => Some(roots.integer(value)),
        SqlValue::Real(value) => Some(roots.number(value)),
        SqlValue::Text(value) => roots.string(&value),
        SqlValue::Blob(value) => roots.bytes(&value),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_change, statement_text};

    #[test]
    fn finds_statements_behind_comments() {
        assert_eq!(statement_text(" -- a\n /* b */\tSELECT"), "SELECT");
        assert_eq!(statement_text("-- only a comment"), "");
        assert_eq!(statement_text("/* open"), "");
    }

    #[test]
    fn recognizes_the_statements_that_open_a_transaction() {
        for sql in ["insert into t", "UPDATE t", "Delete from t", "/**/REPLACE"] {
            assert!(is_change(sql), "{sql}");
        }
        for sql in [
            "SELECT 1",
            "WITH a AS (SELECT 1) INSERT",
            "CREATE TABLE t",
            "ins",
            "",
        ] {
            assert!(!is_change(sql), "{sql}");
        }
    }
}
