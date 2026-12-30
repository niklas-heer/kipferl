//! Functions and methods of built-in types that the engine does not have.
use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Args, Kept, Obj, Py, PyResult, Raised, attempt, bind, builtin, callback, method, module,
    property, type_error, type_object, value_error,
};
use super::py_containers::{entries, insert, integer, new_dict, none, with_text};
use super::text_methods::{arity, bind_wrapped};
use crate::native::predefined_type;

unsafe extern "C" {
    fn py_dict_getitem_by_int(dict: ffi::py_Ref, key: i64) -> c_int;
    fn py_tpbase(value_type: ffi::py_Type) -> ffi::py_Type;
}

/// The engine derives `bool` from `object`.
const BOOL: ffi::py_PredefinedType = ffi::py_PredefinedType_tp_bool;
const PREDEFINED_DICT: ffi::py_PredefinedType = ffi::py_PredefinedType_tp_dict;

callback!(oct, |arguments| {
    let given = arguments.get(0)?.sequence().unwrap_or_default();
    let [value] = &given[..] else {
        let given = given.len();
        return Err(type_error(&format!(
            "oct() takes exactly one argument ({given} given)"
        )));
    };
    let value = value.index()?;
    let sign = if value < 0 { "-" } else { "" };
    Ok(Py::from(format!("{sign}0o{:o}", value.unsigned_abs())))
});

/// The class and those it derives from, nearest first.
fn line_of_classes(arguments: &Args) -> PyResult<Vec<Py>> {
    let class = arguments.get(0)?;
    let mut next = class.as_type();
    let mut classes = Vec::new();
    while let Some(value_type) = next.filter(|value_type| *value_type > 0) {
        classes.push(type_object(value_type).to_py());
        next = Some(if value_type == predefined_type(BOOL) {
            predefined_type(ffi::py_PredefinedType_tp_int)
        } else {
            // SAFETY: the number belongs to a live type.
            unsafe { py_tpbase(value_type) }
        });
    }
    Ok(classes)
}

callback!(mro_tuple, |arguments| line_of_classes(arguments)
    .map(Py::Tuple));

callback!(mro, |arguments| {
    arity(arguments, "mro", 0, 0)?;
    line_of_classes(arguments).map(Py::List)
});

callback!(bases, |arguments| {
    let base = line_of_classes(arguments)?.into_iter().skip(1).take(1);
    Ok(Py::Tuple(base.collect()))
});

/// Whether two values are the same object or equal.
fn equal(left: &Obj, right: &Obj) -> PyResult<bool> {
    // SAFETY: both values are live; the engine reports errors with -1.
    let result = unsafe {
        if ffi::py_isidentical(left.raw(), right.raw()) {
            return Ok(true);
        }
        ffi::py_equal(left.raw(), right.raw())
    };
    if result < 0 {
        Err(Raised)
    } else {
        Ok(result != 0)
    }
}

callback!(tuple_count, |arguments| {
    arity(arguments, "count", 1, 1)?;
    let wanted = arguments.get(1)?;
    let mut count = 0_i64;
    for item in arguments.get(0)?.sequence().unwrap_or_default() {
        count = count.saturating_add(i64::from(equal(&item, &wanted)?));
    }
    Ok(Py::Int(count))
});

callback!(tuple_index, |arguments| {
    arity(arguments, "index", 1, 3)?;
    let wanted = arguments.get(1)?;
    let items = arguments.get(0)?.sequence().unwrap_or_default();
    let place = |at: usize, missing: usize| {
        arguments.optional(at).map_or(Ok(missing), |bound| {
            let bound = bound.index()?;
            let distance = usize::try_from(bound.unsigned_abs()).unwrap_or(usize::MAX);
            Ok(if bound < 0 {
                items.len().saturating_sub(distance)
            } else {
                distance
            })
        })
    };
    let (start, stop) = (place(2, 0)?, place(3, items.len())?);
    for (at, item) in items.iter().enumerate().take(stop).skip(start) {
        if equal(item, &wanted)? {
            return Ok(Py::Int(i64::try_from(at).unwrap_or(i64::MAX)));
        }
    }
    Err(value_error("tuple.index(x): x not in tuple"))
});

/// The value of an `int` or `bool`.
fn whole(value: &Obj) -> PyResult<Option<i64>> {
    if value.is(BOOL) {
        return value.index().map(Some);
    }
    Ok(value.value().integer())
}

/// The entry of a `translate` table for one character.
fn replacement(table: &Obj, lookup: Option<&Kept>, code: u32) -> PyResult<Option<Obj>> {
    let Some(lookup) = lookup else {
        // SAFETY: `lookup` is only absent for exact dictionaries.
        return match unsafe { py_dict_getitem_by_int(table.raw(), i64::from(code)) } {
            0 => Ok(None),
            // SAFETY: the item is now in the return register.
            1 => Ok(Some(unsafe { Obj::read(ffi::py_retval()) })),
            _ => Err(Raised),
        };
    };
    let error = builtin(c"LookupError").and_then(|class| class.as_type());
    let find = || lookup.get().call(&[Py::Int(i64::from(code))]);
    error.map_or_else(|| find().map(Some), |error| attempt(error, find))
}

/// Append a character by number. Python also allows halves of a pair.
fn push_character(text: &mut Vec<u8>, code: i64) -> PyResult<()> {
    let low = |shift: u32| 0x80 | u8::try_from((code >> shift) & 0x3f).unwrap_or(0);
    if let Some(character) = u32::try_from(code).ok().and_then(char::from_u32) {
        text.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
    } else if (0xd800..0xe000).contains(&code) {
        text.extend([0xed, low(6), low(0)]);
    } else {
        return Err(value_error("character mapping must be in range(0x110000)"));
    }
    Ok(())
}

callback!(translate, |arguments| {
    arity(arguments, "translate", 1, 1)?;
    let (subject, table) = (arguments.get(0)?, arguments.get(1)?);
    let characters: Vec<(u32, usize)> = with_text(&subject, |text| {
        String::from_utf8_lossy(text)
            .chars()
            .map(|character| (u32::from(character), character.len_utf8()))
            .collect()
    });
    let lookup = if table.is(PREDEFINED_DICT) || characters.is_empty() {
        None
    } else {
        let Some(lookup) = table.lookup(c"__getitem__")? else {
            return Err(type_error(&format!(
                "'{}' object is not subscriptable",
                table.type_name()
            )));
        };
        Some(Kept::new(lookup))
    };
    let mut result = Vec::with_capacity(characters.len());
    let mut at = 0_usize;
    for (code, size) in characters {
        let end = at.saturating_add(size);
        match replacement(&table, lookup.as_ref(), code)? {
            None => with_text(&subject, |text| {
                result.extend_from_slice(text.get(at..end).unwrap_or_default());
            }),
            Some(value) if value.is_none() => {}
            Some(value) if value.is_str() => {
                with_text(&value, |text| result.extend_from_slice(text));
            }
            Some(value) => match whole(&value)? {
                Some(code) => push_character(&mut result, code)?,
                None => {
                    return Err(type_error(
                        "character mapping must return integer, None or str",
                    ));
                }
            },
        }
        at = end;
    }
    Ok(Py::Str(result))
});

/// The numbers of the characters in an argument of `str.maketrans`.
fn codes(value: &Obj, error: &str) -> PyResult<Vec<i64>> {
    if !value.is_str() {
        let kind = value.type_name();
        return Err(type_error(&error.replace("{}", &kind)));
    }
    Ok(with_text(value, |text| {
        String::from_utf8_lossy(text)
            .chars()
            .map(|character| i64::from(u32::from(character)))
            .collect()
    }))
}

callback!(maketrans, |arguments| {
    let given = arguments.get(0)?.sequence().unwrap_or_default();
    let (from, to, gone) = match given[..] {
        [from] => (from, None, None),
        [from, to] => (from, Some(to), None),
        [from, to, gone] => (from, Some(to), Some(gone)),
        _ => {
            let (bound, plural) = if given.is_empty() {
                ("least 1", "")
            } else {
                ("most 3", "s")
            };
            let given = given.len();
            return Err(type_error(&format!(
                "maketrans expected at {bound} argument{plural}, got {given}"
            )));
        }
    };
    let table = Kept::new(new_dict());
    let Some(to) = to else {
        if !from.is(PREDEFINED_DICT) {
            return Err(type_error(
                "if you give only one argument to maketrans it must be a dict",
            ));
        }
        for (key, value) in entries(&from)? {
            let key = if key.is_str() {
                let [code] = codes(&key, "")?[..] else {
                    return Err(value_error(
                        "string keys in translate table must be of length 1",
                    ));
                };
                integer(code)
            } else if whole(&key)?.is_some() {
                key
            } else {
                return Err(type_error(
                    "keys in translate table must be strings or integers",
                ));
            };
            insert(&table.get(), &key, &value)?;
        }
        return Ok(table.get().to_py());
    };
    let from = codes(
        &from,
        "first maketrans argument must be a string if there is a second argument",
    )?;
    let to = codes(&to, "maketrans() argument 2 must be str, not {}")?;
    let gone = gone.map_or(Ok(Vec::new()), |gone| {
        codes(&gone, "maketrans() argument 3 must be str, not {}")
    })?;
    if from.len() != to.len() {
        return Err(value_error(
            "the first two maketrans arguments must have equal length",
        ));
    }
    for (from, to) in from.into_iter().zip(to) {
        insert(&table.get(), &integer(from), &integer(to))?;
    }
    for code in gone {
        insert(&table.get(), &integer(code), &none())?;
    }
    Ok(table.get().to_py())
});

pub(super) fn register() {
    if let Some(builtins) = module(c"builtins") {
        bind(builtins, c"oct(*number)", oct);
    }
    let class = predefined_type(ffi::py_PredefinedType_tp_type);
    property(class, c"__mro__", mro_tuple);
    property(class, c"__bases__", bases);
    method(class, c"mro", mro);
    let tuple = predefined_type(ffi::py_PredefinedType_tp_tuple);
    method(tuple, c"count", tuple_count);
    method(tuple, c"index", tuple_index);
    let text = predefined_type(ffi::py_PredefinedType_tp_str);
    method(text, c"translate", translate);
    bind_wrapped(
        type_object(text),
        c"staticmethod",
        c"maketrans",
        c"maketrans(*tables)",
        maketrans,
    );
}
