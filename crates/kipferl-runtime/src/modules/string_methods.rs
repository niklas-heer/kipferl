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
        (c"capitalize", capitalize),
        (c"title", title),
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

callback!(capitalize, |arguments| Ok(Py::Str(titled(
    &receiver(arguments)?,
    |at_start, _| at_start
))));

callback!(title, |arguments| Ok(Py::Str(titled(
    &receiver(arguments)?,
    |_, after_letter| !after_letter
))));

/// Change every character to lower case but those that `is_first` picks, which
/// get title case. It learns whether the character starts the text, and whether
/// it follows a letter that has a case.
fn titled(text: &[u8], is_first: fn(bool, bool) -> bool) -> Vec<u8> {
    let mut changed = Vec::with_capacity(text.len());
    let (mut at_start, mut after_letter) = (true, false);
    for chunk in text.utf8_chunks() {
        // the whole text decides the lower case of a sigma
        let lower = chunk.valid().to_lowercase();
        let mut rest = lower.as_str();
        for character in chunk.valid().chars() {
            let size = character.to_lowercase().map(char::len_utf8).sum();
            let (own, later) = rest.split_at_checked(size).unwrap_or((rest, ""));
            rest = later;
            if is_first(at_start, after_letter) {
                changed.extend_from_slice(title_case(character).as_bytes());
            } else {
                changed.extend_from_slice(own.as_bytes());
            }
            after_letter = has_case(character);
            at_start = false;
        }
        changed.extend_from_slice(chunk.invalid());
        if !chunk.invalid().is_empty() {
            (at_start, after_letter) = (false, false);
        }
    }
    changed
}

fn has_case(character: char) -> bool {
    character.is_lowercase() || character.is_uppercase() || is_title(character)
}

/// The title case of Unicode, which differs from upper case only for letters
/// that stand for several ones, and for Georgian.
fn title_case(character: char) -> String {
    match character {
        '\u{1C4}'..='\u{1C6}' => return '\u{1C5}'.to_string(),
        '\u{1C7}'..='\u{1C9}' => return '\u{1C8}'.to_string(),
        '\u{1CA}'..='\u{1CC}' => return '\u{1CB}'.to_string(),
        '\u{1F1}'..='\u{1F3}' => return '\u{1F2}'.to_string(),
        // an apostrophe and an n: the letter is not the first of the two
        '\u{149}' => return "\u{2BC}N".to_owned(),
        '\u{10D0}'..='\u{10FF}'
        | '\u{1F88}'..='\u{1F8F}'
        | '\u{1F98}'..='\u{1F9F}'
        | '\u{1FA8}'..='\u{1FAF}'
        | '\u{1FBC}'
        | '\u{1FCC}'
        | '\u{1FFC}' => return character.to_string(),
        _ => {}
    }
    let mut upper = character.to_uppercase();
    if upper.len() == 1 {
        return upper.collect();
    }
    // Greek letters with an iota below keep it there: there is one letter for
    // most of them, and a mark for the others
    if upper.clone().last() == Some('\u{399}') {
        return iota_below(character).map_or_else(
            || {
                let marked: String = upper.collect();
                marked.replace('\u{399}', "\u{345}")
            },
            String::from,
        );
    }
    let first = upper.next().map(String::from).unwrap_or_default();
    first + &upper.flat_map(char::to_lowercase).collect::<String>()
}

/// The capital letter with an iota below for a small one.
fn iota_below(small: char) -> Option<char> {
    let distance = match small {
        '\u{1F80}'..='\u{1F87}' | '\u{1F90}'..='\u{1F97}' | '\u{1FA0}'..='\u{1FA7}' => 8,
        '\u{1FB3}' | '\u{1FC3}' | '\u{1FF3}' => 9,
        _ => return None,
    };
    char::from_u32(u32::from(small).saturating_add(distance))
}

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

unsafe extern "C" {
    /// The engine has the table of Unicode 15.0 for `repr()`.
    safe fn pk_is_printable(code: u32) -> bool;
}

callback!(isdigit, |arguments| every(arguments, is_digit));
callback!(isdecimal, |arguments| every(arguments, is_decimal));
callback!(isnumeric, |arguments| every(arguments, char::is_numeric));
callback!(isalpha, |arguments| every(arguments, is_letter));
callback!(isalnum, |arguments| every(arguments, is_letter_or_number));
callback!(isspace, |arguments| every(arguments, is_space));

callback!(isprintable, |arguments| {
    let text = receiver(arguments)?;
    // Text with a lone surrogate is no UTF-8, and a surrogate is not printable.
    let printable = |text: &str| {
        text.chars()
            .all(|character| pk_is_printable(character.into()))
    };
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
