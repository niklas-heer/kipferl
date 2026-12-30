use std::fmt::Write as _;
use std::iter;
use std::ops::Range;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

/// Python source that turns the text from [`loads`] and from YAML into values.
///
/// JSON has no dates and no keys besides text. The writers put those into an
/// object with the key NUL, and add the same wrapper to any object that uses
/// this key itself.
pub(super) const DECODER: &str = r#"
import json as _json

def _restore(value, floats):
    if isinstance(value, list):
        return [_restore(item, floats) for item in value]
    if not isinstance(value, dict):
        return value
    if "\0" not in value:
        return {key: _restore(item, floats) for key, item in value.items()}
    kind = value["\0"]
    content = value["value"]
    if kind == "map":
        return {_restore(key, floats): _restore(item, floats) for key, item in content}
    if kind == "float":
        return floats[content]
    import datetime
    return getattr(datetime, kind).fromisoformat(content)

def _encode(value):
    """Wrap dictionaries whose keys are not all text."""
    if isinstance(value, (list, tuple)):
        return [_encode(item) for item in value]
    if not isinstance(value, dict):
        return value
    if all([isinstance(key, str) and key != "\0" for key in value]):
        return {key: _encode(item) for key, item in value.items()}
    try:
        keys = sorted(value)
    except TypeError:
        keys = list(value)
    return {"\0": "map", "value": [[key, _encode(value[key])] for key in keys]}

def _decode(text, floats=()):
    value = _json.loads(text)
    return _restore(value, floats) if "\\u0000" in text else value
"#;

pub(super) fn loads(text: &str) -> Result<String, String> {
    let value: toml::Value =
        toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    let mut output = String::new();
    write_value(&mut output, &value, &mut iter::empty());
    Ok(output)
}

/// Like [`loads`], but return the floats as they stand in the document, in its
/// order. The values have the position in that list in their place.
pub(super) fn loads_with_floats(text: &str) -> Result<(String, Vec<String>), String> {
    let refused = |error| format!("invalid TOML: {error}");
    // Reading the values finds the numbers that are out of range.
    let value: toml::Value = toml::from_str(text).map_err(refused)?;
    let mut places = Vec::new();
    for item in DeTable::parse(text).map_err(refused)?.get_ref().values() {
        find_floats(item, &mut places);
    }
    // A table can continue after another one, so the order of the values is not
    // always the order of the document.
    let mut sorted: Vec<_> = places.iter().collect();
    sorted.sort_unstable_by_key(|place| place.start);
    let mut ranks = places
        .iter()
        .map(|place| sorted.partition_point(|other| other.start < place.start));
    let mut output = String::new();
    write_value(&mut output, &value, &mut ranks);
    let floats = sorted
        .into_iter()
        .map(|place| text.get(place.clone()).unwrap_or_default().to_owned())
        .collect();
    Ok((output, floats))
}

/// Collect the places of the floats in the order in which `write_value` goes.
fn find_floats(value: &Spanned<DeValue<'_>>, places: &mut Vec<Range<usize>>) {
    match value.get_ref() {
        DeValue::Float(_) => places.push(value.span()),
        DeValue::Array(items) => items.iter().for_each(|item| find_floats(item, places)),
        DeValue::Table(table) => table.values().for_each(|item| find_floats(item, places)),
        _ => {}
    }
}

pub(super) fn write_string(output: &mut String, text: &str) {
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\0'..='\u{1f}' => {
                let _ = write!(output, "\\u{:04x}", u32::from(character));
            }
            _ => output.push(character),
        }
    }
    output.push('"');
}

pub(super) fn write_number(output: &mut String, value: f64) {
    if value.is_nan() {
        output.push_str("NaN");
    } else if value.is_infinite() {
        output.push_str(if value > 0.0 { "Infinity" } else { "-Infinity" });
    } else {
        // The debug form keeps the ".0" that makes the number a float.
        let _ = write!(output, "{value:?}");
    }
}

/// Write `items` as the pairs of a wrapped object.
pub(super) fn write_pairs<T>(
    output: &mut String,
    items: impl Iterator<Item = T>,
    mut write_pair: impl FnMut(&mut String, T),
) {
    output.push_str(r#"{"\u0000":"map","value":["#);
    for (index, item) in items.enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push('[');
        write_pair(output, item);
        output.push(']');
    }
    output.push_str("]}");
}

fn write_value(output: &mut String, value: &toml::Value, ranks: &mut dyn Iterator<Item = usize>) {
    match value {
        toml::Value::String(text) => write_string(output, text),
        toml::Value::Integer(value) => {
            let _ = write!(output, "{value}");
        }
        toml::Value::Float(value) => match ranks.next() {
            Some(rank) => {
                let _ = write!(output, r#"{{"\u0000":"float","value":{rank}}}"#);
            }
            None => write_number(output, *value),
        },
        toml::Value::Boolean(value) => {
            let _ = write!(output, "{value}");
        }
        toml::Value::Datetime(value) => {
            let kind = match (value.date.is_some(), value.time.is_some()) {
                (true, true) => "datetime",
                (true, false) => "date",
                _ => "time",
            };
            let _ = write!(output, r#"{{"\u0000":"{kind}","value":"{value}"}}"#);
        }
        toml::Value::Array(items) => {
            output.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_value(output, item, ranks);
            }
            output.push(']');
        }
        toml::Value::Table(table) if table.contains_key("\0") => {
            write_pairs(output, table.iter(), |output, (key, item)| {
                write_string(output, key);
                output.push(',');
                write_value(output, item, ranks);
            });
        }
        toml::Value::Table(table) => {
            output.push('{');
            for (index, (key, item)) in table.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_string(output, key);
                output.push(':');
                write_value(output, item, ranks);
            }
            output.push('}');
        }
    }
}

pub(super) fn dumps(data: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(data).map_err(|error| format!("unsupported TOML data: {error}"))?;
    toml::to_string_pretty(&value).map_err(|error| format!("could not encode TOML: {error}"))
}
