//! Methods that `bytes`, `bytearray` and `str` share. All three are a run of
//! bytes here: text is UTF-8, so searching and splitting work the same way.
//!
//! A borrowed run is only valid until Python code runs or the object changes.
//! Every method therefore converts its other arguments first.
use std::borrow::Cow;
use std::ffi::CStr;
use std::slice;

use kipferl_pocketpy_sys as ffi;

use super::bytearray;
use super::py_api::{
    Args, Kept, Obj, Py, PyResult, Raised, bind, builtin, callback, method, raise_named,
    type_error, type_object, value_error,
};
use super::py_containers::Roots;
use super::string_methods::is_space;
use crate::native::{Callback, predefined_type};

unsafe extern "C" {
    fn py_newnotimplemented(out: ffi::py_OutRef);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Bytes,
    Array,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Text => "str",
            Self::Bytes => "bytes",
            Self::Array => "bytearray",
        }
    }

    fn make(self, data: Vec<u8>) -> Py {
        match self {
            Self::Text => Py::Str(data),
            Self::Bytes => Py::Bytes(data),
            Self::Array => bytearray::make(data),
        }
    }

    fn make_all(self, parts: &[&[u8]]) -> Vec<Py> {
        parts.iter().map(|part| self.make(part.to_vec())).collect()
    }
}

/// The content of `bytes`, `bytearray` and `str`, without a copy.
fn view(value: &Obj) -> Option<(Kind, &[u8])> {
    let mut size = 0;
    // SAFETY: each branch checks the type first. The object keeps its data for
    // as long as it is reachable and unchanged, see the note on this module.
    let (kind, data) = unsafe {
        if value.is_bytes() {
            let data = ffi::py_tobytes(value.raw(), &raw mut size);
            (Kind::Bytes, data.cast_const())
        } else if value.is_str() {
            let data = ffi::py_tostrn(value.raw(), &raw mut size);
            (Kind::Text, data.cast::<u8>())
        } else {
            return bytearray::view(value).map(|data| (Kind::Array, data));
        }
    };
    let size = usize::try_from(size).ok().filter(|size| *size > 0);
    // SAFETY: the engine returned `size` initialized bytes.
    let data = size.map_or(&[][..], |size| unsafe { slice::from_raw_parts(data, size) });
    Some((kind, data))
}

/// The content of an argument for `bytes` and `bytearray`.
pub(super) fn bytes_like(value: &Obj) -> PyResult<Cow<'_, [u8]>> {
    match view(value) {
        Some((Kind::Bytes | Kind::Array, data)) => Ok(Cow::Borrowed(data)),
        _ => value.bytes_like().map(Cow::Owned),
    }
}

/// The receiver of a method.
fn receiver(value: &Obj) -> PyResult<(Kind, &[u8])> {
    view(value).ok_or_else(|| {
        type_error(&format!(
            "descriptor requires a str or bytes object, not '{}'",
            value.type_name()
        ))
    })
}

/// An argument of the receiver's own kind. `label` names it for `str`, whose
/// messages differ from method to method.
fn same_kind<'a>(kind: Kind, value: &'a Obj, label: &str) -> PyResult<Cow<'a, [u8]>> {
    if kind != Kind::Text {
        return bytes_like(value);
    }
    if let Some((Kind::Text, data)) = view(value) {
        return Ok(Cow::Borrowed(data));
    }
    let name = if value.is_none() && label.contains("argument") {
        "None".to_owned()
    } else {
        value.type_name()
    };
    Err(type_error(&format!("{label}must be str, not {name}")))
}

/// Check how many arguments a method without a signature got.
pub(super) fn arity(arguments: &Args, name: &str, least: usize, most: usize) -> PyResult<()> {
    let given = arguments.len().saturating_sub(1);
    if (least..=most).contains(&given) {
        return Ok(());
    }
    let message = if most <= 1 && least == most {
        let owner = arguments.get(0)?.type_name();
        let expected = if most == 0 {
            "no arguments"
        } else {
            "exactly one argument"
        };
        format!("{owner}.{name}() takes {expected} ({given} given)")
    } else if least == most {
        format!("{name} expected {least} arguments, got {given}")
    } else {
        let (word, bound) = if given < least {
            ("least", least)
        } else {
            ("most", most)
        };
        let plural = if bound == 1 { "" } else { "s" };
        format!("{name} expected at {word} {bound} argument{plural}, got {given}")
    };
    Err(type_error(&message))
}

/// The same for methods that take a needle and a range.
fn searching(arguments: &Args, name: &str) -> PyResult<()> {
    if arguments.len() < 2 {
        return Err(type_error(&format!(
            "{name}() takes at least 1 argument (0 given)"
        )));
    }
    arity(arguments, name, 1, 3)
}

fn memory_error() -> Raised {
    raise_named(c"MemoryError", &[])
}

/// Room for a result whose size a program chose.
fn reserve(size: Option<usize>) -> PyResult<Vec<u8>> {
    let mut data = Vec::new();
    let size = size
        .filter(|size| i32::try_from(*size).is_ok())
        .ok_or_else(memory_error)?;
    data.try_reserve_exact(size).map_err(|_| memory_error())?;
    Ok(data)
}

// ---------------------------------------------------------------------------
// Searching
// ---------------------------------------------------------------------------

/// Whether a value stands for a number: `int`, `bool` or anything with
/// `__index__`.
pub(super) fn is_number(value: &Obj) -> PyResult<bool> {
    Ok(value.value().integer().is_some()
        || value.value().boolean().is_some()
        || value.lookup(c"__index__")?.is_some())
}

/// Forget an error that a more specific one replaces.
fn clear_error() {
    // SAFETY: the VM is active. Nothing is on the stack above the caller's
    // arguments, so the current top stays.
    unsafe { ffi::py_clearexc(ffi::py_peek(0)) };
}

/// The first place of `needle`. The C library does this in linear time.
fn find(data: &[u8], needle: &[u8]) -> Option<usize> {
    // SAFETY: both ranges are valid for reads.
    let found = unsafe {
        libc::memmem(
            data.as_ptr().cast(),
            data.len(),
            needle.as_ptr().cast(),
            needle.len(),
        )
    };
    (!found.is_null()).then(|| found.addr().wrapping_sub(data.as_ptr().addr()))
}

fn find_last(data: &[u8], needle: &[u8]) -> Option<usize> {
    let last = data.len().checked_sub(needle.len())?;
    (0..=last)
        .rev()
        .find(|at| data.get(*at..).is_some_and(|rest| rest.starts_with(needle)))
}

/// Cut `data` at a place that a search returned.
fn cut(data: &[u8], at: usize, size: usize) -> (&[u8], &[u8]) {
    let after = data.get(at.saturating_add(size)..).unwrap_or_default();
    (data.get(..at).unwrap_or(data), after)
}

/// `start` and `end` of a search, or nothing when the range is impossible.
type Range = (Option<i64>, Option<i64>);

fn range(arguments: &Args, first: usize) -> PyResult<Range> {
    let bound = |index| {
        arguments.some(index).map_or(Ok(None), |value| {
            if !is_number(&value)? {
                return Err(type_error(
                    "slice indices must be integers or None or have an __index__ method",
                ));
            }
            value.index().map(Some)
        })
    };
    Ok((bound(first)?, bound(first.saturating_add(1))?))
}

fn select(data: &[u8], (start, end): Range) -> Option<(usize, &[u8])> {
    let place = |bound: i64| {
        let distance = usize::try_from(bound.unsigned_abs()).unwrap_or(usize::MAX);
        if bound < 0 {
            data.len().saturating_sub(distance)
        } else {
            distance
        }
    };
    let start = start.map_or(0, place);
    let end = end.map_or(data.len(), place).min(data.len());
    data.get(start..end).map(|part| (start, part))
}

/// What to search for: a number stands for one byte.
fn wanted(value: &Obj) -> PyResult<Cow<'_, [u8]>> {
    if !value.is_str() && !is_number(value)? {
        return bytes_like(value).map_err(|_| wrong_needle(value));
    }
    if value.is_str() {
        return Err(wrong_needle(value));
    }
    bytearray::byte(*value).map(|byte| Cow::Owned(vec![byte]))
}

fn wrong_needle(value: &Obj) -> Raised {
    clear_error();
    type_error(&format!(
        "argument should be integer or bytes-like object, not '{}'",
        value.type_name()
    ))
}

/// The arguments of `find()` and its relatives, and the found place.
fn search(arguments: &Args, name: &str, find: Find) -> PyResult<Option<usize>> {
    searching(arguments, name)?;
    let range = range(arguments, 2)?;
    let needle = arguments.get(1)?;
    let needle = wanted(&needle)?;
    let subject = arguments.get(0)?;
    let (_, data) = receiver(&subject)?;
    Ok(select(data, range)
        .and_then(|(start, part)| find(part, &needle).map(|at| start.saturating_add(at))))
}

type Find = fn(&[u8], &[u8]) -> Option<usize>;

fn position(found: Option<usize>) -> Py {
    Py::Int(found.map_or(-1, number))
}

fn number(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn known(found: Option<usize>) -> PyResult<Py> {
    if found.is_none() {
        return Err(value_error("subsection not found"));
    }
    Ok(position(found))
}

callback!(find_first, |a| search(a, "find", find).map(position));
callback!(rfind, |a| search(a, "rfind", find_last).map(position));
callback!(index, |a| known(search(a, "index", find)?));
callback!(rindex, |a| known(search(a, "rindex", find_last)?));

callback!(count, |arguments| {
    searching(arguments, "count")?;
    let range = range(arguments, 2)?;
    let needle = arguments.get(1)?;
    let needle = wanted(&needle)?;
    let subject = arguments.get(0)?;
    let (_, data) = receiver(&subject)?;
    let found = select(data, range).map_or(0, |(_, part)| {
        if needle.is_empty() {
            part.len().saturating_add(1)
        } else {
            split_at(part, &needle, None).len().saturating_sub(1)
        }
    });
    Ok(Py::Int(number(found)))
});

/// `startswith()` and `endswith()`.
fn matches(arguments: &Args, name: &str, test: fn(&[u8], &[u8]) -> bool) -> PyResult<Py> {
    searching(arguments, name)?;
    let range = range(arguments, 2)?;
    let wanted = arguments.get(1)?;
    let subject = arguments.get(0)?;
    let choices = if wanted.is(ffi::py_PredefinedType_tp_tuple) {
        wanted.sequence().unwrap_or_default()
    } else {
        if wanted.is_str() || bytes_like(&wanted).is_err() {
            clear_error();
            return Err(type_error(&format!(
                "{name} first arg must be bytes or a tuple of bytes, not {}",
                wanted.type_name()
            )));
        }
        vec![wanted]
    };
    for choice in choices {
        let choice = bytes_like(&choice)?;
        let (_, data) = receiver(&subject)?;
        if select(data, range).is_some_and(|(_, part)| test(part, &choice)) {
            return Ok(Py::Bool(true));
        }
    }
    Ok(Py::Bool(false))
}

callback!(startswith, |a| matches(
    a,
    "startswith",
    <[u8]>::starts_with
));
callback!(endswith, |a| matches(a, "endswith", <[u8]>::ends_with));

callback!(contains, |arguments| {
    arity(arguments, "__contains__", 1, 1)?;
    let needle = arguments.get(1)?;
    let needle = if is_number(&needle)? {
        Cow::Owned(vec![bytearray::byte(needle)?])
    } else {
        bytes_like(&needle)?
    };
    let subject = arguments.get(0)?;
    let (_, data) = receiver(&subject)?;
    Ok(Py::Bool(find(data, &needle).is_some()))
});

// ---------------------------------------------------------------------------
// Splitting
// ---------------------------------------------------------------------------

/// The size of the whitespace that `data` starts with.
fn leading_space(kind: Kind, data: &[u8]) -> usize {
    match data.first() {
        Some(b' ' | b'\t'..=b'\r') => 1,
        Some(b'\x1c'..=b'\x1f') if kind == Kind::Text => 1,
        Some(first) if kind == Kind::Text && !first.is_ascii() => {
            let start = data.get(..data.len().min(4)).unwrap_or_default();
            let character = start
                .utf8_chunks()
                .next()
                .and_then(|chunk| chunk.valid().chars().next());
            character.filter(|c| is_space(*c)).map_or(0, char::len_utf8)
        }
        _ => 0,
    }
}

/// The size of the whitespace that `data` ends with.
fn trailing_space(kind: Kind, data: &[u8]) -> usize {
    (1..=data.len().min(4))
        .find_map(|size| {
            let last = data.get(data.len().checked_sub(size)?..)?;
            is_boundary(kind, last, 0).then(|| {
                if leading_space(kind, last) == size {
                    size
                } else {
                    0
                }
            })
        })
        .unwrap_or(0)
}

/// Whether a character starts at `at`. The end counts too.
fn is_boundary(kind: Kind, data: &[u8], at: usize) -> bool {
    kind != Kind::Text || data.get(at).is_none_or(|byte| byte & 0xc0 != 0x80)
}

fn trim_start(kind: Kind, mut data: &[u8]) -> &[u8] {
    loop {
        match leading_space(kind, data) {
            0 => return data,
            size => data = data.get(size..).unwrap_or_default(),
        }
    }
}

fn trim_end(kind: Kind, mut data: &[u8]) -> &[u8] {
    loop {
        match trailing_space(kind, data) {
            0 => return data,
            size => data = cut(data, data.len().saturating_sub(size), 0).0,
        }
    }
}

/// Split on runs of whitespace. `None` as the limit splits everywhere.
fn split_spaces(kind: Kind, data: &[u8], limit: Option<usize>, backward: bool) -> Vec<&[u8]> {
    let mut parts = Vec::new();
    let mut rest = data;
    loop {
        rest = if backward {
            trim_end(kind, rest)
        } else {
            trim_start(kind, rest)
        };
        if rest.is_empty() {
            break;
        }
        let place = if limit == Some(parts.len()) {
            None
        } else if backward {
            (1..=rest.len())
                .rev()
                .find(|at| trailing_space(kind, cut(rest, *at, 0).0) > 0)
        } else {
            (0..rest.len()).find(|at| leading_space(kind, cut(rest, *at, 0).1) > 0)
        };
        let Some(place) = place else {
            parts.push(rest);
            break;
        };
        let (before, after) = cut(rest, place, 0);
        let (part, others) = if backward {
            (after, before)
        } else {
            (before, after)
        };
        parts.push(part);
        rest = others;
    }
    parts
}

fn split_at<'a>(data: &'a [u8], separator: &[u8], limit: Option<usize>) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    let mut rest = data;
    while limit != Some(parts.len())
        && let Some(at) = find(rest, separator)
    {
        let (before, after) = cut(rest, at, separator.len());
        parts.push(before);
        rest = after;
    }
    parts.push(rest);
    parts
}

fn rsplit_at<'a>(data: &'a [u8], separator: &[u8], limit: Option<usize>) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    let mut rest = data;
    while limit != Some(parts.len())
        && let Some(at) = find_last(rest, separator)
    {
        let (before, after) = cut(rest, at, separator.len());
        parts.push(after);
        rest = before;
    }
    parts.push(rest);
    parts
}

fn split_with(arguments: &Args, backward: bool) -> PyResult<Py> {
    let limit = usize::try_from(arguments.get(2)?.index()?).ok();
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let separator = arguments.some(1);
    let mut parts = match &separator {
        None => split_spaces(kind, data, limit, backward),
        Some(separator) => {
            if kind == Kind::Text && !separator.is_str() {
                return Err(type_error(&format!(
                    "must be str or None, not {}",
                    separator.type_name()
                )));
            }
            let separator = same_kind(kind, separator, "")?;
            if separator.is_empty() {
                return Err(value_error("empty separator"));
            }
            if backward {
                rsplit_at(data, &separator, limit)
            } else {
                split_at(data, &separator, limit)
            }
        }
    };
    if backward {
        parts.reverse();
    }
    Ok(Py::List(kind.make_all(&parts)))
}

callback!(split, |arguments| split_with(arguments, false));
callback!(rsplit, |arguments| split_with(arguments, true));

fn partition_with(arguments: &Args, name: &str, find: Find) -> PyResult<Py> {
    arity(arguments, name, 1, 1)?;
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let given = arguments.get(1)?;
    let separator = same_kind(kind, &given, "")?;
    if separator.is_empty() {
        return Err(value_error("empty separator"));
    }
    let make = |data: &[u8]| kind.make(data.to_vec());
    let parts = match find(data, &separator) {
        Some(at) => {
            let (before, after) = cut(data, at, separator.len());
            // `bytes` hands out the separator that it got.
            let middle = if kind == Kind::Array {
                make(&separator)
            } else {
                given.to_py()
            };
            vec![make(before), middle, make(after)]
        }
        None if name.starts_with('r') => vec![make(&[]), make(&[]), make(data)],
        None => vec![make(data), make(&[]), make(&[])],
    };
    Ok(Py::Tuple(parts))
}

callback!(partition, |a| partition_with(a, "partition", find));
callback!(rpartition, |a| partition_with(a, "rpartition", find_last));

/// The size of the line end that `data` starts with.
fn line_end(kind: Kind, data: &[u8]) -> usize {
    match data {
        [b'\r', b'\n', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ if kind != Kind::Text => 0,
        [b'\x0b' | b'\x0c' | b'\x1c'..=b'\x1e', ..] => 1,
        [0xc2, 0x85, ..] => 2,
        [0xe2, 0x80, 0xa8 | 0xa9, ..] => 3,
        _ => 0,
    }
}

callback!(splitlines, |arguments| {
    let keep = arguments.get(1)?.truthy()?;
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let mut lines = Vec::new();
    let mut rest = data;
    let mut at = 0_usize;
    while at < rest.len() {
        let size = line_end(kind, cut(rest, at, 0).1);
        if size == 0 {
            at = at.saturating_add(1);
            continue;
        }
        let kept = if keep { size } else { 0 };
        lines.push(cut(rest, at.saturating_add(kept), 0).0);
        rest = cut(rest, at, size).1;
        at = 0;
    }
    if !rest.is_empty() {
        lines.push(rest);
    }
    Ok(Py::List(kind.make_all(&lines)))
});

// ---------------------------------------------------------------------------
// Joining and replacing
// ---------------------------------------------------------------------------

callback!(join, |arguments| {
    arity(arguments, "join", 1, 1)?;
    let items = arguments.get(1)?;
    let list = if items.sequence().is_some() {
        None
    } else {
        Some(list_of(&items)?)
    };
    let items = list.as_ref().map_or(items, Kept::get);
    let items = items.sequence().unwrap_or_default();
    let subject = arguments.get(0)?;
    let (kind, separator) = receiver(&subject)?;
    let mut data = Vec::new();
    for (place, item) in items.iter().enumerate() {
        if place > 0 {
            data.extend_from_slice(separator);
        }
        let part = bytes_like(item).map_err(|_| {
            clear_error();
            type_error(&format!(
                "sequence item {place}: expected a bytes-like object, {} found",
                item.type_name()
            ))
        })?;
        data.extend_from_slice(&part);
    }
    Ok(kind.make(data))
});

/// The items of any iterable as a new list.
fn list_of(items: &Obj) -> PyResult<Kept> {
    if items.lookup(c"__iter__")?.is_none() {
        return Err(type_error("can only join an iterable"));
    }
    let list = builtin(c"list").ok_or(Raised)?.call(&[items.to_py()])?;
    Ok(Kept::new(list))
}

callback!(replace, |arguments| {
    arity(arguments, "replace", 2, 3)?;
    let limit = match arguments.optional(3) {
        Some(limit) => usize::try_from(limit.index()?).ok(),
        None => None,
    };
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let (old, new) = (arguments.get(1)?, arguments.get(2)?);
    let old = same_kind(kind, &old, "replace() argument 1 ")?;
    let new = same_kind(kind, &new, "replace() argument 2 ")?;
    if old.is_empty() {
        return spread(kind, data, &new, limit);
    }
    let parts = split_at(data, &old, limit);
    let gaps = parts.len().saturating_sub(1);
    let size = data
        .len()
        .checked_sub(gaps.saturating_mul(old.len()))
        .zip(gaps.checked_mul(new.len()))
        .and_then(|(kept, added)| kept.checked_add(added));
    let mut result = reserve(size)?;
    for (place, part) in parts.iter().enumerate() {
        if place > 0 {
            result.extend_from_slice(&new);
        }
        result.extend_from_slice(part);
    }
    Ok(kind.make(result))
});

/// Put `new` before every character and at the end.
fn spread(kind: Kind, data: &[u8], new: &[u8], limit: Option<usize>) -> PyResult<Py> {
    let places = data
        .len()
        .saturating_add(1)
        .min(limit.unwrap_or(usize::MAX));
    let size = places
        .checked_mul(new.len())
        .and_then(|added| added.checked_add(data.len()));
    let mut result = reserve(size)?;
    let mut left = places;
    for at in 0..=data.len() {
        if left > 0 && is_boundary(kind, data, at) {
            result.extend_from_slice(new);
            left = left.saturating_sub(1);
        }
        result.extend(data.get(at));
    }
    Ok(kind.make(result))
}

// ---------------------------------------------------------------------------
// Cutting and padding
// ---------------------------------------------------------------------------

fn strip_with(arguments: &Args, name: &str, left: bool, right: bool) -> PyResult<Py> {
    arity(arguments, name, 0, 1)?;
    let subject = arguments.get(0)?;
    let (kind, mut data) = receiver(&subject)?;
    let Some(set) = arguments.some(1) else {
        if left {
            data = trim_start(kind, data);
        }
        if right {
            data = trim_end(kind, data);
        }
        return Ok(kind.make(data.to_vec()));
    };
    let set = bytes_like(&set)?;
    while left && data.first().is_some_and(|byte| set.contains(byte)) {
        data = data.get(1..).unwrap_or_default();
    }
    while right && data.last().is_some_and(|byte| set.contains(byte)) {
        data = cut(data, data.len().saturating_sub(1), 0).0;
    }
    Ok(kind.make(data.to_vec()))
}

callback!(strip, |a| strip_with(a, "strip", true, true));
callback!(lstrip, |a| strip_with(a, "lstrip", true, false));
callback!(rstrip, |a| strip_with(a, "rstrip", false, true));

type Strip = for<'a> fn(&'a [u8], &[u8]) -> Option<&'a [u8]>;

fn remove_with(arguments: &Args, name: &str, strip: Strip) -> PyResult<Py> {
    arity(arguments, name, 1, 1)?;
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let part = arguments.get(1)?;
    let part = same_kind(kind, &part, &format!("{name}() argument "))?;
    Ok(kind.make(strip(data, &part).unwrap_or(data).to_vec()))
}

callback!(removeprefix, |a| remove_with(
    a,
    "removeprefix",
    |data, part| { data.strip_prefix(part) }
));
callback!(removesuffix, |a| remove_with(
    a,
    "removesuffix",
    |data, part| { data.strip_suffix(part) }
));

/// `center()`, `ljust()` and `rjust()`. `left` tells the padding on the left
/// from all padding and the width.
fn pad_with(arguments: &Args, name: &str, left: fn(usize, usize) -> usize) -> PyResult<Py> {
    arity(arguments, name, 1, 2)?;
    let width = usize::try_from(arguments.get(1)?.index()?).unwrap_or(0);
    let fill = match arguments.optional(2) {
        None => b' ',
        Some(fill) => match view(&fill) {
            Some((Kind::Bytes | Kind::Array, [byte])) => *byte,
            _ => {
                return Err(type_error(&format!(
                    "{name}() argument 2 must be a byte string of length 1, not {}",
                    fill.type_name()
                )));
            }
        },
    };
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let padding = width.saturating_sub(data.len());
    let mut result = reserve(data.len().checked_add(padding))?;
    result.resize(left(padding, width), fill);
    result.extend_from_slice(data);
    result.resize(data.len().saturating_add(padding), fill);
    Ok(kind.make(result))
}

callback!(center, |a| pad_with(a, "center", |padding, width| {
    (padding >> 1).saturating_add(padding & width & 1)
}));
callback!(ljust, |a| pad_with(a, "ljust", |_, _| 0));
callback!(rjust, |a| pad_with(a, "rjust", |padding, _| padding));

callback!(zfill, |arguments| {
    arity(arguments, "zfill", 1, 1)?;
    let width = usize::try_from(arguments.get(1)?.index()?).unwrap_or(0);
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let padding = width.saturating_sub(data.len());
    let mut result = reserve(data.len().checked_add(padding))?;
    let sign = usize::from(matches!(data.first(), Some(b'+' | b'-')));
    let (sign, digits) = cut(data, sign, 0);
    result.extend_from_slice(sign);
    result.resize(sign.len().saturating_add(padding), b'0');
    result.extend_from_slice(digits);
    Ok(kind.make(result))
});

callback!(expandtabs, |arguments| {
    let size = usize::try_from(arguments.get(1)?.index()?).unwrap_or(0);
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let mut result = Vec::with_capacity(data.len());
    let mut column = 0_usize;
    for (at, byte) in data.iter().enumerate() {
        if *byte == b'\t' {
            let spaces = column
                .checked_rem(size)
                .map_or(0, |used| size.saturating_sub(used));
            let wanted = result.len().checked_add(spaces);
            let room = wanted.filter(|size| i32::try_from(*size).is_ok());
            result.resize(room.ok_or_else(memory_error)?, b' ');
            column = column.saturating_add(spaces);
            continue;
        }
        result.push(*byte);
        if matches!(byte, b'\n' | b'\r') {
            column = 0;
        } else if is_boundary(kind, data, at) {
            column = column.saturating_add(1);
        }
    }
    Ok(kind.make(result))
});

// ---------------------------------------------------------------------------
// Letters. Only ASCII has a case in bytes.
// ---------------------------------------------------------------------------

/// Change each byte; the second argument tells whether a letter comes before.
fn change(arguments: &Args, name: &str, change: fn(u8, usize, bool) -> u8) -> PyResult<Py> {
    arity(arguments, name, 0, 0)?;
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let mut inside = false;
    let changed = data.iter().enumerate().map(|(at, byte)| {
        let result = change(*byte, at, inside);
        inside = byte.is_ascii_alphabetic();
        result
    });
    Ok(kind.make(changed.collect()))
}

const fn with_case(byte: u8, upper: bool) -> u8 {
    if upper {
        byte.to_ascii_uppercase()
    } else {
        byte.to_ascii_lowercase()
    }
}

callback!(upper, |a| change(a, "upper", |byte, _, _| with_case(
    byte, true
)));
callback!(lower, |a| change(a, "lower", |byte, _, _| with_case(
    byte, false
)));
callback!(swapcase, |a| change(a, "swapcase", |byte, _, _| with_case(
    byte,
    byte.is_ascii_lowercase()
)));
callback!(capitalize, |a| change(a, "capitalize", |byte, at, _| {
    with_case(byte, at == 0)
}));
callback!(title, |a| change(a, "title", |byte, _, inside| with_case(
    byte, !inside
)));

fn every(arguments: &Args, name: &str, empty: bool, test: fn(&u8) -> bool) -> PyResult<Py> {
    arity(arguments, name, 0, 0)?;
    let subject = arguments.get(0)?;
    let (_, data) = receiver(&subject)?;
    Ok(Py::Bool(
        data.iter().all(test) && (empty || !data.is_empty()),
    ))
}

callback!(isalnum, |a| every(
    a,
    "isalnum",
    false,
    u8::is_ascii_alphanumeric
));
callback!(isalpha, |a| every(
    a,
    "isalpha",
    false,
    u8::is_ascii_alphabetic
));
callback!(isdigit, |a| every(a, "isdigit", false, u8::is_ascii_digit));
callback!(isascii, |a| every(a, "isascii", true, u8::is_ascii));
callback!(isspace, |a| every(a, "isspace", false, |byte| {
    leading_space(Kind::Bytes, &[*byte]) > 0
}));

/// `islower()`, `isupper()` and `istitle()`: there is a letter, and changing
/// the case leaves every letter as it is.
fn has_case(arguments: &Args, name: &str, upper: fn(bool) -> bool) -> PyResult<Py> {
    arity(arguments, name, 0, 0)?;
    let subject = arguments.get(0)?;
    let (_, data) = receiver(&subject)?;
    let mut inside = false;
    let mut found = false;
    for byte in data {
        let letter = byte.is_ascii_alphabetic();
        if letter && byte.is_ascii_uppercase() != upper(inside) {
            return Ok(Py::Bool(false));
        }
        found |= letter;
        inside = letter;
    }
    Ok(Py::Bool(found))
}

callback!(isupper, |a| has_case(a, "isupper", |_| true));
callback!(islower, |a| has_case(a, "islower", |_| false));
callback!(istitle, |a| has_case(a, "istitle", |inside| !inside));

// ---------------------------------------------------------------------------
// Tables and hexadecimal digits
// ---------------------------------------------------------------------------

callback!(translate, |arguments| {
    let table = arguments.some(1);
    let table = table.as_ref().map(bytes_like).transpose()?;
    if table.as_ref().is_some_and(|table| table.len() != 256) {
        return Err(value_error("translation table must be 256 characters long"));
    }
    let deleted = arguments.get(2)?;
    let deleted = bytes_like(&deleted)?;
    let subject = arguments.get(0)?;
    let (kind, data) = receiver(&subject)?;
    let kept = data.iter().filter(|byte| !deleted.contains(byte));
    let changed = kept.map(|byte| {
        let mapped = table
            .as_ref()
            .and_then(|table| table.get(usize::from(*byte)));
        mapped.copied().unwrap_or(*byte)
    });
    Ok(kind.make(changed.collect()))
});

callback!(maketrans, |arguments| {
    let tables = arguments.get(0)?.sequence().unwrap_or_default();
    let [from, to] = &tables[..] else {
        let given = tables.len();
        return Err(type_error(&format!(
            "maketrans expected 2 arguments, got {given}"
        )));
    };
    let (from, to) = (bytes_like(from)?, bytes_like(to)?);
    if from.len() != to.len() {
        return Err(value_error("maketrans arguments must have same length"));
    }
    let mut table: Vec<u8> = (0..=u8::MAX).collect();
    for (from, to) in from.iter().zip(to.iter()) {
        if let Some(place) = table.get_mut(usize::from(*from)) {
            *place = *to;
        }
    }
    Ok(Py::Bytes(table))
});

callback!(hex, |arguments| {
    let separator = match arguments.some(1) {
        None => None,
        Some(separator) => {
            let Some((kind, data)) = view(&separator) else {
                let kind = separator.type_name();
                return Err(type_error(&format!("object of type '{kind}' has no len()")));
            };
            let size = if kind == Kind::Text {
                String::from_utf8_lossy(data).chars().count()
            } else {
                data.len()
            };
            let (1, Some(byte)) = (size, data.first()) else {
                return Err(value_error("sep must be length 1."));
            };
            if !byte.is_ascii() {
                return Err(value_error("sep must be ASCII."));
            }
            Some(*byte)
        }
    };
    let group = arguments.get(2)?.index()?;
    let size = usize::try_from(group.unsigned_abs()).unwrap_or(usize::MAX);
    let subject = arguments.get(0)?;
    let (_, data) = receiver(&subject)?;
    let mut text = Vec::with_capacity(data.len().saturating_mul(2));
    for (at, byte) in data.iter().enumerate() {
        // A positive group size counts from the end.
        let place = if group > 0 {
            data.len().saturating_sub(at)
        } else {
            at
        };
        if at > 0 && place.checked_rem(size) == Some(0) {
            text.extend(separator);
        }
        text.extend([byte >> 4, byte & 0xf].map(hex_digit));
    }
    Ok(Py::Str(text))
});

const fn hex_digit(value: u8) -> u8 {
    if value < 10 {
        value.saturating_add(b'0')
    } else {
        value.saturating_add(b'a' - 10)
    }
}

callback!(fromhex, |arguments| {
    let text = arguments.get(1)?;
    let Some((Kind::Text, text)) = view(&text) else {
        return Err(type_error(&format!(
            "fromhex() argument must be str, not {}",
            text.type_name()
        )));
    };
    let digit = |at: usize| {
        let byte = text.get(at).copied();
        byte.and_then(|byte| char::from(byte).to_digit(16))
            .and_then(|digit| u8::try_from(digit).ok())
    };
    let mut data = Vec::with_capacity(text.len() >> 1);
    let mut at = 0_usize;
    while let Some(byte) = text.get(at) {
        if leading_space(Kind::Bytes, &[*byte]) > 0 {
            at = at.saturating_add(1);
            continue;
        }
        let next = at.saturating_add(1);
        let (Some(high), Some(low)) = (digit(at), digit(next)) else {
            let place = if digit(at).is_none() { at } else { next };
            return Err(value_error(&format!(
                "non-hexadecimal number found in fromhex() arg at position {place}"
            )));
        };
        data.push(high << 4 | low);
        at = next.saturating_add(1);
    }
    let bytes = type_object(predefined_type(ffi::py_PredefinedType_tp_bytes));
    let is_bytes = arguments.get(0)?.as_type() == bytes.as_type();
    let kind = if is_bytes { Kind::Bytes } else { Kind::Array };
    Ok(kind.make(data))
});

// ---------------------------------------------------------------------------
// Operators
// ---------------------------------------------------------------------------

/// `NotImplemented`, so that Python asks the other operand.
pub(super) fn not_implemented() -> Py {
    // SAFETY: the return register is writable during a callback, and the value
    // written there is a constant.
    unsafe {
        py_newnotimplemented(ffi::py_retval());
        Obj::read(ffi::py_retval()).to_py()
    }
}

fn compare(arguments: &Args, test: fn(&[u8], &[u8]) -> bool) -> PyResult<Py> {
    let (left, right) = (arguments.get(0)?, arguments.get(1)?);
    let (Some((_, left)), Some((Kind::Bytes | Kind::Array, right))) = (view(&left), view(&right))
    else {
        return Ok(not_implemented());
    };
    Ok(Py::Bool(test(left, right)))
}

callback!(less, |a| compare(a, |left, right| left < right));
callback!(less_equal, |a| compare(a, |left, right| left <= right));
callback!(greater, |a| compare(a, |left, right| left > right));
callback!(greater_equal, |a| compare(a, |left, right| left >= right));

/// The right side of `+`.
pub(super) fn operand(value: &Obj, left: &str) -> PyResult<Vec<u8>> {
    bytes_like(value).map(Cow::into_owned).map_err(|_| {
        clear_error();
        type_error(&format!("can't concat {} to {left}", value.type_name()))
    })
}

callback!(add, |arguments| {
    let (left, right) = (arguments.get(0)?, arguments.get(1)?);
    let (kind, left) = receiver(&left)?;
    let right = operand(&right, kind.name())?;
    let mut data = reserve(left.len().checked_add(right.len()))?;
    data.extend_from_slice(left);
    data.extend_from_slice(&right);
    Ok(kind.make(data))
});

pub(super) fn repeated(data: &[u8], count: &Obj) -> PyResult<Vec<u8>> {
    if !is_number(count)? {
        return Err(type_error(&format!(
            "can't multiply sequence by non-int of type '{}'",
            count.type_name()
        )));
    }
    let count = usize::try_from(count.index()?).unwrap_or(0);
    let size = data.len().checked_mul(count);
    let mut result = reserve(size)?;
    if !data.is_empty() {
        for _ in 0..count {
            result.extend_from_slice(data);
        }
    }
    Ok(result)
}

/// Text with one character for each byte, for the formatting that `str` does.
fn widen(data: &[u8]) -> Py {
    Py::from(data.iter().copied().map(char::from).collect::<String>())
}

/// An argument of `%b` or `%s`.
fn format_bytes(value: &Obj) -> PyResult<Py> {
    if let Some((Kind::Bytes | Kind::Array, data)) = view(value) {
        return Ok(widen(data));
    }
    if value.as_type().is_none()
        && let Some(convert) = value.lookup(c"__bytes__")?
    {
        return bytes_like(&convert.call(&[])?).map(|data| widen(&data));
    }
    bytes_like(value).map(|data| widen(&data)).map_err(|_| {
        clear_error();
        type_error(&format!(
            "%b requires a bytes-like object, or an object that implements __bytes__, not '{}'",
            value.type_name()
        ))
    })
}

/// An argument of `%c`.
fn format_byte(value: &Obj) -> PyResult<Py> {
    if let Some((Kind::Bytes | Kind::Array, data @ [_])) = view(value) {
        return Ok(widen(data));
    }
    let message = "%c requires an integer in range(256) or a single byte";
    if !is_number(value)? {
        return Err(type_error(message));
    }
    let byte = u8::try_from(value.index()?);
    byte.map(|byte| widen(&[byte]))
        .map_err(|_| raise_named(c"OverflowError", &[Py::from("%c arg not in range(256)")]))
}

// `%` for bytes: translate the format and the arguments into text with one
// character for each byte, and let `str` do the work.
callback!(modulo, |arguments| {
    let (subject, given) = (arguments.get(0)?, arguments.get(1)?);
    let format = receiver(&subject)?.1.to_vec();
    let kind = receiver(&subject)?.0;
    let is_tuple = given.is(ffi::py_PredefinedType_tp_tuple);
    let mut values = if is_tuple {
        given.sequence().unwrap_or_default()
    } else {
        vec![given]
    }
    .into_iter();
    let missing = || type_error("not enough arguments for format string");
    let found = Roots::new();
    let (mut text, mut converted) = (Vec::with_capacity(format.len()), Vec::new());
    let mut bytes = format.iter().copied().peekable();
    let mut named = false;
    while let Some(byte) = bytes.next() {
        text.push(byte);
        if byte != b'%' {
            continue;
        }
        let mut item = None;
        if bytes.next_if_eq(&b'(').is_some() {
            let mut depth = 1_usize;
            let key: Vec<u8> = bytes
                .by_ref()
                .take_while(|byte| {
                    match byte {
                        b'(' => depth = depth.saturating_add(1),
                        b')' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    depth > 0
                })
                .collect();
            if depth > 0 {
                return Err(value_error("incomplete format key"));
            }
            let lookup = given.lookup(c"__getitem__")?;
            let lookup = lookup.filter(|_| !is_tuple);
            let Some(lookup) = lookup.filter(|_| view(&given).is_none()) else {
                return Err(type_error("format requires a mapping"));
            };
            let value = lookup.call(&[Py::Bytes(key)])?;
            found.push(&value);
            item = Some(value);
            named = true;
        }
        // Flags, width and precision stay as they are.
        while let Some(byte) = bytes.next_if(|byte| b"#0- +.*123456789hlL".contains(byte)) {
            text.push(byte);
            if byte == b'*' {
                converted.push(values.next().ok_or_else(missing)?.to_py());
            }
        }
        let Some(kind) = bytes.next() else {
            return Err(value_error("incomplete format"));
        };
        text.push(match kind {
            b'b' | b'c' => b's',
            b'r' => b'a',
            other => other,
        });
        if kind == b'%' {
            continue;
        }
        let item = item.or_else(|| values.next()).ok_or_else(missing)?;
        converted.push(match kind {
            b'b' | b's' => format_bytes(&item)?,
            b'c' => format_byte(&item)?,
            _ => item.to_py(),
        });
    }
    let is_mapping = view(&given).is_none() && !is_tuple && given.lookup(c"__getitem__")?.is_some();
    if !named && values.next().is_some() && !is_mapping {
        return Err(type_error(
            "not all arguments converted during bytes formatting",
        ));
    }
    let text = Kept::build(&widen(&text))?;
    let result = text
        .get()
        .call_method(c"__mod__", &[Py::Tuple(converted)])?;
    let Some((_, result)) = view(&result) else {
        return Err(type_error("expected text"));
    };
    let narrow = |character| u8::try_from(u32::from(character)).unwrap_or(b'?');
    let result = String::from_utf8_lossy(result)
        .chars()
        .map(narrow)
        .collect();
    Ok(kind.make(result))
});

callback!(multiply_reflected, |arguments| {
    let count = arguments.get(1)?;
    if !is_number(&count)? {
        return Ok(not_implemented());
    }
    let value = arguments.get(0)?;
    let (kind, data) = receiver(&value)?;
    repeated(data, &count).map(|data| kind.make(data))
});

callback!(multiply, |arguments| {
    let (value, count) = (arguments.get(0)?, arguments.get(1)?);
    let (kind, data) = receiver(&value)?;
    repeated(data, &count).map(|data| kind.make(data))
});

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

type Methods = &'static [(&'static CStr, Callback)];

/// Methods that check their arguments themselves.
const PLAIN: Methods = &[
    (c"find", find_first),
    (c"rfind", rfind),
    (c"index", index),
    (c"rindex", rindex),
    (c"count", count),
    (c"startswith", startswith),
    (c"endswith", endswith),
    (c"__contains__", contains),
    (c"join", join),
    (c"strip", strip),
    (c"lstrip", lstrip),
    (c"rstrip", rstrip),
    (c"center", center),
    (c"ljust", ljust),
    (c"rjust", rjust),
    (c"zfill", zfill),
    (c"upper", upper),
    (c"lower", lower),
    (c"swapcase", swapcase),
    (c"capitalize", capitalize),
    (c"title", title),
    (c"isalnum", isalnum),
    (c"isalpha", isalpha),
    (c"isascii", isascii),
    (c"isdigit", isdigit),
    (c"isspace", isspace),
    (c"isupper", isupper),
    (c"islower", islower),
    (c"istitle", istitle),
    (c"__lt__", less),
    (c"__le__", less_equal),
    (c"__gt__", greater),
    (c"__ge__", greater_equal),
    (c"__add__", add),
    (c"__mod__", modulo),
    (c"__mul__", multiply),
    (c"__rmul__", multiply_reflected),
];

/// Those of `PLAIN` that `str` takes from here too.
const SHARED: Methods = &[
    (c"partition", partition),
    (c"rpartition", rpartition),
    (c"replace", replace),
    (c"removeprefix", removeprefix),
    (c"removesuffix", removesuffix),
];

/// Methods with keyword arguments, for `str` too.
const SHARED_SIGNATURES: Methods = &[
    (c"split(self, sep=None, maxsplit=-1)", split),
    (c"rsplit(self, sep=None, maxsplit=-1)", rsplit),
    (c"splitlines(self, keepends=False)", splitlines),
    (c"expandtabs(self, tabsize=8)", expandtabs),
];

const SIGNATURES: Methods = &[
    (c"translate(self, table, /, delete=b'')", translate),
    (c"hex(self, sep=None, bytes_per_sep=1)", hex),
];

/// Bind a function that belongs to a class and not to its instances.
pub(super) fn bind_wrapped(
    target: Obj,
    wrapper: &'static CStr,
    name: &'static CStr,
    signature: &'static CStr,
    callback: Callback,
) {
    bind(target, signature, callback);
    if let (Some(function), Some(wrapper)) = (target.dict_attribute(name), builtin(wrapper))
        && let Ok(wrapped) = wrapper.call(&[function.to_py()])
    {
        let _ = target.set_dict(name, &wrapped.to_py());
    }
}

/// `bytearray` must exist already.
pub(super) fn register(bytearray: ffi::py_Type) {
    let text = predefined_type(ffi::py_PredefinedType_tp_str);
    let bytes = predefined_type(ffi::py_PredefinedType_tp_bytes);
    for value_type in [bytes, bytearray] {
        let class = type_object(value_type);
        for (name, callback) in PLAIN {
            method(value_type, name, *callback);
        }
        for (signature, callback) in SIGNATURES {
            bind(class, signature, *callback);
        }
        let from_hex = c"fromhex(cls, string, /)";
        bind_wrapped(class, c"classmethod", c"fromhex", from_hex, fromhex);
        let tables = c"maketrans(*tables)";
        bind_wrapped(class, c"staticmethod", c"maketrans", tables, maketrans);
    }
    for value_type in [text, bytes, bytearray] {
        for (name, callback) in SHARED {
            method(value_type, name, *callback);
        }
        for (signature, callback) in SHARED_SIGNATURES {
            bind(type_object(value_type), signature, *callback);
        }
    }
}
