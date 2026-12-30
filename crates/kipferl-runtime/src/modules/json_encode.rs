//! Python objects to JSON text, with the checks and messages of `CPython`.

use std::collections::HashSet;
use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::codec::next_code_point;
use super::float_text;
use super::py_api::{Kept, Obj, Py, PyResult, builtin, raise_named, type_error, value_error};
use super::py_containers::{Roots, address, append, entries, new_list, with_text};
use crate::native::predefined_type;

#[expect(
    clippy::struct_excessive_bools,
    reason = "These are the independent options of json.dumps()."
)]
pub struct Encoder {
    pub default: Option<Obj>,
    pub skip_keys: bool,
    pub ascii: bool,
    pub check_circular: bool,
    pub allow_nan: bool,
    pub sort_keys: bool,
    pub indent: Option<Vec<u8>>,
    pub item_separator: Vec<u8>,
    pub key_separator: Vec<u8>,
    pub out: Vec<u8>,
    markers: HashSet<usize>,
    /// Snapshots of open containers and results of `default`.
    roots: Roots,
}

/// The number, text or tuple inside a member of `IntEnum` or `StrEnum` or a
/// named tuple, which cannot extend these types themselves.
fn held_value(value: &Obj) -> PyResult<Option<Obj>> {
    if address(value) == 0 {
        return Ok(None);
    }
    value.lookup(c"_kipferl_native")
}

/// A container whose items are still being written.
struct Open {
    items: Items,
    next: usize,
    /// Whether an item was written, so that the next one needs a separator.
    started: bool,
    /// How many roots there were before this container.
    roots: c_int,
    markers: Vec<usize>,
}

enum Items {
    Array(Vec<Obj>),
    Object(Vec<(Obj, Obj)>),
}

/// `CPython` 3.12 stops here as well.
const DEEPEST: usize = 9997;

impl Encoder {
    pub fn new(item_separator: Vec<u8>, key_separator: Vec<u8>) -> Self {
        Self {
            default: None,
            skip_keys: false,
            ascii: true,
            check_circular: true,
            allow_nan: true,
            sort_keys: false,
            indent: None,
            item_separator,
            key_separator,
            out: Vec::new(),
            markers: HashSet::new(),
            roots: Roots::new(),
        }
    }

    /// Append the text of `value` to `out`. After an error, `out` holds the
    /// text up to that point.
    pub fn write(&mut self, value: &Obj) -> PyResult<()> {
        let mut open: Vec<Open> = Vec::new();
        self.start(*value, &mut open)?;
        while let Some(mut level) = open.pop() {
            let depth = open.len().saturating_add(1);
            let Some(value) = self.next_item(&mut level, depth)? else {
                self.finish(&level, depth);
                continue;
            };
            open.push(level);
            self.start(value, &mut open)?;
        }
        Ok(())
    }

    /// Write the separator and key of the next item and return its value.
    fn next_item(&mut self, level: &mut Open, depth: usize) -> PyResult<Option<Obj>> {
        loop {
            let index = level.next;
            level.next = index.saturating_add(1);
            let (key, value) = match &level.items {
                Items::Array(items) => match items.get(index) {
                    Some(value) => (None, *value),
                    None => return Ok(None),
                },
                Items::Object(items) => match items.get(index) {
                    Some((key, value)) => (Some(*key), *value),
                    None => return Ok(None),
                },
            };
            let key = match key {
                None => None,
                Some(key) => match self.key_text(&key)? {
                    Some(key) => Some(key),
                    None => continue,
                },
            };
            if level.started {
                self.out.extend_from_slice(&self.item_separator);
                self.newline(depth);
            }
            level.started = true;
            if let Some(key) = key {
                write_string(&mut self.out, &key, self.ascii);
                self.out.extend_from_slice(&self.key_separator);
            }
            return Ok(Some(value));
        }
    }

    fn newline(&mut self, depth: usize) {
        if let Some(indent) = &self.indent {
            self.out.push(b'\n');
            for _ in 0..depth {
                self.out.extend_from_slice(indent);
            }
        }
    }

    fn finish(&mut self, level: &Open, depth: usize) {
        self.newline(depth.saturating_sub(1));
        self.out.push(match level.items {
            Items::Array(_) => b']',
            Items::Object(_) => b'}',
        });
        for marker in &level.markers {
            self.markers.remove(marker);
        }
        self.roots.truncate(level.roots);
    }

    /// The text of a key, or None if it has to be skipped.
    fn key_text(&self, key: &Obj) -> PyResult<Option<Vec<u8>>> {
        if key.is_instance(predefined_type(ffi::py_PredefinedType_tp_str)) {
            return Ok(Some(with_text(key, <[u8]>::to_vec)));
        }
        if let Some(held) = held_value(key)? {
            return self.key_text(&held);
        }
        match self.scalar(key)? {
            Some(text) => Ok(Some(text)),
            None if self.skip_keys => Ok(None),
            None => Err(type_error(&format!(
                "keys must be str, int, float, bool or None, not {}",
                key.type_name()
            ))),
        }
    }

    /// The text of None, a bool, an int or a float.
    fn scalar(&self, value: &Obj) -> PyResult<Option<Vec<u8>>> {
        if value.is_none() {
            return Ok(Some(b"null".to_vec()));
        }
        if value.is(ffi::py_PredefinedType_tp_bool) {
            // SAFETY: the check above established a bool.
            let text: &[u8] = if unsafe { ffi::py_tobool(value.raw()) } {
                b"true"
            } else {
                b"false"
            };
            return Ok(Some(text.to_vec()));
        }
        if value.is(ffi::py_PredefinedType_tp_int) {
            // SAFETY: the check above established an int.
            let number = unsafe { ffi::py_toint(value.raw()) };
            return Ok(Some(number.to_string().into_bytes()));
        }
        if value.is(ffi::py_PredefinedType_tp_float) {
            // SAFETY: the check above established a float.
            return self
                .float(unsafe { ffi::py_tofloat(value.raw()) })
                .map(Some);
        }
        if value.is_instance(predefined_type(ffi::py_PredefinedType_tp_float)) {
            return self.float(value.float()?).map(Some);
        }
        let int = predefined_type(ffi::py_PredefinedType_tp_int);
        if value.is_instance(int) {
            let class = super::py_api::type_object(int);
            let text = class.attribute(c"__repr__")?.call(&[Py::Obj(*value)])?;
            return Ok(text.str_bytes());
        }
        Ok(None)
    }

    fn float(&self, value: f64) -> PyResult<Vec<u8>> {
        if value.is_finite() {
            return Ok(float_text::repr(value).into_bytes());
        }
        if !self.allow_nan {
            return Err(value_error(&format!(
                "Out of range float values are not JSON compliant: {}",
                float_text::repr(value)
            )));
        }
        Ok(if value.is_nan() {
            b"NaN".to_vec()
        } else if value > 0.0 {
            b"Infinity".to_vec()
        } else {
            b"-Infinity".to_vec()
        })
    }

    /// Write a scalar, or open a container and leave its items to `write`.
    fn start(&mut self, mut value: Obj, open: &mut Vec<Open>) -> PyResult<()> {
        let roots = self.roots.len();
        let mut calls: usize = 0;
        let mut markers = Vec::new();
        loop {
            if value.is_instance(predefined_type(ffi::py_PredefinedType_tp_str)) {
                let ascii = self.ascii;
                with_text(&value, |text| write_string(&mut self.out, text, ascii));
                break;
            }
            if let Some(text) = self.scalar(&value)? {
                self.out.extend_from_slice(&text);
                break;
            }
            if open.len().saturating_add(calls) >= DEEPEST {
                return Err(raise_named(
                    c"RecursionError",
                    &["maximum recursion depth exceeded while encoding a JSON object".into()],
                ));
            }
            if let Some(items) = self.items(&value)? {
                let empty = match &items {
                    Items::Array(items) => items.is_empty(),
                    Items::Object(items) => items.is_empty(),
                };
                if empty {
                    self.out.extend_from_slice(match items {
                        Items::Array(_) => b"[]",
                        Items::Object(_) => b"{}",
                    });
                    break;
                }
                self.mark(&value, &mut markers)?;
                self.out.push(match items {
                    Items::Array(_) => b'[',
                    Items::Object(_) => b'{',
                });
                open.push(Open {
                    items,
                    next: 0,
                    started: false,
                    roots,
                    markers,
                });
                self.newline(open.len());
                return Ok(());
            }
            if let Some(held) = held_value(&value)? {
                value = held;
                continue;
            }
            self.mark(&value, &mut markers)?;
            let Some(default) = &self.default else {
                return Err(type_error(&format!(
                    "Object of type {} is not JSON serializable",
                    value.type_name()
                )));
            };
            value = default.call(&[Py::Obj(value)])?;
            self.roots.push(&value);
            calls = calls.saturating_add(1);
        }
        for marker in &markers {
            self.markers.remove(marker);
        }
        self.roots.truncate(roots);
        Ok(())
    }

    fn mark(&mut self, value: &Obj, markers: &mut Vec<usize>) -> PyResult<()> {
        let marker = address(value);
        if self.check_circular && marker != 0 {
            if !self.markers.insert(marker) {
                return Err(value_error("Circular reference detected"));
            }
            markers.push(marker);
        }
        Ok(())
    }

    /// The items of a list, tuple or dict. A snapshot keeps them alive while
    /// `default` runs, because it may change the container.
    fn items(&self, value: &Obj) -> PyResult<Option<Items>> {
        if let Some(items) = value.sequence() {
            self.keep(&items);
            return Ok(Some(Items::Array(items)));
        }
        for class in [
            ffi::py_PredefinedType_tp_list,
            ffi::py_PredefinedType_tp_tuple,
        ] {
            if value.is_instance(predefined_type(class)) {
                let mut items = Vec::new();
                let snapshot = Kept::new(new_list());
                value.for_each(|item| {
                    append(&snapshot.get(), &item);
                    items.push(item);
                    Ok(())
                })?;
                self.roots.push(&snapshot.get());
                return Ok(Some(Items::Array(items)));
            }
        }
        if !value.is_instance(predefined_type(ffi::py_PredefinedType_tp_dict)) {
            // The names of an object, as `vars()` and `__dict__` give them.
            if !value.is_instance(predefined_type(ffi::py_PredefinedType_tp_namedict)) {
                return Ok(None);
            }
            let dict = builtin(c"dict").ok_or_else(|| type_error("dict() is not available"))?;
            let names = dict.call(&[Py::Obj(*value)])?;
            self.roots.push(&names);
            return self.items(&names);
        }
        let mut items = entries(value)?;
        if self.default.is_some() {
            let both: Vec<Obj> = items.iter().flat_map(|(key, item)| [*key, *item]).collect();
            self.keep(&both);
        }
        if self.sort_keys && items.len() > 1 {
            items = sorted(&items, &self.roots)?;
        }
        Ok(Some(Items::Object(items)))
    }

    fn keep(&self, items: &[Obj]) {
        if self.default.is_some() && items.iter().any(|item| address(item) != 0) {
            let snapshot = new_list();
            for item in items {
                append(&snapshot, item);
            }
            self.roots.push(&snapshot);
        }
    }
}

/// Sort entries like `sorted(mapping.items())`.
fn sorted(items: &[(Obj, Obj)], roots: &Roots) -> PyResult<Vec<(Obj, Obj)>> {
    let texts = items.iter().all(|(key, _)| key.is_str());
    if texts {
        // UTF-8 sorts like the code points it encodes.
        let mut keyed: Vec<(Vec<u8>, (Obj, Obj))> = items
            .iter()
            .map(|entry| (with_text(&entry.0, <[u8]>::to_vec), *entry))
            .collect();
        keyed.sort_by(|left, right| left.0.cmp(&right.0));
        return Ok(keyed.into_iter().map(|(_, entry)| entry).collect());
    }
    let pairs = items
        .iter()
        .map(|(key, value)| Py::Tuple(vec![Py::Obj(*key), Py::Obj(*value)]))
        .collect();
    let sorted = builtin(c"sorted").ok_or_else(|| type_error("sorted() is not available"))?;
    let result = sorted.call(&[Py::List(pairs)])?;
    roots.push(&result);
    let pairs = result.sequence().unwrap_or_default();
    Ok(pairs
        .iter()
        .filter_map(|pair| match pair.sequence()?.as_slice() {
            [key, value] => Some((*key, *value)),
            _ => None,
        })
        .collect())
}

/// Append `text` as a JSON string.
pub fn write_string(out: &mut Vec<u8>, text: &[u8], ascii: bool) {
    out.reserve(text.len().saturating_add(2));
    out.push(b'"');
    let mut rest = text;
    while let Some((&first, tail)) = rest.split_first() {
        let plain = rest
            .iter()
            .take_while(|&&byte| {
                byte >= 0x20 && byte != b'"' && byte != b'\\' && (!ascii || byte < 0x7f)
            })
            .count();
        if plain > 0 {
            let (copied, tail) = rest.split_at(plain);
            out.extend_from_slice(copied);
            rest = tail;
            continue;
        }
        rest = tail;
        match first {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            8 => out.extend_from_slice(b"\\b"),
            12 => out.extend_from_slice(b"\\f"),
            0..0x80 => write_escape(out, u32::from(first)),
            _ => {
                let wide = text.get(text.len().saturating_sub(rest.len()).saturating_sub(1)..);
                let (code, size) = wide
                    .and_then(next_code_point)
                    .unwrap_or_else(|| (u32::from(first), 1));
                rest = rest.get(size.saturating_sub(1)..).unwrap_or_default();
                if let Some(pair) = code.checked_sub(0x10000) {
                    write_escape(out, pair >> 10 | 0xd800);
                    write_escape(out, pair & 0x3ff | 0xdc00);
                } else {
                    write_escape(out, code);
                }
            }
        }
    }
    out.push(b'"');
}

fn write_escape(out: &mut Vec<u8>, code: u32) {
    out.extend_from_slice(format!("\\u{code:04x}").as_bytes());
}
