//! `urllib.parse`. The functions are in `python/urllib_parse.py`; the loops over
//! single bytes are here.

use std::net::{Ipv4Addr, Ipv6Addr};

use super::py_api::{self, Py, bind, callback, type_error};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"urllib.parse",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    let Some(module) = py_api::module(c"urllib.parse") else {
        return;
    };
    bind(module, c"_quote(data, safe)", quote);
    bind(module, c"_unquote(text)", unquote);
    bind(module, c"_ip_version(text)", ip_version);
    py_api::run_python_asset!(module, c"urllib.parse", "python/urllib_parse.py");
}

callback!(quote, |arguments| {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let data = arguments.get(0)?.bytes_like()?;
    let safe = arguments.get(1)?.bytes_like()?;
    let mut output = Vec::with_capacity(data.len());
    for byte in data {
        if byte.is_ascii_alphanumeric()
            || b"_.-~".contains(&byte)
            || (byte.is_ascii() && safe.contains(&byte))
        {
            output.push(byte);
            continue;
        }
        output.push(b'%');
        for digit in [byte >> 4, byte & 15] {
            if let Some(digit) = DIGITS.get(usize::from(digit)) {
                output.push(*digit);
            }
        }
    }
    Ok(Py::Str(output))
});

callback!(unquote, |arguments| {
    let input = arguments.get(0)?;
    let input = input.str_bytes().map_or_else(|| input.bytes_like(), Ok)?;
    let mut bytes = input.as_slice();
    let mut output = Vec::with_capacity(bytes.len());
    while let Some((&first, rest)) = bytes.split_first() {
        if first == b'%'
            && let [high, low, tail @ ..] = rest
            && let (Some(high), Some(low)) = (hex_value(*high), hex_value(*low))
        {
            output.push((high << 4) | low);
            bytes = tail;
            continue;
        }
        output.push(first);
        bytes = rest;
    }
    Ok(Py::Bytes(output))
});

// 4 or 6, or 0 for a text that is no address.
callback!(ip_version, |arguments| {
    let text = arguments
        .get(0)?
        .str_bytes()
        .ok_or_else(|| type_error("an address must be a str"))?;
    let text = String::from_utf8_lossy(&text);
    if text.parse::<Ipv4Addr>().is_ok() {
        return Ok(Py::Int(4));
    }
    let (address, zone) = text
        .split_once('%')
        .map_or((&*text, None), |(address, zone)| (address, Some(zone)));
    let zone_is_valid = zone.is_none_or(|zone| !zone.is_empty() && !zone.contains('%'));
    let is_address = address.parse::<Ipv6Addr>().is_ok();
    Ok(Py::Int(if is_address && zone_is_valid { 6 } else { 0 }))
});

fn hex_value(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}
