use kipferl_pocketpy_sys as ffi;

use super::py_api::{Args, Py, PyResult, callback, type_error as wrong_type};
use super::regex_core::digit_value;
use crate::native::bind_type_method;

pub(super) fn register() {
    let methods: &[(&std::ffi::CStr, crate::native::Callback)] = &[
        (c"isdigit", isdigit),
        (c"isalpha", isalpha),
        (c"isalnum", isalnum),
        (c"isspace", isspace),
        (c"islower", islower),
        (c"istitle", istitle),
        (c"isdecimal", isdecimal),
        (c"isnumeric", isnumeric),
        (c"isidentifier", isidentifier),
        (c"isprintable", isprintable),
        (c"isascii", isascii),
        (c"upper", upper),
        (c"lower", lower),
    ];
    for &(name, callback) in methods {
        bind_type_method(
            crate::native::predefined_type(ffi::py_PredefinedType_tp_str),
            name,
            callback,
        );
    }
    bind_type_method(
        crate::native::predefined_type(ffi::py_PredefinedType_tp_str),
        c"isupper",
        isupper,
    );
}

callback!(upper, |arguments| Ok(Py::Str(change_case(
    receiver(arguments)?,
    <[u8]>::make_ascii_uppercase,
    str::to_uppercase
))));

callback!(lower, |arguments| Ok(Py::Str(change_case(
    receiver(arguments)?,
    <[u8]>::make_ascii_lowercase,
    str::to_lowercase
))));

fn receiver(arguments: &Args) -> PyResult<Vec<u8>> {
    if arguments.len() != 1 {
        return Err(wrong_type("expected no arguments"));
    }
    arguments
        .get(0)?
        .str_bytes()
        .ok_or_else(|| wrong_type("expected string"))
}

/// Text with a lone surrogate is not valid UTF-8; its valid parts change too.
fn change_case(mut text: Vec<u8>, ascii: fn(&mut [u8]), full: fn(&str) -> String) -> Vec<u8> {
    if text.is_ascii() {
        ascii(&mut text);
        return text;
    }
    let mut changed = Vec::with_capacity(text.len());
    for chunk in text.utf8_chunks() {
        changed.extend_from_slice(full(chunk.valid()).as_bytes());
        changed.extend_from_slice(chunk.invalid());
    }
    changed
}

/// `isalpha()` and the like: every character passes, and there is at least one.
fn every(arguments: &Args, passes: fn(char) -> bool) -> PyResult<Py> {
    let text = receiver(arguments)?;
    // text with a lone surrogate is not valid UTF-8
    let every =
        std::str::from_utf8(&text).is_ok_and(|text| !text.is_empty() && text.chars().all(passes));
    Ok(Py::Bool(every))
}

/// `isupper()` and `islower()`: there is a letter of the wanted case, and none
/// of another case.
fn cased(arguments: &Args, wanted: fn(char) -> bool, unwanted: fn(char) -> bool) -> PyResult<Py> {
    let text = receiver(arguments)?;
    let mut found = false;
    for character in text.utf8_chunks().flat_map(|chunk| chunk.valid().chars()) {
        if unwanted(character) || is_title(character) {
            return Ok(Py::Bool(false));
        }
        found |= wanted(character);
    }
    Ok(Py::Bool(found))
}

/// Letters such as \u{01C5} are in title case: neither upper nor lower.
fn is_title(character: char) -> bool {
    !character.is_ascii()
        && !character.is_uppercase()
        && !character.is_lowercase()
        && character.is_alphabetic()
        && !character.to_lowercase().eq([character])
}

fn is_letter(character: char) -> bool {
    character.is_alphabetic() && !character.is_numeric()
}

fn is_letter_or_number(character: char) -> bool {
    character.is_alphabetic() || character.is_numeric()
}

fn is_decimal(character: char) -> bool {
    character.is_ascii_digit() || (!character.is_ascii() && digit_value(character).is_some())
}

/// Digits that are not decimal, such as superscripts and circled digits.
const OTHER_DIGITS: &[(u32, u32)] = &[
    (0xb2, 0xb3),
    (0xb9, 0xb9),
    (0x1369, 0x1371),
    (0x19da, 0x19da),
    (0x2070, 0x2070),
    (0x2074, 0x2079),
    (0x2080, 0x2089),
    (0x2460, 0x2468),
    (0x2474, 0x247c),
    (0x2488, 0x2490),
    (0x24ea, 0x24ea),
    (0x24f5, 0x24fd),
    (0x24ff, 0x24ff),
    (0x2776, 0x277e),
    (0x2780, 0x2788),
    (0x278a, 0x2792),
    (0x10a40, 0x10a43),
    (0x10e60, 0x10e68),
    (0x11052, 0x1105a),
    (0x1f100, 0x1f10a),
];

fn is_digit(character: char) -> bool {
    let code = u32::from(character);
    is_decimal(character)
        || OTHER_DIGITS
            .iter()
            .any(|&(first, last)| (first..=last).contains(&code))
}

pub(super) fn is_space(character: char) -> bool {
    character.is_whitespace() || ('\x1c'..='\x1f').contains(&character)
}

/// The standard library knows this only as what `escape_debug` leaves alone. A
/// combining character counts as printable after another character.
fn is_printable(character: char) -> bool {
    if character.is_ascii() {
        return !character.is_ascii_control();
    }
    let mut buffer = *b"a\0\0\0\0";
    if let Some(rest) = buffer.get_mut(1..) {
        character.encode_utf8(rest);
    }
    let text = std::str::from_utf8(&buffer)
        .unwrap_or("")
        .trim_end_matches('\0');
    text.escape_debug().eq(text.chars())
}

callback!(isdigit, |arguments| every(arguments, is_digit));
callback!(isdecimal, |arguments| every(arguments, is_decimal));
callback!(isnumeric, |arguments| every(arguments, char::is_numeric));
callback!(isalpha, |arguments| every(arguments, is_letter));
callback!(isalnum, |arguments| every(arguments, is_letter_or_number));
callback!(isspace, |arguments| every(arguments, is_space));

callback!(isprintable, |arguments| {
    let text = receiver(arguments)?;
    let printable = |text: &str| text.chars().all(is_printable);
    Ok(Py::Bool(std::str::from_utf8(&text).is_ok_and(printable)))
});

callback!(isascii, |arguments| Ok(Py::Bool(
    receiver(arguments)?.is_ascii()
)));

callback!(isidentifier, |arguments| {
    let text = receiver(arguments)?;
    let starts = |character: char| character == '_' || character.is_alphabetic();
    let valid = std::str::from_utf8(&text).is_ok_and(|text| {
        text.starts_with(starts)
            && text
                .chars()
                .all(|character| starts(character) || character.is_numeric())
    });
    Ok(Py::Bool(valid))
});

callback!(isupper, |arguments| cased(
    arguments,
    char::is_uppercase,
    char::is_lowercase
));

callback!(islower, |arguments| cased(
    arguments,
    char::is_lowercase,
    char::is_uppercase
));

callback!(istitle, |arguments| {
    let text = receiver(arguments)?;
    let mut after_cased = false;
    let mut found = false;
    for character in text.utf8_chunks().flat_map(|chunk| chunk.valid().chars()) {
        let first = character.is_uppercase() || is_title(character);
        let cased = first || character.is_lowercase();
        if cased && first == after_cased {
            return Ok(Py::Bool(false));
        }
        after_cased = cased;
        found |= cased;
    }
    Ok(Py::Bool(found))
});
