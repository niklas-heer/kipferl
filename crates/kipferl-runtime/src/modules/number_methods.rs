//! Methods of `int`, `bool` and `float` that the engine does not have.
//!
//! The engine derives `bool` from `object`, so `bool` gets the methods of
//! `int` a second time.
use std::ffi::CStr;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Args, Error, Kept, Obj, Py, PyResult, Raised, bind, builtin, callback, method, property, raise,
    type_error, type_object, value_error,
};
use super::text_methods::{arity, bind_wrapped};
use crate::native::{Callback, predefined_type};

fn too_large() -> Raised {
    raise(
        Error::Overflow,
        "integer overflow: the result does not fit in a 64-bit int",
    )
}

/// The receiver of a method without arguments.
fn whole(arguments: &Args, name: &str) -> PyResult<i64> {
    arity(arguments, name, 0, 0)?;
    arguments.get(0)?.index()
}

fn real(arguments: &Args, name: &str) -> PyResult<f64> {
    arity(arguments, name, 0, 0)?;
    arguments.get(0)?.float()
}

callback!(int_itself, |a| whole(a, "conjugate").map(Py::Int));
callback!(int_zero, |_| Ok(Py::Int(0)));
callback!(int_one, |_| Ok(Py::Int(1)));
callback!(bool_negated, |a| Ok(Py::Int(
    whole(a, "__neg__")?.saturating_neg()
)));
callback!(int_is_integer, |a| whole(a, "is_integer")
    .map(|_| Py::Bool(true)));
callback!(int_truth, |a| Ok(Py::Bool(whole(a, "__bool__")? != 0)));
callback!(int_float, |a| {
    arity(a, "__float__", 0, 0)?;
    a.get(0)?.float().map(Py::Float)
});
callback!(int_ratio, |a| {
    let value = whole(a, "as_integer_ratio")?;
    Ok(Py::Tuple(vec![Py::Int(value), Py::Int(1)]))
});
callback!(int_bit_length, |a| {
    let value = whole(a, "bit_length")?.unsigned_abs();
    Ok(Py::Int(i64::from(
        u64::BITS.saturating_sub(value.leading_zeros()),
    )))
});
callback!(int_bit_count, |a| {
    let value = whole(a, "bit_count")?.unsigned_abs();
    Ok(Py::Int(i64::from(value.count_ones())))
});

/// Whether the least significant byte comes first.
fn is_little(order: &Obj, name: &str) -> PyResult<bool> {
    match order.str_bytes().as_deref() {
        Some(b"little") => Ok(true),
        Some(b"big") => Ok(false),
        Some(_) => Err(value_error("byteorder must be either 'little' or 'big'")),
        None => Err(type_error(&format!(
            "{name}() argument 'byteorder' must be str, not {}",
            order.type_name()
        ))),
    }
}

callback!(int_to_bytes, |arguments| {
    let length = arguments.get(1)?.index()?;
    let little = is_little(&arguments.get(2)?, "to_bytes")?;
    let signed = arguments.get(3)?.truthy()?;
    let value = arguments.get(0)?.index()?;
    let length =
        usize::try_from(length).map_err(|_| value_error("length argument must be non-negative"))?;
    if value < 0 && !signed {
        return Err(raise(
            Error::Overflow,
            "can't convert negative int to unsigned",
        ));
    }
    let fill = if value < 0 { u8::MAX } else { 0 };
    let bytes = value.to_le_bytes();
    let (kept, dropped) = bytes.split_at(length.min(bytes.len()));
    let sign_fits = !signed
        || kept.last().map_or(value == 0, |top| {
            (*top >= 0x80) == (value < 0) || length > bytes.len()
        });
    if dropped.iter().any(|byte| *byte != fill) || !sign_fits {
        return Err(raise(Error::Overflow, "int too big to convert"));
    }
    let mut result = Vec::new();
    result
        .try_reserve_exact(length)
        .map_err(|_| raise(Error::Memory, ""))?;
    result.extend_from_slice(kept);
    result.resize(length, fill);
    if !little {
        result.reverse();
    }
    Ok(Py::Bytes(result))
});

callback!(int_from_bytes, |arguments| {
    let source = arguments.get(1)?;
    let little = is_little(&arguments.get(2)?, "from_bytes")?;
    let signed = arguments.get(3)?.truthy()?;
    let converts = source.is_bytes()
        || source.lookup(c"__bytes__")?.is_some()
        || source.lookup(c"tobytes")?.is_some();
    if source.is_str() || !converts && source.lookup(c"__iter__")?.is_none() {
        return Err(type_error(&format!(
            "cannot convert '{}' object to bytes",
            source.type_name()
        )));
    }
    let convert = builtin(c"bytes").ok_or(Raised)?;
    // bytes() would take the `__index__` of an iterable as a size.
    let items = if converts {
        None
    } else {
        let list = builtin(c"list").ok_or(Raised)?;
        Some(Kept::new(list.call(&[source.to_py()])?))
    };
    let input = items
        .as_ref()
        .map_or_else(|| source.to_py(), |list| list.get().to_py());
    let mut bytes = convert.call(&[input])?.bytes().unwrap_or_default();
    if little {
        bytes.reverse();
    }
    let negative = signed && bytes.first().is_some_and(|top| *top >= 0x80);
    let mut value = if negative { -1 } else { 0_i64 };
    for byte in bytes {
        value = value
            .checked_mul(256)
            .and_then(|value| value.checked_add(i64::from(byte)))
            .ok_or_else(too_large)?;
    }
    let class = arguments.get(0)?;
    if class.as_type() == Some(predefined_type(ffi::py_PredefinedType_tp_int)) {
        return Ok(Py::Int(value));
    }
    class.call(&[Py::Int(value)]).map(Obj::to_py)
});

callback!(float_itself, |a| {
    real(a, "conjugate")?;
    // A new NaN would not be the same object.
    a.get(0).map(Obj::to_py)
});
callback!(float_zero, |_| Ok(Py::Float(0.0)));
callback!(float_truth, |a| {
    let value = real(a, "__bool__")?;
    Ok(Py::Bool(value.is_nan() || value.abs() > 0.0))
});
callback!(float_is_integer, |a| {
    let value = real(a, "is_integer")?;
    Ok(Py::Bool(value.is_finite() && value.fract().abs() <= 0.0))
});

fn to_int(value: f64) -> PyResult<Py> {
    let convert = builtin(c"int").ok_or(Raised)?;
    convert.call(&[Py::Float(value)]).map(Obj::to_py)
}

callback!(float_int, |a| to_int(real(a, "__trunc__")?));
callback!(float_floor, |a| to_int(real(a, "__floor__")?.floor()));
callback!(float_ceil, |a| to_int(real(a, "__ceil__")?.ceil()));

const FRACTION_BITS: u32 = 52;
const FRACTION: u64 = (1 << FRACTION_BITS) - 1;
const INFINITY: u64 = 0x7ff << FRACTION_BITS;
/// The exponent of the smallest number above zero.
const LOWEST: i64 = -1074;

/// The number as `mantissa * 2 ** exponent`, without its sign.
fn parts(value: f64) -> (u64, i64) {
    let bits = value.abs().to_bits();
    let (field, fraction) = (bits >> FRACTION_BITS, bits & FRACTION);
    let exponent = i64::try_from(field.max(1)).unwrap_or(0);
    let hidden = u64::from(field > 0) << FRACTION_BITS;
    (
        fraction | hidden,
        exponent.saturating_sub(1).saturating_add(LOWEST),
    )
}

callback!(float_ratio, |a| {
    let value = real(a, "as_integer_ratio")?;
    if value.is_nan() {
        return Err(value_error("cannot convert NaN to integer ratio"));
    }
    if value.is_infinite() {
        return Err(raise(
            Error::Overflow,
            "cannot convert Infinity to integer ratio",
        ));
    }
    let (mantissa, exponent) = parts(value);
    if mantissa == 0 {
        return Ok(Py::Tuple(vec![Py::Int(0), Py::Int(1)]));
    }
    let zeros = mantissa.trailing_zeros();
    let odd = i64::try_from(mantissa >> zeros).map_err(|_| too_large())?;
    let exponent = exponent.saturating_add(i64::from(zeros));
    let power = u32::try_from(exponent.unsigned_abs())
        .ok()
        .and_then(|power| 2_i64.checked_pow(power))
        .ok_or_else(too_large)?;
    let (top, bottom) = if exponent < 0 {
        (odd, power)
    } else {
        (odd.checked_mul(power).ok_or_else(too_large)?, 1)
    };
    let top = if value < 0.0 {
        top.saturating_neg()
    } else {
        top
    };
    Ok(Py::Tuple(vec![Py::Int(top), Py::Int(bottom)]))
});

callback!(float_hex, |a| {
    let value = real(a, "hex")?;
    let sign = if value.is_sign_negative() && !value.is_nan() {
        "-"
    } else {
        ""
    };
    if !value.is_finite() {
        let name = if value.is_nan() { "nan" } else { "inf" };
        return Ok(Py::from(format!("{sign}{name}")));
    }
    let (mantissa, exponent) = parts(value);
    if mantissa == 0 {
        return Ok(Py::from(format!("{sign}0x0.0p+0")));
    }
    let exponent = exponent.saturating_add(i64::from(FRACTION_BITS));
    let whole = mantissa >> FRACTION_BITS;
    let fraction = mantissa & FRACTION;
    Ok(Py::from(format!(
        "{sign}0x{whole}.{fraction:013x}p{exponent:+}"
    )))
});

/// `mantissa * 2 ** exponent`, plus a bit more when `more`, rounded to even.
/// `None` when it is too large.
fn compose(mantissa: u64, exponent: i64, more: bool) -> Option<f64> {
    let size = i64::from(u64::BITS.saturating_sub(mantissa.leading_zeros()));
    if size == 0 {
        return Some(0.0);
    }
    // The value lies below `2 ** top`, and small numbers keep fewer bits.
    let top = exponent.saturating_add(size);
    if top > 1024 {
        return None;
    }
    let kept = top.saturating_sub(LOWEST).min(53);
    if kept < 0 {
        return Some(0.0);
    }
    let dropped = size.saturating_sub(kept);
    let shift = u32::try_from(dropped.unsigned_abs()).ok()?;
    let mut digits = if dropped <= 0 {
        mantissa.checked_shl(shift)?
    } else {
        let digits = mantissa.checked_shr(shift).unwrap_or(0);
        let half = 1_u64.checked_shl(shift.saturating_sub(1))?;
        let rest = mantissa ^ digits.checked_shl(shift).unwrap_or(0);
        let up = rest > half || rest == half && (more || digits & 1 == 1);
        digits.saturating_add(u64::from(up))
    };
    if kept == 53 {
        // The leading digit counts as one step of the exponent field.
        let field = u64::try_from(top.saturating_add(1021)).ok()?;
        digits = digits.checked_add(field.checked_shl(FRACTION_BITS)?)?;
    }
    (digits < INFINITY).then(|| f64::from_bits(digits))
}

enum Hex {
    Invalid,
    TooLarge,
}

/// Read the text form of `float.hex`.
fn parse_hex(text: &[u8]) -> Result<f64, Hex> {
    let text = text.trim_ascii().to_ascii_lowercase();
    let (negative, text) = match text.as_slice() {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] | rest => (false, rest),
    };
    let signed = |value: f64| if negative { -value } else { value };
    match text {
        b"inf" | b"infinity" => return Ok(signed(f64::INFINITY)),
        b"nan" => return Ok(signed(f64::NAN)),
        _ => {}
    }
    let text = text.strip_prefix(b"0x").unwrap_or(text);
    let (digits, power) = text
        .iter()
        .position(|byte| *byte == b'p')
        .and_then(|at| Some((text.get(..at)?, text.get(at.checked_add(1)?..))))
        .unwrap_or((text, None));
    let (mut mantissa, mut exponent, mut more) = (0_u64, 0_i64, false);
    let (mut point, mut any) = (false, false);
    for byte in digits {
        if *byte == b'.' && !point {
            point = true;
            continue;
        }
        let digit = char::from(*byte).to_digit(16).ok_or(Hex::Invalid)?;
        any = true;
        let room = mantissa >> 60 == 0;
        if room {
            mantissa = mantissa << 4 | u64::from(digit);
        } else {
            more |= digit != 0;
        }
        let step = i64::from(!room).saturating_sub(i64::from(point));
        exponent = exponent.saturating_add(step.saturating_mul(4));
    }
    if !any {
        return Err(Hex::Invalid);
    }
    if let Some(power) = power {
        exponent = exponent.saturating_add(parse_power(power)?);
    }
    compose(mantissa, exponent, more)
        .map(signed)
        .ok_or(Hex::TooLarge)
}

/// A decimal exponent. Large ones stop growing.
fn parse_power(text: &[u8]) -> Result<i64, Hex> {
    let (negative, digits) = match text {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] | rest => (false, rest),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(Hex::Invalid);
    }
    let value = digits.iter().fold(0_i64, |value, digit| {
        let digit = i64::from(digit.wrapping_sub(b'0'));
        value.saturating_mul(10).saturating_add(digit)
    });
    Ok(if negative {
        value.saturating_neg()
    } else {
        value
    })
}

callback!(float_from_hex, |arguments| {
    let class = arguments.get(0)?;
    let text = arguments.get(1)?;
    let Some(text) = text.str_bytes() else {
        return Err(type_error("bad argument type for built-in operation"));
    };
    let value = parse_hex(&text).map_err(|error| match error {
        Hex::Invalid => value_error("invalid hexadecimal floating-point string"),
        Hex::TooLarge => raise(
            Error::Overflow,
            "hexadecimal value too large to represent as a float",
        ),
    })?;
    if class.as_type() == Some(predefined_type(ffi::py_PredefinedType_tp_float)) {
        return Ok(Py::Float(value));
    }
    class.call(&[Py::Float(value)]).map(Obj::to_py)
});

type Table = &'static [(&'static CStr, Callback)];

const INT_METHODS: Table = &[
    (c"conjugate", int_itself),
    (c"__int__", int_itself),
    (c"__index__", int_itself),
    (c"__trunc__", int_itself),
    (c"__floor__", int_itself),
    (c"__ceil__", int_itself),
    (c"__pos__", int_itself),
    (c"__float__", int_float),
    (c"__bool__", int_truth),
    (c"is_integer", int_is_integer),
    (c"as_integer_ratio", int_ratio),
    (c"bit_length", int_bit_length),
    (c"bit_count", int_bit_count),
];

const INT_PROPERTIES: Table = &[
    (c"real", int_itself),
    (c"numerator", int_itself),
    (c"imag", int_zero),
    (c"denominator", int_one),
];

const FLOAT_METHODS: Table = &[
    (c"conjugate", float_itself),
    (c"__float__", float_itself),
    (c"__pos__", float_itself),
    (c"__bool__", float_truth),
    (c"__int__", float_int),
    (c"__trunc__", float_int),
    (c"__floor__", float_floor),
    (c"__ceil__", float_ceil),
    (c"is_integer", float_is_integer),
    (c"as_integer_ratio", float_ratio),
    (c"hex", float_hex),
];

const FLOAT_PROPERTIES: Table = &[(c"real", float_itself), (c"imag", float_zero)];

fn bind_table(value_type: ffi::py_Type, methods: Table, properties: Table) {
    for (name, callback) in methods {
        method(value_type, name, *callback);
    }
    for (name, callback) in properties {
        property(value_type, name, *callback);
    }
    if let Some(round) = builtin(c"round") {
        let _ = type_object(value_type).set_dict(c"__round__", &round.to_py());
    }
}

pub(super) fn register() {
    for value_type in [
        ffi::py_PredefinedType_tp_int,
        ffi::py_PredefinedType_tp_bool,
    ] {
        let value_type = predefined_type(value_type);
        bind_table(value_type, INT_METHODS, INT_PROPERTIES);
        let class = type_object(value_type);
        bind(
            class,
            c"to_bytes(self, length=1, byteorder='big', *, signed=False)",
            int_to_bytes,
        );
        bind_wrapped(
            class,
            c"classmethod",
            c"from_bytes",
            c"from_bytes(cls, bytes, byteorder='big', *, signed=False)",
            int_from_bytes,
        );
    }
    let truth = predefined_type(ffi::py_PredefinedType_tp_bool);
    method(truth, c"__neg__", bool_negated);
    method(truth, c"__abs__", int_itself);
    let float = predefined_type(ffi::py_PredefinedType_tp_float);
    bind_table(float, FLOAT_METHODS, FLOAT_PROPERTIES);
    bind_wrapped(
        type_object(float),
        c"classmethod",
        c"fromhex",
        c"fromhex(cls, string, /)",
        float_from_hex,
    );
}
