//! `struct`, following `Modules/_struct.c` of `CPython` 3.12.

use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, Args, Error, Obj, Py, PyResult, Raised, bind, callback, raise};
use crate::native::{NativeModule, NativeModuleKind, Value};

#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r#"
class error(Exception):
    pass


def pack(format, *values):
    return _pack("pack", format, values)


def pack_into(format, buffer, offset, *values):
    encoded = _pack("pack_into", format, values)
    if type(buffer).__name__ not in ("bytearray", "array"):
        raise TypeError(f"argument must be read-write bytes-like object, not {type(buffer).__name__}")
    size = len(encoded)
    length = len(buffer)
    if offset < 0:
        if offset + size > 0:
            raise error(f"no space to pack {size} bytes at offset {offset}")
        if offset + length < 0:
            raise error(f"offset {offset} out of range for {length}-byte buffer")
        offset += length
    if offset + size > length:
        raise error(f"pack_into requires a buffer of at least {offset + size} bytes for packing "
                    f"{size} bytes at offset {offset} (actual buffer size is {length})")
    for index in range(size):
        buffer[offset + index] = encoded[index]


def unpack_from(format, buffer, offset=0):
    size = calcsize(format)
    length = len(buffer)
    if offset < 0:
        if offset + size > 0:
            raise error(f"not enough data to unpack {size} bytes at offset {offset}")
        if offset + length < 0:
            raise error(f"offset {offset} out of range for {length}-byte buffer")
        offset += length
    if offset + size > length:
        raise error(f"unpack_from requires a buffer of at least {offset + size} bytes for unpacking "
                    f"{size} bytes at offset {offset} (actual buffer size is {length})")
    return unpack(format, buffer[offset:offset + size])


def iter_unpack(format, buffer):
    size = calcsize(format)
    if size == 0:
        raise error("cannot iteratively unpack with a struct of length 0")
    if len(buffer) % size:
        raise error(f"iterative unpacking requires a buffer of a multiple of {size} bytes")
    return _iterate(format, buffer, size)


def _iterate(format, buffer, size):
    for start in range(0, len(buffer), size):
        yield unpack(format, buffer[start:start + size])


class Struct:
    def __init__(self, format):
        if isinstance(format, bytes):
            format = format.decode("ascii")
        elif not isinstance(format, str):
            raise TypeError(f"Struct() argument 1 must be a str or bytes object, not {type(format).__name__}")
        self.format = format
        self.size = calcsize(format)

    def __reduce_ex__(self, protocol):
        name = "Struct" if protocol < 2 else "_struct.Struct"
        raise TypeError(f"cannot pickle '{name}' object")

    def pack(self, *values):
        return _pack("pack", self.format, values)

    def pack_into(self, buffer, offset, *values):
        return pack_into(self.format, buffer, offset, *values)

    def unpack(self, buffer):
        return unpack(self.format, buffer)

    def unpack_from(self, buffer, offset=0):
        return unpack_from(self.format, buffer, offset)

    def iter_unpack(self, buffer):
        return iter_unpack(self.format, buffer)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"struct",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    if let Some(module) = py_api::module(c"struct") {
        bind(module, c"_pack(name, format, values)", pack);
        bind(module, c"unpack(format, buffer)", unpack);
        bind(module, c"calcsize(format)", calcsize);
        py_api::run_inline_asset!(module, c"struct", "inline/struct_module.rs#SOURCE", SOURCE);
    }
}

fn error(message: &str) -> Raised {
    let class = py_api::module(c"struct").and_then(|module| module.dict_attribute(c"error"));
    match class.map(|class| class.call(&[Py::from(message)])) {
        Some(Ok(exception)) => py_api::raise_object(exception),
        Some(Err(raised)) => raised,
        None => py_api::value_error(message),
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Signed,
    Unsigned,
    Float,
    Bool,
    Char,
    Text,
    Pascal,
    Padding,
}

#[derive(Clone, Copy)]
struct Item {
    kind: Kind,
    letter: char,
    /// The values, each of `size` bytes.
    count: usize,
    size: usize,
    /// Zero bytes before the first value, which native alignment asks for.
    padding: usize,
}

struct Format {
    native: bool,
    big_endian: bool,
    items: Vec<Item>,
    values: usize,
    size: usize,
}

/// The kind, size and alignment of a format letter.
const fn letter_kind(letter: u8, native: bool) -> Option<(Kind, usize)> {
    Some(match letter {
        b'b' => (Kind::Signed, 1),
        b'B' => (Kind::Unsigned, 1),
        b'h' => (Kind::Signed, 2),
        b'H' => (Kind::Unsigned, 2),
        b'i' => (Kind::Signed, 4),
        b'I' => (Kind::Unsigned, 4),
        b'l' => (Kind::Signed, if native { 8 } else { 4 }),
        b'L' => (Kind::Unsigned, if native { 8 } else { 4 }),
        b'n' if native => (Kind::Signed, 8),
        b'N' | b'P' if native => (Kind::Unsigned, 8),
        b'q' => (Kind::Signed, 8),
        b'Q' => (Kind::Unsigned, 8),
        b'e' => (Kind::Float, 2),
        b'f' => (Kind::Float, 4),
        b'd' => (Kind::Float, 8),
        b'?' => (Kind::Bool, 1),
        b'c' => (Kind::Char, 1),
        b's' => (Kind::Text, 1),
        b'p' => (Kind::Pascal, 1),
        b'x' => (Kind::Padding, 1),
        _ => return None,
    })
}

const TOO_LONG: &str = "total struct size too long";

fn parse_format(source: &[u8]) -> Result<Format, &'static str> {
    let (native, big_endian, mut rest) = match source.split_first() {
        Some((b'<', rest)) => (false, false, rest),
        Some((b'>' | b'!', rest)) => (false, true, rest),
        Some((b'=', rest)) => (false, cfg!(target_endian = "big"), rest),
        Some((b'@', rest)) => (true, cfg!(target_endian = "big"), rest),
        _ => (true, cfg!(target_endian = "big"), source),
    };
    let mut format = Format {
        native,
        big_endian,
        items: Vec::new(),
        values: 0,
        size: 0,
    };
    while let Some((&first, tail)) = rest.split_first() {
        if matches!(first, b' ' | b'\t'..=b'\r') {
            rest = tail;
            continue;
        }
        let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let (number, after) = rest.split_at(digits);
        let mut count = usize::from(digits == 0);
        for digit in number {
            count = count
                .checked_mul(10)
                .and_then(|count| count.checked_add(usize::from(digit.saturating_sub(b'0'))))
                .ok_or(TOO_LONG)?;
        }
        let Some((&letter, after)) = after.split_first() else {
            return Err("repeat count given without format specifier");
        };
        rest = after;
        let (kind, unit) = letter_kind(letter, native).ok_or("bad char in struct format")?;
        let padding = if native {
            format
                .size
                .checked_next_multiple_of(unit)
                .and_then(|aligned| aligned.checked_sub(format.size))
                .ok_or(TOO_LONG)?
        } else {
            0
        };
        // The number before "s" and "p" is the length of one value.
        let (count, size) = match kind {
            Kind::Text | Kind::Pascal => (1, count),
            _ => (count, unit),
        };
        format.size = size
            .checked_mul(count)
            .and_then(|length| length.checked_add(padding))
            .and_then(|length| length.checked_add(format.size))
            .filter(|&total| isize::try_from(total).is_ok())
            .ok_or(TOO_LONG)?;
        if !matches!(kind, Kind::Padding) {
            format.values = format.values.checked_add(count).ok_or(TOO_LONG)?;
        }
        format.items.push(Item {
            kind,
            letter: char::from(letter),
            count,
            size,
            padding,
        });
    }
    Ok(format)
}

fn format_argument(arguments: &Args, index: usize) -> PyResult<Format> {
    let value = arguments.get(index)?;
    let source = value.str_bytes().or_else(|| value.bytes()).ok_or_else(|| {
        py_api::type_error(&format!(
            "Struct() argument 1 must be a str or bytes object, not {}",
            value.type_name()
        ))
    })?;
    parse_format(&source).map_err(error)
}

callback!(calcsize, |arguments| {
    let size = format_argument(arguments, 0)?.size;
    i64::try_from(size)
        .map(Py::Int)
        .map_err(|_| error(TOO_LONG))
});

callback!(pack, |arguments| {
    let format = format_argument(arguments, 1)?;
    let packed = arguments.get(2)?;
    let given = packed.sequence().map_or(0, |values| values.len());
    if given != format.values {
        return Err(error(&format!(
            "{} expected {} items for packing (got {given})",
            arguments.get(0)?.string().unwrap_or_default(),
            format.values
        )));
    }
    let mut output = Vec::new();
    if i32::try_from(format.size).is_err() || output.try_reserve_exact(format.size).is_err() {
        return Err(raise(Error::Memory, "the packed result is too large"));
    }
    let mut index = 0_usize;
    for item in &format.items {
        output.resize(output.len().saturating_add(item.padding), 0);
        if matches!(item.kind, Kind::Padding) {
            output.resize(output.len().saturating_add(item.count), 0);
            continue;
        }
        for _ in 0..item.count {
            let value = packed
                .item(index)
                .ok_or_else(|| error("a value to pack is missing"))?;
            pack_value(*item, &format, &value, &mut output)?;
            index = index.saturating_add(1);
        }
    }
    Ok(Py::Bytes(output))
});

callback!(unpack, |arguments| {
    let format = format_argument(arguments, 0)?;
    let input = arguments.get(1)?.bytes_like()?;
    if input.len() != format.size {
        return Err(error(&format!(
            "unpack requires a buffer of {} bytes",
            format.size
        )));
    }
    let mut values = Vec::with_capacity(format.values);
    let mut rest = input.as_slice();
    let mut take = |length: usize| -> PyResult<&[u8]> {
        let (taken, tail) = rest
            .split_at_checked(length)
            .ok_or_else(|| error("the buffer is too short"))?;
        rest = tail;
        Ok(taken)
    };
    for item in &format.items {
        take(item.padding)?;
        if matches!(item.kind, Kind::Padding) {
            take(item.count)?;
            continue;
        }
        for _ in 0..item.count {
            values.push(unpack_value(*item, format.big_endian, take(item.size)?)?);
        }
    }
    Ok(Py::Tuple(values))
});

fn write_number(output: &mut Vec<u8>, little: &[u8], big_endian: bool) {
    if big_endian {
        output.extend(little.iter().rev());
    } else {
        output.extend_from_slice(little);
    }
}

fn pack_value(item: Item, format: &Format, value: &Obj, output: &mut Vec<u8>) -> PyResult<()> {
    let big_endian = format.big_endian;
    match item.kind {
        Kind::Signed | Kind::Unsigned => {
            let bytes = integer_argument(item, value)?.to_le_bytes();
            let bytes = bytes.get(..item.size).unwrap_or(&bytes);
            write_number(output, bytes, big_endian);
        }
        Kind::Float => {
            let number = float_argument(value)?;
            let too_large = || {
                if value.value().integer().is_some() {
                    return error("int too large to convert");
                }
                raise(
                    Error::Overflow,
                    &format!("float too large to pack with {} format", item.letter),
                )
            };
            match item.size {
                2 => {
                    let half = half_from(number).ok_or_else(too_large)?;
                    write_number(output, &half.to_le_bytes(), big_endian);
                }
                4 => {
                    let single = single_from(number);
                    // CPython converts like C when the format is native.
                    if !format.native && number.is_finite() && !single.is_finite() {
                        return Err(too_large());
                    }
                    write_number(output, &single.to_le_bytes(), big_endian);
                }
                _ => write_number(output, &number.to_le_bytes(), big_endian),
            }
        }
        Kind::Bool => output.push(u8::from(value.truthy()?)),
        Kind::Char => match value.bytes().as_deref() {
            Some(&[byte]) => output.push(byte),
            _ => {
                return Err(error("char format requires a bytes object of length 1"));
            }
        },
        Kind::Text | Kind::Pascal => {
            let text = if value.is_bytes() || value.type_name() == "bytearray" {
                value.bytes_like()?
            } else {
                return Err(error(&format!(
                    "argument for '{}' must be a bytes object",
                    item.letter
                )));
            };
            let mut room = item.size;
            if matches!(item.kind, Kind::Pascal) {
                let Some(content) = room.checked_sub(1) else {
                    return Ok(());
                };
                room = content;
                let length = text.len().min(room);
                output.push(u8::try_from(length).unwrap_or(u8::MAX));
            }
            let end = output.len().saturating_add(room);
            output.extend(text.iter().take(room));
            output.resize(end, 0);
        }
        Kind::Padding => {}
    }
    Ok(())
}

fn integer_argument(item: Item, value: &Obj) -> PyResult<i64> {
    let plain = value.value();
    if plain.integer().is_none()
        && plain.boolean().is_none()
        && value.lookup(c"__index__")?.is_none()
    {
        return Err(error("required argument is not an integer"));
    }
    let number = value.index()?;
    let bits = u32::try_from(item.size).unwrap_or(8).saturating_mul(8);
    let (low, high) = if matches!(item.kind, Kind::Signed) {
        let half = 1_i128 << bits.saturating_sub(1);
        (half.saturating_neg(), half.saturating_sub(1))
    } else {
        (0, (1_i128 << bits).saturating_sub(1))
    };
    if !(low..=high).contains(&i128::from(number)) {
        return Err(error(&format!(
            "'{}' format requires {low} <= number <= {high}",
            item.letter
        )));
    }
    Ok(number)
}

fn float_argument(value: &Obj) -> PyResult<f64> {
    if let Some(value) = value.value().boolean() {
        return Ok(f64::from(u8::from(value)));
    }
    if value.is(ffi::py_PredefinedType_tp_float) || value.is(ffi::py_PredefinedType_tp_int) {
        return value.float();
    }
    if !value.is_str() {
        for name in [c"__float__", c"__index__"] {
            if let Some(method) = value.lookup(name)? {
                return method.call(&[])?.float();
            }
        }
    }
    Err(error("required argument is not a float"))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "The f format asks for the nearest single precision number."
)]
const fn single_from(number: f64) -> f32 {
    number as f32
}

/// The nearest half precision number, or `None` when it would be infinite.
fn half_from(number: f64) -> Option<u16> {
    let sign = if number.is_sign_negative() { 0x8000 } else { 0 };
    if number.is_nan() {
        return Some(sign | 0x7e00);
    }
    if number.is_infinite() {
        return Some(sign | 0x7c00);
    }
    let bits = number.abs().to_bits();
    let exponent = i64::try_from(bits >> 52).ok()?.checked_sub(1023)?;
    if exponent < -25 {
        return Some(sign);
    }
    if exponent > 15 {
        return None;
    }
    let mantissa = bits & ((1 << 52) - 1) | 1 << 52;
    // A half has 10 bits after the first one, and fewer below 2^-14.
    let lost = u32::try_from((-14_i64).checked_sub(exponent)?.max(0).checked_add(42)?).ok()?;
    let kept = mantissa >> lost;
    let rest = mantissa & (1_u64 << lost).checked_sub(1)?;
    let middle = 1_u64 << lost.checked_sub(1)?;
    let up = rest > middle || rest == middle && kept & 1 == 1;
    // Rounding up can carry into the exponent, which is correct.
    let scale = u64::try_from(exponent.checked_add(14)?.max(0)).ok()?;
    let result = (scale << 10)
        .checked_add(kept)?
        .checked_add(u64::from(up))?;
    u16::try_from(result)
        .ok()
        .filter(|&half| half < 0x7c00)
        .map(|half| sign | half)
}

fn half_to(half: u16) -> f64 {
    let mantissa = f64::from(half & 0x3ff);
    let exponent = i32::from(half >> 10 & 0x1f);
    let number = match exponent {
        0 => mantissa * f64::exp2(-24.0),
        31 if mantissa == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (mantissa + 1024.0) * f64::exp2(f64::from(exponent.saturating_sub(25))),
    };
    if half & 0x8000 == 0 { number } else { -number }
}

/// The bits of a number of up to eight bytes.
fn read_number(input: &[u8], big_endian: bool) -> u64 {
    let join = |number: u64, byte: &u8| number << 8 | u64::from(*byte);
    if big_endian {
        input.iter().fold(0, join)
    } else {
        input.iter().rev().fold(0, join)
    }
}

fn unpack_value(item: Item, big_endian: bool, input: &[u8]) -> PyResult<Py> {
    Ok(match item.kind {
        Kind::Unsigned => Py::Int(i64::try_from(read_number(input, big_endian)).map_err(|_| {
            raise(
                Error::Overflow,
                "integer overflow: the result does not fit in a 64-bit int",
            )
        })?),
        Kind::Signed => {
            // Moving the sign to the top and back repeats it.
            let unused =
                64_u32.saturating_sub(u32::try_from(item.size).unwrap_or(8).saturating_mul(8));
            Py::Int((read_number(input, big_endian) << unused).cast_signed() >> unused)
        }
        Kind::Float => {
            let bits = read_number(input, big_endian);
            Py::Float(match item.size {
                2 => half_to(u16::try_from(bits).unwrap_or_default()),
                4 => f64::from(f32::from_bits(u32::try_from(bits).unwrap_or_default())),
                _ => f64::from_bits(bits),
            })
        }
        Kind::Bool => Py::Bool(input.iter().any(|&byte| byte != 0)),
        Kind::Char | Kind::Text => Py::Bytes(input.to_vec()),
        Kind::Pascal => {
            let (length, content) = input.split_first().unwrap_or((&0, &[]));
            Py::Bytes(content.iter().take(usize::from(*length)).copied().collect())
        }
        Kind::Padding => Py::None,
    })
}
