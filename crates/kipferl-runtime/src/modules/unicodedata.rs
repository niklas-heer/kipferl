//! `unicodedata`: categories, widths and normal forms of Unicode 15.0, as
//! `CPython` 3.12 has them. `scripts/generate_unicode_tables.py` writes the
//! tables, which are unpacked on the first use.

use std::io::Read;
use std::sync::OnceLock;

use super::codec::code_points;
use super::py_api::{self, Args, Py, PyResult, bind, callback, type_error, value_error};
use crate::native::{NativeModule, NativeModuleKind, Value};

static PACKED: &[u8] = include_bytes!("unicode_data.bin");
static TABLES: OnceLock<Tables> = OnceLock::new();

const CATEGORIES: &[u8] = b"CcCfCnCoCsLlLmLoLtLuMcMeMnNdNlNoPcPdPePfPiPoPsScSkSmSoZlZpZs";
const WIDTHS: [&str; 6] = ["A", "F", "H", "N", "Na", "W"];
const TAGS: [&str; 16] = [
    "circle", "compat", "final", "font", "fraction", "initial", "isolated", "medial", "narrow",
    "noBreak", "small", "square", "sub", "super", "vertical", "wide",
];

/// Tags of decompositions; the higher ones are places in `TAGS`.
const COMPOSED: u8 = 0;
const FIRST_COMPATIBLE: u8 = 2;

// The syllables of Hangul are calculated.
const SYLLABLES: u32 = 0xAC00;
const LEADING: u32 = 0x1100;
const VOWELS: u32 = 0x1161;
const TRAILING: u32 = 0x11A7;
const LEADING_COUNT: u32 = 19;
const VOWEL_COUNT: u32 = 21;
const TRAILING_COUNT: u32 = 28;
const BLOCK: u32 = VOWEL_COUNT * TRAILING_COUNT;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"unicodedata",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    let Some(module) = py_api::module(c"unicodedata") else {
        return;
    };
    let _ = module.set_dict(c"unidata_version", &Py::from("15.0.0"));
    bind(module, c"category(chr, /)", category);
    bind(module, c"combining(chr, /)", combining);
    bind(module, c"east_asian_width(chr, /)", east_asian_width);
    bind(module, c"decomposition(chr, /)", decomposition);
    bind(module, c"normalize(form, unistr, /)", normalize);
    bind(module, c"is_normalized(form, unistr, /)", is_normalized);
}

/// Values for ranges of characters: where each range starts, and its value.
#[derive(Default)]
struct Runs(Vec<(u32, u8)>);

impl Runs {
    fn get(&self, code: u32) -> u8 {
        let next = self.0.partition_point(|(start, _)| *start <= code);
        next.checked_sub(1)
            .and_then(|index| self.0.get(index))
            .map_or(0, |(_, value)| *value)
    }
}

struct Decomposition {
    code: u32,
    tag: u8,
    parts: Vec<u32>,
}

#[derive(Default)]
struct Tables {
    categories: Runs,
    classes: Runs,
    widths: Runs,
    decompositions: Vec<Decomposition>,
    /// Both characters and what they make, in order.
    compositions: Vec<((u32, u32), u32)>,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn number(&mut self) -> Option<u32> {
        let mut value = 0_u32;
        for shift in (0..32).step_by(7) {
            let byte = self.byte()?;
            value |= u32::from(byte & 127).checked_shl(shift)?;
            if byte < 128 {
                return Some(value);
            }
        }
        None
    }

    /// Codes in ascending order, written as the gaps between them.
    fn codes(&mut self) -> Option<Vec<u32>> {
        let count = self.number()?;
        let mut code = 0_u32;
        (0..count)
            .map(|_| {
                code = code.checked_add(self.number()?)?;
                Some(code)
            })
            .collect()
    }

    fn bytes(&mut self, count: usize) -> Option<Vec<u8>> {
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes.to_vec())
    }

    fn runs(&mut self) -> Option<Runs> {
        let starts = self.codes()?;
        let values = self.bytes(starts.len())?;
        Some(Runs(starts.into_iter().zip(values).collect()))
    }

    fn decompositions(&mut self) -> Option<Vec<Decomposition>> {
        let codes = self.codes()?;
        let tags = self.bytes(codes.len())?;
        let lengths = self.bytes(codes.len())?;
        let mut result = Vec::with_capacity(codes.len());
        for ((code, tag), length) in codes.into_iter().zip(tags).zip(lengths) {
            let mut before = code;
            let parts = (0..length)
                .map(|_| {
                    let step = self.number()?;
                    before = if step & 1 == 0 {
                        before.checked_add(step >> 1)?
                    } else {
                        before.checked_sub((step >> 1).checked_add(1)?)?
                    };
                    Some(before)
                })
                .collect::<Option<_>>()?;
            result.push(Decomposition { code, tag, parts });
        }
        Some(result)
    }
}

fn read_tables(data: &[u8]) -> Option<Tables> {
    let mut reader = Reader(data);
    let categories = reader.runs()?;
    let classes = reader.runs()?;
    let widths = reader.runs()?;
    let decompositions = reader.decompositions()?;
    let mut compositions: Vec<_> = decompositions
        .iter()
        .filter(|entry| entry.tag == COMPOSED)
        .filter_map(|entry| match entry.parts.as_slice() {
            [first, second] => Some(((*first, *second), entry.code)),
            _ => None,
        })
        .collect();
    compositions.sort_unstable();
    Some(Tables {
        categories,
        classes,
        widths,
        decompositions,
        compositions,
    })
}

fn tables() -> &'static Tables {
    TABLES.get_or_init(|| {
        let mut data = Vec::new();
        // The data is part of the program; the tests read all of it.
        let _ = flate2::read::DeflateDecoder::new(PACKED).read_to_end(&mut data);
        read_tables(&data).unwrap_or_default()
    })
}

impl Tables {
    fn decomposition(&self, code: u32) -> Option<&Decomposition> {
        self.decompositions
            .binary_search_by_key(&code, |entry| entry.code)
            .ok()
            .and_then(|index| self.decompositions.get(index))
    }

    fn decompose(&self, code: u32, compatible: bool, output: &mut Vec<(u8, u32)>) {
        if let Some(place) = syllable(code) {
            let trailing = place.checked_rem(TRAILING_COUNT).unwrap_or(0);
            output.push((0, LEADING.saturating_add(place / BLOCK)));
            output.push((0, VOWELS.saturating_add(place % BLOCK / TRAILING_COUNT)));
            if trailing != 0 {
                output.push((0, TRAILING.saturating_add(trailing)));
            }
            return;
        }
        match self.decomposition(code) {
            Some(entry) if compatible || entry.tag < FIRST_COMPATIBLE => {
                for part in &entry.parts {
                    self.decompose(*part, compatible, output);
                }
            }
            _ => output.push((self.classes.get(code), code)),
        }
    }

    fn compose_pair(&self, first: u32, second: u32) -> Option<u32> {
        if let (Some(leading), Some(vowel)) = (
            within(first, LEADING, LEADING_COUNT),
            within(second, VOWELS, VOWEL_COUNT),
        ) {
            let place = leading
                .checked_mul(BLOCK)?
                .checked_add(vowel.checked_mul(TRAILING_COUNT)?)?;
            return SYLLABLES.checked_add(place);
        }
        if let (Some(place), Some(trailing)) =
            (syllable(first), within(second, TRAILING, TRAILING_COUNT))
            && place % TRAILING_COUNT == 0
            && trailing != 0
        {
            return first.checked_add(trailing);
        }
        self.compositions
            .binary_search_by_key(&(first, second), |(pair, _)| *pair)
            .ok()
            .and_then(|index| self.compositions.get(index))
            .map(|(_, code)| *code)
    }

    /// Join characters with the last one before them of class 0, unless one
    /// with the same or a higher class is in between.
    fn compose(&self, input: Vec<(u8, u32)>) -> Vec<u32> {
        let mut output: Vec<u32> = Vec::with_capacity(input.len());
        let mut starter: Option<usize> = None;
        let mut before: Option<u8> = None;
        for (class, code) in input {
            let joined = starter
                .filter(|_| before.is_none_or(|before| before < class))
                .and_then(|index| output.get_mut(index))
                .and_then(|first| Some((self.compose_pair(*first, code)?, first)));
            if let Some((joined, first)) = joined {
                *first = joined;
                continue;
            }
            if class == 0 {
                starter = Some(output.len());
                before = None;
            } else {
                before = Some(class);
            }
            output.push(code);
        }
        output
    }

    fn normalize(&self, text: impl Iterator<Item = u32>, form: Form) -> Vec<u32> {
        let mut parts = Vec::new();
        for code in text {
            self.decompose(code, form.compatible, &mut parts);
        }
        for run in parts.split_mut(|(class, _)| *class == 0) {
            run.sort_by_key(|(class, _)| *class);
        }
        if form.composed {
            return self.compose(parts);
        }
        parts.into_iter().map(|(_, code)| code).collect()
    }
}

/// The distance to `start` if it is below `count`.
fn within(code: u32, start: u32, count: u32) -> Option<u32> {
    code.checked_sub(start).filter(|place| *place < count)
}

fn syllable(code: u32) -> Option<u32> {
    within(code, SYLLABLES, LEADING_COUNT * BLOCK)
}

#[derive(Clone, Copy)]
struct Form {
    composed: bool,
    compatible: bool,
}

fn character(arguments: &Args, function: &str) -> PyResult<u32> {
    let value = arguments.get(0)?;
    if let Some(text) = value.str_bytes() {
        let mut codes = code_points(&text);
        if let (Some(code), None) = (codes.next(), codes.next()) {
            return Ok(code);
        }
    }
    Err(type_error(&format!(
        "{function}() argument must be a unicode character, not {}",
        if value.is_none() {
            "None".to_owned()
        } else {
            value.type_name()
        }
    )))
}

callback!(category, |arguments| {
    let code = character(arguments, "category")?;
    let index = usize::from(tables().categories.get(code));
    let name = CATEGORIES.chunks(2).nth(index).unwrap_or_default();
    Ok(Py::Str(name.to_vec()))
});

callback!(combining, |arguments| {
    let code = character(arguments, "combining")?;
    Ok(Py::Int(i64::from(tables().classes.get(code))))
});

callback!(east_asian_width, |arguments| {
    let code = character(arguments, "east_asian_width")?;
    let index = usize::from(tables().widths.get(code));
    Ok(Py::from(WIDTHS.get(index).copied().unwrap_or_default()))
});

callback!(decomposition, |arguments| {
    let code = character(arguments, "decomposition")?;
    let Some(entry) = tables().decomposition(code) else {
        return Ok(Py::from(""));
    };
    let tag = entry
        .tag
        .checked_sub(FIRST_COMPATIBLE)
        .and_then(|index| TAGS.get(usize::from(index)));
    let words: Vec<String> = tag
        .map(|name| format!("<{name}>"))
        .into_iter()
        .chain(entry.parts.iter().map(|part| format!("{part:04X}")))
        .collect();
    Ok(Py::from(words.join(" ")))
});

/// The text of the second argument and its normal form.
fn normalized(arguments: &Args, function: &str) -> PyResult<(Vec<u8>, Vec<u8>)> {
    let text = |index: usize| {
        let value = arguments.get(index)?;
        value.str_bytes().ok_or_else(|| {
            type_error(&format!(
                "{function}() argument {} must be str, not {}",
                index.saturating_add(1),
                value.type_name()
            ))
        })
    };
    let (form, text) = (text(0)?, text(1)?);
    if text.is_empty() {
        return Ok((text.clone(), text));
    }
    let form = match form.as_slice() {
        b"NFC" => (true, false),
        b"NFKC" => (true, true),
        b"NFD" => (false, false),
        b"NFKD" => (false, true),
        _ => return Err(value_error("invalid normalization form")),
    };
    if text.is_ascii() {
        return Ok((text.clone(), text));
    }
    let form = Form {
        composed: form.0,
        compatible: form.1,
    };
    let mut result = Vec::with_capacity(text.len());
    for code in tables().normalize(code_points(&text), form) {
        super::codec::push_code_point(&mut result, code);
    }
    Ok((text, result))
}

callback!(normalize, |arguments| {
    normalized(arguments, "normalize").map(|(_, result)| Py::Str(result))
});

callback!(is_normalized, |arguments| {
    normalized(arguments, "is_normalized").map(|(text, result)| Py::Bool(text == result))
});

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{Form, tables};

    fn normalize(text: &str, composed: bool, compatible: bool) -> String {
        let form = Form {
            composed,
            compatible,
        };
        tables()
            .normalize(text.chars().map(u32::from), form)
            .into_iter()
            .filter_map(char::from_u32)
            .collect()
    }

    #[test]
    fn the_data_is_complete_and_in_order() {
        let tables = tables();
        assert_eq!(tables.decompositions.len(), 5857);
        for runs in [&tables.categories, &tables.classes, &tables.widths] {
            assert_eq!(runs.0.first().map(|(start, _)| *start), Some(0));
            assert!(
                runs.0
                    .is_sorted_by(|left, right| left.0.cmp(&right.0) == Ordering::Less)
            );
        }
    }

    #[test]
    fn forms_follow_the_standard() {
        assert_eq!(normalize("\u{1E9B}\u{323}", true, false), "\u{1E9B}\u{323}");
        assert_eq!(
            normalize("\u{1E9B}\u{323}", false, false),
            "\u{17F}\u{323}\u{307}"
        );
        assert_eq!(normalize("\u{1E9B}\u{323}", true, true), "\u{1E69}");
        assert_eq!(normalize("\u{1E9B}\u{323}", false, true), "s\u{323}\u{307}");
        // Not composed again, blocked, and a syllable of Hangul.
        assert_eq!(normalize("\u{958}", true, false), "\u{915}\u{93C}");
        assert_eq!(normalize("a\u{5AE}\u{300}", true, false), "\u{E0}\u{5AE}");
        assert_eq!(
            normalize("\u{D55C}", false, false),
            "\u{1112}\u{1161}\u{11AB}"
        );
        assert_eq!(
            normalize("\u{1112}\u{1161}\u{11AB}", true, false),
            "\u{D55C}"
        );
    }
}
