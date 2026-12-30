//! The `re` module: `CPython` objects around the engine in `regex_core`.

use std::cell::Cell;
use std::ffi::{CStr, c_int};
use std::ptr;
use std::rc::Rc;
use std::slice;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    self, Args, Kept, Obj, Py, PyResult, Raised, bind, callback, method, property, raise_named,
    raise_object, type_error, value_error,
};
use super::regex_core::{
    self as core, Found, Mode, Program, TemplateError, TemplatePart, parse_template,
};
use crate::native::{NativeModule, NativeModuleKind, Value};

const SOURCE: &str = include_str!("python/re.py");

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"re",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

thread_local! {
    /// The native types, registered once with the process-wide VM.
    static TYPES: Cell<Types> = const { Cell::new(Types { pattern: 0, found: 0, matches: 0 }) };
}

#[derive(Clone, Copy)]
struct Types {
    pattern: ffi::py_Type,
    found: ffi::py_Type,
    matches: ffi::py_Type,
}

/// State of a `Pattern`; slot 0 holds the pattern text.
struct PatternState {
    program: Rc<Program>,
    is_text: bool,
}

/// State of a `Match`; slot 0 holds the searched text and slot 1 the pattern.
struct MatchState {
    found: Found,
    /// Byte offsets of every group, in the order of `Found::spans`.
    offsets: Vec<Option<(usize, usize)>>,
    start: usize,
    end: usize,
}

/// State of a `finditer` iterator, with the same slots as a `Match`.
struct MatchesState {
    remaining: std::cell::RefCell<std::vec::IntoIter<Located>>,
    start: usize,
    end: usize,
}

struct Located {
    found: Found,
    offsets: Vec<Option<(usize, usize)>>,
}

fn initialize(module: Value) {
    let Some(module) = py_api::module(c"re") else {
        let _ = module;
        return;
    };
    let types = Types {
        pattern: py_api::new_type(
            module,
            c"Pattern",
            py_api::object_type(),
            Some(py_api::drop_state::<PatternState>),
        ),
        found: py_api::new_type(
            module,
            c"Match",
            py_api::object_type(),
            Some(py_api::drop_state::<MatchState>),
        ),
        matches: py_api::new_type(
            module,
            c"callable_iterator",
            py_api::object_type(),
            Some(py_api::drop_state::<MatchesState>),
        ),
    };
    TYPES.set(types);
    bind_pattern(types.pattern);
    bind_match(types.found);
    method(types.matches, c"__iter__", iterator_self);
    method(types.matches, c"__next__", iterator_next);
    bind(module, c"_native_compile(pattern, flags)", compile);
    bind(module, c"escape(pattern)", escape);
    py_api::run_source(module, c"re", SOURCE);
    publish_match(module);
}

/// The engine cannot parse a definition named `match`, a soft keyword, so the
/// function is defined as `_match` and published under its real name here.
fn publish_match(target: Obj) {
    if let Some(function) = target.dict_attribute(c"_match") {
        let _ = target.set_dict(c"match", &Py::Obj(function));
    }
}

fn bind_pattern(pattern: ffi::py_Type) {
    let target = py_api::type_object(pattern);
    let methods: [(&CStr, crate::native::Callback); _] = [
        (
            c"search(self, string, pos=0, endpos=9223372036854775807)",
            pattern_search,
        ),
        (
            c"_match(self, string, pos=0, endpos=9223372036854775807)",
            pattern_match,
        ),
        (
            c"fullmatch(self, string, pos=0, endpos=9223372036854775807)",
            pattern_fullmatch,
        ),
        (
            c"findall(self, string, pos=0, endpos=9223372036854775807)",
            pattern_findall,
        ),
        (
            c"finditer(self, string, pos=0, endpos=9223372036854775807)",
            pattern_finditer,
        ),
        (c"split(self, string, maxsplit=0)", pattern_split),
        (c"sub(self, repl, string, count=0)", pattern_sub),
        (c"subn(self, repl, string, count=0)", pattern_subn),
        (c"__copy__(self)", return_self),
        (c"__deepcopy__(self, memo)", return_self),
    ];
    for (signature, function) in methods {
        bind(target, signature, function);
    }
    publish_match(target);
    property(pattern, c"pattern", pattern_text);
    property(pattern, c"flags", pattern_flags);
    property(pattern, c"groups", pattern_groups);
    property(pattern, c"groupindex", pattern_groupindex);
    method(pattern, c"__repr__", pattern_repr);
    method(pattern, c"__eq__", pattern_eq);
    method(pattern, c"__hash__", pattern_hash);
}

fn bind_match(found: ffi::py_Type) {
    let target = py_api::type_object(found);
    method(found, c"group", match_group);
    method(found, c"__getitem__", match_getitem);
    let methods: [(&CStr, crate::native::Callback); _] = [
        (c"groups(self, default=None)", match_groups),
        (c"groupdict(self, default=None)", match_groupdict),
        (c"expand(self, template)", match_expand),
        (c"start(self, group=0)", match_start),
        (c"end(self, group=0)", match_end),
        (c"span(self, group=0)", match_span),
        (c"__copy__(self)", return_self),
        (c"__deepcopy__(self, memo)", return_self),
    ];
    for (signature, function) in methods {
        bind(target, signature, function);
    }
    property(found, c"string", match_string);
    property(found, c"re", match_re);
    property(found, c"pos", match_pos);
    property(found, c"endpos", match_endpos);
    property(found, c"lastindex", match_lastindex);
    property(found, c"lastgroup", match_lastgroup);
    property(found, c"regs", match_regs);
    method(found, c"__repr__", match_repr);
}

fn new_native<T>(value_type: ffi::py_Type, slots: &[Obj], state: T) -> Obj {
    const { assert!(align_of::<T>() <= 8, "PocketPy aligns userdata to 8 bytes") };
    let size = c_int::try_from(size_of::<T>()).unwrap_or(c_int::MAX);
    let count = c_int::try_from(slots.len()).unwrap_or(c_int::MAX);
    // SAFETY: the return register is writable, PocketPy reserves `count` slots
    // and `size` bytes of 8-byte aligned userdata, and nothing collects
    // before both are initialized.
    unsafe {
        let userdata = ffi::py_newobject(ffi::py_retval(), value_type, count, size);
        ptr::write(userdata.cast::<T>(), state);
        let object = Value::from_raw(ffi::py_retval());
        for (index, slot) in slots.iter().enumerate() {
            object.set_slot(index, slot.value());
        }
        // The register holds one initialized value, like a one-item stack.
        Args::new(1, ffi::py_retval())
            .optional(0)
            .unwrap_or_else(|| py_api::type_object(value_type))
    }
}

fn slot(object: &Obj, index: usize) -> Obj {
    let index = c_int::try_from(index).unwrap_or(0);
    // SAFETY: callers name a slot that `new_native` initialized. A slot holds
    // one value, like a one-item stack, and is copied at once.
    unsafe { Args::new(1, ffi::py_getslot(object.raw(), index)) }
        .optional(0)
        .unwrap_or(*object)
}

/// Text or bytes borrowed from a Python object.
enum Haystack<'a> {
    /// Bytes, or text whose characters all take one byte.
    Bytes(&'a [u8]),
    Characters(Vec<char>),
}

impl Haystack<'_> {
    const fn length(&self) -> usize {
        match self {
            Self::Bytes(bytes) => bytes.len(),
            Self::Characters(characters) => characters.len(),
        }
    }

    fn find(&self, program: &Program, start: usize, end: usize, mode: Mode) -> Option<Found> {
        match self {
            Self::Bytes(bytes) => core::find(program, *bytes, start, end, mode),
            Self::Characters(characters) => {
                core::find(program, characters.as_slice(), start, end, mode)
            }
        }
    }

    /// Every match, following `CPython`'s rule for empty matches.
    fn find_all(&self, program: &Program, start: usize, end: usize, limit: usize) -> Vec<Found> {
        let mut result = Vec::new();
        let mut position = start;
        let mut mode = Mode::Search;
        while result.len() < limit
            && let Some(found) = self.find(program, position, end, mode)
        {
            let (first, last) = found.whole();
            mode = if first == last {
                Mode::SearchAdvancing
            } else {
                Mode::Search
            };
            position = last;
            result.push(found);
        }
        result
    }
}

/// Converts character positions to byte offsets with one moving cursor.
struct Locator<'a> {
    haystack: &'a Haystack<'a>,
    character: usize,
    byte: usize,
}

impl<'a> Locator<'a> {
    const fn new(haystack: &'a Haystack<'a>) -> Self {
        Self {
            haystack,
            character: 0,
            byte: 0,
        }
    }

    fn offset(&mut self, position: usize) -> usize {
        let Haystack::Characters(characters) = self.haystack else {
            return position;
        };
        let width = |range: std::ops::Range<usize>| {
            characters
                .get(range)
                .unwrap_or_default()
                .iter()
                .map(|character| character.len_utf8())
                .sum::<usize>()
        };
        self.byte = if position >= self.character {
            self.byte.saturating_add(width(self.character..position))
        } else {
            self.byte.saturating_sub(width(position..self.character))
        };
        self.character = position;
        self.byte
    }

    fn locate(&mut self, found: Found) -> Located {
        let offsets = found
            .spans
            .iter()
            .map(|span| span.map(|(start, end)| (self.offset(start), self.offset(end))))
            .collect();
        Located { found, offsets }
    }
}

/// Borrow the UTF-8 or raw bytes of a string or bytes object.
fn raw_bytes(object: &Obj) -> &[u8] {
    let mut size = 0;
    // SAFETY: each accessor is called only for the matching exact type. The
    // buffer belongs to the object, which the caller keeps alive; PocketPy
    // strings and bytes are immutable and never move.
    unsafe {
        let data = if object.is_str() {
            ffi::py_tostrn(object.raw(), &raw mut size).cast::<u8>()
        } else if object.is_bytes() {
            ffi::py_tobytes(object.raw(), &raw mut size).cast_const()
        } else {
            return &[];
        };
        match usize::try_from(size) {
            Ok(size) if size > 0 && !data.is_null() => slice::from_raw_parts(data, size),
            _ => &[],
        }
    }
}

fn haystack(object: &Obj) -> Haystack<'_> {
    let bytes = raw_bytes(object);
    if object.is_bytes() || bytes.is_ascii() {
        return Haystack::Bytes(bytes);
    }
    Haystack::Characters(String::from_utf8_lossy(bytes).chars().collect())
}

fn slice_of(object: &Obj, offsets: (usize, usize)) -> Py {
    let part = raw_bytes(object)
        .get(offsets.0..offsets.1)
        .unwrap_or_default()
        .to_vec();
    if object.is_bytes() {
        Py::Bytes(part)
    } else {
        Py::Str(part)
    }
}

fn empty_like(object: &Obj) -> Py {
    slice_of(object, (0, 0))
}

/// The pattern's own characters; bytes are read as Latin-1.
fn pattern_characters(object: &Obj) -> Vec<char> {
    let bytes = raw_bytes(object);
    if object.is_bytes() {
        return bytes.iter().map(|&byte| char::from(byte)).collect();
    }
    String::from_utf8_lossy(bytes).chars().collect()
}

pub(super) fn regex_error(error: core::Error, pattern: Option<&Obj>) -> Raised {
    match error {
        core::Error::Value(message) => value_error(message),
        core::Error::Overflow(message) => py_api::raise(py_api::Error::Overflow, message),
        core::Error::Recursion => raise_named(
            c"RecursionError",
            &[Py::from("maximum recursion depth exceeded")],
        ),
        core::Error::Pattern { message, position } => {
            let Some(class) =
                py_api::module(c"re").and_then(|module| module.dict_attribute(c"error"))
            else {
                return value_error(&message);
            };
            let mut arguments = vec![Py::from(message)];
            if let (Some(pattern), Some(position)) = (pattern, position) {
                arguments.push(Py::Obj(*pattern));
                arguments.push(index(position));
            }
            match class.call(&arguments) {
                Ok(exception) => raise_object(exception),
                Err(raised) => raised,
            }
        }
    }
}

fn index(value: usize) -> Py {
    Py::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

callback!(compile, |arguments| {
    let pattern = arguments.get(0)?;
    let flags = arguments.get(1)?.index()?;
    let flags =
        u32::try_from(flags).map_err(|_| value_error("invalid regular expression flags"))?;
    let is_text = pattern.is_str();
    let program = core::compile(&pattern_characters(&pattern), is_text, flags)
        .map_err(|error| regex_error(error, Some(&pattern)))?;
    let warnings = program
        .warnings
        .iter()
        .map(|warning| Py::from(warning.message.as_str()))
        .collect();
    let compiled = new_native(
        TYPES.get().pattern,
        &[pattern],
        PatternState {
            program: Rc::new(program),
            is_text,
        },
    );
    Ok(Py::Tuple(vec![Py::Obj(compiled), Py::List(warnings)]))
});

callback!(escape, |arguments| {
    let pattern = arguments.get(0)?;
    if !pattern.is_str() && !pattern.is_bytes() {
        return Err(type_error(&format!(
            "decoding to str: need a bytes-like object, {} found",
            pattern.type_name()
        )));
    }
    let mut output = Vec::new();
    for &byte in raw_bytes(&pattern) {
        if b"()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c".contains(&byte) {
            output.push(b'\\');
        }
        output.push(byte);
    }
    Ok(if pattern.is_bytes() {
        Py::Bytes(output)
    } else {
        Py::Str(output)
    })
});

callback!(return_self, |arguments| Ok(Py::Obj(arguments.get(0)?)));

fn pattern_state(object: &Obj) -> &PatternState {
    // SAFETY: the engine checks the receiver's type for bound methods, and
    // only `compile` creates `Pattern` objects.
    unsafe { object.state::<PatternState>() }
}

fn check_text(pattern: &PatternState, text: &Obj) -> PyResult<()> {
    if text.is_str() {
        if !pattern.is_text {
            return Err(type_error(
                "cannot use a bytes pattern on a string-like object",
            ));
        }
        return Ok(());
    }
    if text.is_bytes() {
        if pattern.is_text {
            return Err(type_error(
                "cannot use a string pattern on a bytes-like object",
            ));
        }
        return Ok(());
    }
    Err(type_error(&format!(
        "expected string or bytes-like object, got '{}'",
        text.type_name()
    )))
}

/// The receiver, the text, and the searched range.
struct Request {
    pattern: Obj,
    text: Obj,
    start: i64,
    end: i64,
}

impl Request {
    fn new(arguments: &Args) -> PyResult<Self> {
        let pattern = arguments.get(0)?;
        let text = arguments.get(1)?;
        check_text(pattern_state(&pattern), &text)?;
        Ok(Self {
            pattern,
            text,
            start: arguments.get(2)?.index()?,
            end: arguments.get(3)?.index()?,
        })
    }

    fn range(&self, length: usize) -> (usize, usize) {
        let clamp = |value: i64| usize::try_from(value.max(0)).unwrap_or(length).min(length);
        let end = clamp(self.end);
        (clamp(self.start), end)
    }
}

fn new_match(text: Obj, pattern: Obj, located: Located, start: usize, end: usize) -> Obj {
    new_native(
        TYPES.get().found,
        &[text, pattern],
        MatchState {
            found: located.found,
            offsets: located.offsets,
            start,
            end,
        },
    )
}

fn find_one(arguments: &Args, mode: Mode) -> PyResult<Py> {
    let request = Request::new(arguments)?;
    let haystack = haystack(&request.text);
    let (start, end) = request.range(haystack.length());
    let program = &pattern_state(&request.pattern).program;
    let Some(found) = haystack.find(program, start, end, mode) else {
        return Ok(Py::None);
    };
    let located = Locator::new(&haystack).locate(found);
    Ok(Py::Obj(new_match(
        request.text,
        request.pattern,
        located,
        start,
        end,
    )))
}

callback!(pattern_search, |arguments| find_one(
    arguments,
    Mode::Search
));
callback!(pattern_match, |arguments| find_one(arguments, Mode::Match));
callback!(pattern_fullmatch, |arguments| find_one(
    arguments,
    Mode::Full
));

/// A match as `findall` reports it: the text, one group, or all groups.
fn findall_item(text: &Obj, located: &Located) -> Py {
    let group = |offsets: &Option<(usize, usize)>| {
        offsets.map_or_else(|| empty_like(text), |offsets| slice_of(text, offsets))
    };
    match located.offsets.as_slice() {
        [whole] | [_, whole] => group(whole),
        [_, groups @ ..] => Py::Tuple(groups.iter().map(group).collect()),
        [] => Py::None,
    }
}

callback!(pattern_findall, |arguments| {
    let request = Request::new(arguments)?;
    let haystack = haystack(&request.text);
    let (start, end) = request.range(haystack.length());
    let program = &pattern_state(&request.pattern).program;
    let mut locator = Locator::new(&haystack);
    Ok(Py::List(
        haystack
            .find_all(program, start, end, usize::MAX)
            .into_iter()
            .map(|found| findall_item(&request.text, &locator.locate(found)))
            .collect(),
    ))
});

callback!(pattern_finditer, |arguments| {
    let request = Request::new(arguments)?;
    let haystack = haystack(&request.text);
    let (start, end) = request.range(haystack.length());
    let program = &pattern_state(&request.pattern).program;
    let mut locator = Locator::new(&haystack);
    let matches = haystack
        .find_all(program, start, end, usize::MAX)
        .into_iter()
        .map(|found| locator.locate(found))
        .collect::<Vec<_>>();
    Ok(Py::Obj(new_native(
        TYPES.get().matches,
        &[request.text, request.pattern],
        MatchesState {
            remaining: std::cell::RefCell::new(matches.into_iter()),
            start,
            end,
        },
    )))
});

callback!(iterator_self, |arguments| Ok(Py::Obj(arguments.get(0)?)));

unsafe extern "C" fn iterator_next(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active stack with `argc` values.
    let arguments = unsafe { Args::new(argc, stack) };
    let Ok(iterator) = arguments.get(0) else {
        return false;
    };
    // SAFETY: the engine checked the receiver, and only `finditer` creates
    // objects of this type.
    let state = unsafe { iterator.state::<MatchesState>() };
    let Some(located) = state.remaining.borrow_mut().next() else {
        raise_named(c"StopIteration", &[]);
        return false;
    };
    let found = new_match(
        slot(&iterator, 0),
        slot(&iterator, 1),
        located,
        state.start,
        state.end,
    );
    py_api::finish(Ok(Py::Obj(found)))
}

/// `maxsplit` and `count`: zero means unlimited, negative means none.
fn limit(value: i64) -> usize {
    match value {
        0 => usize::MAX,
        _ => usize::try_from(value).unwrap_or(0),
    }
}

callback!(pattern_split, |arguments| {
    let pattern = arguments.get(0)?;
    let text = arguments.get(1)?;
    let state = pattern_state(&pattern);
    check_text(state, &text)?;
    let limit = limit(arguments.get(2)?.index()?);
    let haystack = haystack(&text);
    let mut locator = Locator::new(&haystack);
    let mut pieces = Vec::new();
    let mut previous = 0;
    for found in haystack.find_all(&state.program, 0, usize::MAX, limit) {
        let located = locator.locate(found);
        let Some((Some((start, end)), groups)) = located.offsets.split_first() else {
            continue;
        };
        pieces.push(slice_of(&text, (previous, *start)));
        pieces.extend(
            groups
                .iter()
                .map(|group| group.map_or(Py::None, |offsets| slice_of(&text, offsets))),
        );
        previous = *end;
    }
    pieces.push(slice_of(&text, (previous, raw_bytes(&text).len())));
    Ok(Py::List(pieces))
});

fn template_parts(program: &Program, template: &Obj, is_text: bool) -> PyResult<Vec<TemplatePart>> {
    let characters = pattern_characters(template);
    if !characters.contains(&'\\') {
        return Ok(vec![TemplatePart::Literal(
            characters.into_iter().collect(),
        )]);
    }
    parse_template(&characters, is_text, program.group_count, &program.names).map_err(|error| {
        match error {
            TemplateError::Pattern(error) => regex_error(error, Some(template)),
            TemplateError::UnknownName(message) => raise_named(c"IndexError", &[Py::from(message)]),
        }
    })
}

fn expand_into(
    parts: &[TemplatePart],
    text: &Obj,
    offsets: &[Option<(usize, usize)>],
    is_text: bool,
    output: &mut Vec<u8>,
) {
    for part in parts {
        match part {
            TemplatePart::Literal(literal) if is_text => {
                output.extend_from_slice(literal.as_bytes());
            }
            TemplatePart::Literal(literal) => output.extend(
                literal
                    .chars()
                    .filter_map(|character| u8::try_from(character).ok()),
            ),
            TemplatePart::Group(group) => {
                if let Some(Some((start, end))) = offsets.get(*group) {
                    output.extend_from_slice(raw_bytes(text).get(*start..*end).unwrap_or_default());
                }
            }
        }
    }
}

const fn text_result(bytes: Vec<u8>, is_text: bool) -> Py {
    if is_text {
        Py::Str(bytes)
    } else {
        Py::Bytes(bytes)
    }
}

/// Replace matches and report how many there were.
fn substitute(arguments: &Args) -> PyResult<(Py, usize)> {
    let pattern = arguments.get(0)?;
    let replacement = arguments.get(1)?;
    let text = arguments.get(2)?;
    let state = pattern_state(&pattern);
    let is_text = state.is_text;
    let parts = if replacement.is_str() || replacement.is_bytes() {
        Some(template_parts(
            &state.program,
            &replacement,
            replacement.is_str(),
        )?)
    } else {
        None
    };
    check_text(state, &text)?;
    let limit = limit(arguments.get(3)?.index()?);
    let haystack = haystack(&text);
    let matches = haystack.find_all(&state.program, 0, usize::MAX, limit);
    if matches.is_empty() {
        return Ok((Py::Obj(text), 0));
    }
    if parts.is_some() && replacement.is_str() != is_text {
        let (expected, found) = if is_text {
            ("str instance", "bytes")
        } else {
            ("a bytes-like object", "str")
        };
        return Err(type_error(&format!(
            "sequence item 1: expected {expected}, {found} found"
        )));
    }
    let length = haystack.length();
    let count = matches.len();
    let mut locator = Locator::new(&haystack);
    let mut output = Vec::new();
    let mut previous = 0;
    let mut items: usize = 0;
    for found in matches {
        let located = locator.locate(found);
        let Some(&Some((start, end))) = located.offsets.first() else {
            continue;
        };
        if previous < start {
            items = items.saturating_add(1);
        }
        output.extend_from_slice(raw_bytes(&text).get(previous..start).unwrap_or_default());
        previous = end;
        if let Some(parts) = &parts {
            expand_into(parts, &text, &located.offsets, is_text, &mut output);
            continue;
        }
        let argument = new_match(text, pattern, located, 0, length);
        let result = Kept::new(replacement.call(&[Py::Obj(argument)])?);
        let result = result.get();
        if result.is_none() {
            continue;
        }
        if (is_text && result.is_str()) || (!is_text && result.is_bytes()) {
            output.extend_from_slice(raw_bytes(&result));
            items = items.saturating_add(1);
            continue;
        }
        let expected = if is_text {
            "str instance"
        } else {
            "a bytes-like object"
        };
        return Err(type_error(&format!(
            "sequence item {items}: expected {expected}, {} found",
            result.type_name()
        )));
    }
    output.extend_from_slice(raw_bytes(&text).get(previous..).unwrap_or_default());
    Ok((text_result(output, is_text), count))
}

callback!(pattern_sub, |arguments| substitute(arguments)
    .map(|(result, _)| result));

callback!(pattern_subn, |arguments| {
    let (result, count) = substitute(arguments)?;
    Ok(Py::Tuple(vec![result, index(count)]))
});

callback!(pattern_text, |arguments| Ok(Py::Obj(slot(
    &arguments.get(0)?,
    0
))));

callback!(pattern_flags, |arguments| {
    let pattern = arguments.get(0)?;
    Ok(Py::Int(i64::from(pattern_state(&pattern).program.flags)))
});

callback!(pattern_groups, |arguments| {
    let pattern = arguments.get(0)?;
    Ok(index(pattern_state(&pattern).program.group_count))
});

callback!(pattern_groupindex, |arguments| {
    let pattern = arguments.get(0)?;
    let names = &pattern_state(&pattern).program.names;
    dictionary(
        names
            .iter()
            .map(|(name, group)| Ok((Py::from(name.as_str()), index(*group)))),
    )
});

fn dictionary(entries: impl Iterator<Item = PyResult<(Py, Py)>>) -> PyResult<Py> {
    let class = py_api::builtin(c"dict").ok_or_else(|| type_error("dict is unavailable"))?;
    let pairs = entries
        .map(|entry| entry.map(|(key, value)| Py::Tuple(vec![key, value])))
        .collect::<PyResult<Vec<_>>>()?;
    class.call(&[Py::List(pairs)]).map(Py::Obj)
}

callback!(pattern_repr, |arguments| {
    let pattern = arguments.get(0)?;
    let state = pattern_state(&pattern);
    let text = slot(&pattern, 0).repr()?.string().unwrap_or_default();
    let mut output = String::from("re.compile(");
    output.extend(text.chars().take(200));
    let mut flags = state.program.flags;
    if state.is_text && flags & 0x124 == 0x20 {
        flags &= !0x20;
    }
    let mut names = Vec::new();
    for (value, name) in [
        (1, "re.TEMPLATE"),
        (2, "re.IGNORECASE"),
        (4, "re.LOCALE"),
        (8, "re.MULTILINE"),
        (16, "re.DOTALL"),
        (32, "re.UNICODE"),
        (64, "re.VERBOSE"),
        (128, "re.DEBUG"),
        (256, "re.ASCII"),
    ] {
        if flags & value != 0 {
            names.push(name.to_owned());
            flags &= !value;
        }
    }
    if flags != 0 {
        names.push(format!("0x{flags:x}"));
    }
    if !names.is_empty() {
        output.push_str(", ");
        output.push_str(&names.join("|"));
    }
    output.push(')');
    Ok(Py::from(output))
});

callback!(pattern_eq, |arguments| {
    let left = arguments.get(0)?;
    let right = arguments.get(1)?;
    if !right.is_instance(TYPES.get().pattern) {
        return Ok(Py::Bool(false));
    }
    let (left_state, right_state) = (pattern_state(&left), pattern_state(&right));
    Ok(Py::Bool(
        left_state.is_text == right_state.is_text
            && left_state.program.flags == right_state.program.flags
            && raw_bytes(&slot(&left, 0)) == raw_bytes(&slot(&right, 0)),
    ))
});

callback!(pattern_hash, |arguments| {
    let pattern = arguments.get(0)?;
    let text = slot(&pattern, 0);
    let hash = raw_bytes(&text).iter().fold(
        i64::from(pattern_state(&pattern).program.flags),
        |hash, &byte| hash.wrapping_mul(1_000_003) ^ i64::from(byte),
    );
    Ok(Py::Int(hash))
});

fn match_state(object: &Obj) -> &MatchState {
    // SAFETY: the engine checks the receiver's type for bound methods, and
    // only `new_match` creates `Match` objects.
    unsafe { object.state::<MatchState>() }
}

fn no_such_group() -> Raised {
    raise_named(c"IndexError", &[Py::from("no such group")])
}

/// Resolve a group given by number or by name.
fn group_index(found: &Obj, group: &Obj) -> PyResult<usize> {
    let pattern = slot(found, 1);
    if let Some(name) = group.string() {
        return pattern_state(&pattern)
            .program
            .names
            .iter()
            .find_map(|(known, index)| (*known == name).then_some(*index))
            .ok_or_else(no_such_group);
    }
    let value = group.index().map_err(|raised| {
        crate::native::clear_exception();
        let _ = raised;
        no_such_group()
    })?;
    usize::try_from(value)
        .ok()
        .filter(|&index| index < match_state(found).offsets.len())
        .ok_or_else(no_such_group)
}

fn group_text(found: &Obj, group: usize) -> Option<Py> {
    let offsets = match_state(found).offsets.get(group).copied().flatten()?;
    Some(slice_of(&slot(found, 0), offsets))
}

callback!(match_group, |arguments| {
    let found = arguments.get(0)?;
    match arguments.len() {
        1 => Ok(group_text(&found, 0).unwrap_or(Py::None)),
        2 => {
            let group = group_index(&found, &arguments.get(1)?)?;
            Ok(group_text(&found, group).unwrap_or(Py::None))
        }
        count => (1..count)
            .map(|index| {
                let group = group_index(&found, &arguments.get(index)?)?;
                Ok(group_text(&found, group).unwrap_or(Py::None))
            })
            .collect::<PyResult<Vec<_>>>()
            .map(Py::Tuple),
    }
});

callback!(match_getitem, |arguments| {
    let found = arguments.get(0)?;
    let group = group_index(&found, &arguments.get(1)?)?;
    Ok(group_text(&found, group).unwrap_or(Py::None))
});

callback!(match_groups, |arguments| {
    let found = arguments.get(0)?;
    let default = arguments.get(1)?;
    Ok(Py::Tuple(
        (1..match_state(&found).offsets.len())
            .map(|group| group_text(&found, group).unwrap_or(Py::Obj(default)))
            .collect(),
    ))
});

callback!(match_groupdict, |arguments| {
    let found = arguments.get(0)?;
    let default = arguments.get(1)?;
    let pattern = slot(&found, 1);
    dictionary(
        pattern_state(&pattern)
            .program
            .names
            .iter()
            .map(|(name, group)| {
                Ok((
                    Py::from(name.as_str()),
                    group_text(&found, *group).unwrap_or(Py::Obj(default)),
                ))
            }),
    )
});

callback!(match_expand, |arguments| {
    let found = arguments.get(0)?;
    let template = arguments.get(1)?;
    let pattern = slot(&found, 1);
    let state = pattern_state(&pattern);
    let parts = template_parts(&state.program, &template, template.is_str())?;
    let mut output = Vec::new();
    expand_into(
        &parts,
        &slot(&found, 0),
        &match_state(&found).offsets,
        state.is_text,
        &mut output,
    );
    Ok(text_result(output, state.is_text))
});

fn span_of(arguments: &Args) -> PyResult<(i64, i64)> {
    let found = arguments.get(0)?;
    let group = group_index(&found, &arguments.get(1)?)?;
    Ok(span_value(match_state(&found), group))
}

fn span_value(state: &MatchState, group: usize) -> (i64, i64) {
    let convert = |value| i64::try_from(value).unwrap_or(i64::MAX);
    state
        .found
        .spans
        .get(group)
        .copied()
        .flatten()
        .map_or((-1, -1), |(start, end)| (convert(start), convert(end)))
}

callback!(match_start, |arguments| Ok(Py::Int(span_of(arguments)?.0)));
callback!(match_end, |arguments| Ok(Py::Int(span_of(arguments)?.1)));
callback!(match_span, |arguments| {
    let (start, end) = span_of(arguments)?;
    Ok(Py::Tuple(vec![Py::Int(start), Py::Int(end)]))
});
callback!(match_string, |arguments| Ok(Py::Obj(slot(
    &arguments.get(0)?,
    0
))));
callback!(match_re, |arguments| Ok(Py::Obj(slot(
    &arguments.get(0)?,
    1
))));
callback!(match_pos, |arguments| Ok(index(
    match_state(&arguments.get(0)?).start
)));
callback!(match_endpos, |arguments| Ok(index(
    match_state(&arguments.get(0)?).end
)));
callback!(match_lastindex, |arguments| Ok(match_state(
    &arguments.get(0)?
)
.found
.last_index
.map_or(Py::None, index)));
callback!(match_lastgroup, |arguments| {
    let found = arguments.get(0)?;
    let pattern = slot(&found, 1);
    let last = match_state(&found).found.last_index;
    Ok(pattern_state(&pattern)
        .program
        .names
        .iter()
        .find(|(_, group)| Some(*group) == last)
        .map_or(Py::None, |(name, _)| Py::from(name.as_str())))
});
callback!(match_regs, |arguments| {
    let found = arguments.get(0)?;
    let state = match_state(&found);
    Ok(Py::Tuple(
        (0..state.offsets.len())
            .map(|group| {
                let (start, end) = span_value(state, group);
                Py::Tuple(vec![Py::Int(start), Py::Int(end)])
            })
            .collect(),
    ))
});
callback!(match_repr, |arguments| {
    let found = arguments.get(0)?;
    let (start, end) = span_value(match_state(&found), 0);
    let text = Kept::build(&group_text(&found, 0).unwrap_or(Py::None))?;
    let text = text.get().repr()?.string().unwrap_or_default();
    let text = text.chars().take(50).collect::<String>();
    Ok(Py::from(format!(
        "<re.Match object; span=({start}, {end}), match={text}>"
    )))
});
