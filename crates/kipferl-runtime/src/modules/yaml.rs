use std::ffi::c_int;
use std::fmt;

use kipferl_pocketpy_sys as ffi;
use serde::de::{
    Deserialize, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};

use super::toml_core::{self, write_number, write_pairs, write_string};
use crate::native::{
    Arguments, NativeModule, NativeModuleKind, NativeSignature, Value, execute_module,
    return_string, type_error, value_error_message,
};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"_loads(text)",
        callback: loads,
    },
    NativeSignature {
        signature: c"_dumps(data)",
        callback: dumps,
    },
];

const SOURCE: &str = r"
def loads(text):
    return _decode(_loads(text))

def safe_load(text):
    return loads(text)

def load(source):
    if hasattr(source, 'read'):
        return loads(source.read())
    stream = open(source, 'r')
    text = stream.read()
    stream.close()
    return loads(text)

def dumps(data):
    return _dumps(_json.dumps(_encode(data)))

def safe_dump(data, stream=None):
    return dump(data, stream)

def dump(data, stream=None):
    text = dumps(data)
    if stream is None:
        return text
    if hasattr(stream, 'write'):
        stream.write(text)
        return None
    output = open(stream, 'w')
    output.write(text)
    output.close()
    return None
";

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"yaml",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_module(module, toml_core::DECODER),
        "embedded decoder"
    );
    assert!(execute_module(module, SOURCE), "embedded YAML module");
}

unsafe extern "C" fn loads(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(text) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"YAML input must be a string");
    };
    let mut value = match yaml_serde::from_str(&text) {
        Ok(Document(value)) => value,
        Err(error) => return value_error_message(&format!("invalid YAML: {error}")),
    };
    if let Err(error) = value.apply_merge() {
        return value_error_message(&format!("invalid YAML: {error}"));
    }
    let mut output = String::new();
    match write_value(&mut output, &value) {
        Ok(()) => return_string(&output),
        Err(message) => value_error_message(message),
    }
}

/// A YAML value in which the last of several equal keys wins, as in `PyYAML`.
/// `yaml_serde` rejects such mappings when it reads a plain `Value`.
struct Document(yaml_serde::Value);

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DocumentVisitor).map(Self)
    }
}

struct DocumentVisitor;

impl<'de> Visitor<'de> for DocumentVisitor {
    type Value = yaml_serde::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any YAML value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(value.into())
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(yaml_serde::Value::Null)
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(yaml_serde::Value::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, value: D) -> Result<Self::Value, D::Error> {
        value.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Self::Value, A::Error> {
        let mut sequence = Vec::new();
        while let Some(Document(item)) = items.next_element()? {
            sequence.push(item);
        }
        Ok(yaml_serde::Value::Sequence(sequence))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut items: A) -> Result<Self::Value, A::Error> {
        let mut mapping = yaml_serde::Mapping::new();
        while let Some((Document(key), Document(value))) = items.next_entry()? {
            mapping.insert(key, value);
        }
        Ok(yaml_serde::Value::Mapping(mapping))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        // Only the unknown tag matters: `write_value` rejects it.
        let (tag, contents) = data.variant::<String>()?;
        let Document(value) = contents.newtype_variant()?;
        Ok(yaml_serde::Value::Tagged(Box::new(
            yaml_serde::value::TaggedValue {
                tag: yaml_serde::value::Tag::new(tag),
                value,
            },
        )))
    }
}

/// Turn the data from `_encode` into YAML values with their own key types.
fn yaml_value(value: serde_json::Value) -> yaml_serde::Value {
    use yaml_serde::Value as Yaml;
    match value {
        serde_json::Value::Null => Yaml::Null,
        serde_json::Value::Bool(value) => value.into(),
        serde_json::Value::Number(number) => number
            .as_i64()
            .map(Yaml::from)
            .or_else(|| number.as_u64().map(Yaml::from))
            .or_else(|| number.as_f64().map(Yaml::from))
            .unwrap_or(Yaml::Null),
        serde_json::Value::String(text) => text.into(),
        serde_json::Value::Array(items) => {
            Yaml::Sequence(items.into_iter().map(yaml_value).collect())
        }
        serde_json::Value::Object(mut items) if items.contains_key("\0") => {
            let pairs = match items.remove("value") {
                Some(serde_json::Value::Array(pairs)) => pairs,
                _ => Vec::new(),
            };
            let pairs = pairs.into_iter().filter_map(|pair| {
                let serde_json::Value::Array(pair) = pair else {
                    return None;
                };
                let mut pair = pair.into_iter().map(yaml_value);
                Some((pair.next()?, pair.next()?))
            });
            Yaml::Mapping(pairs.collect())
        }
        serde_json::Value::Object(items) => Yaml::Mapping(
            items
                .into_iter()
                .map(|(key, item)| (key.into(), yaml_value(item)))
                .collect(),
        ),
    }
}

/// Write the JSON text that `toml_core::DECODER` reads.
fn write_value(output: &mut String, value: &yaml_serde::Value) -> Result<(), &'static str> {
    match value {
        yaml_serde::Value::Null => output.push_str("null"),
        yaml_serde::Value::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
        yaml_serde::Value::Number(number) => {
            if number.is_f64() {
                write_number(output, number.as_f64().unwrap_or(f64::NAN));
            } else {
                output.push_str(&number.to_string());
            }
        }
        yaml_serde::Value::String(text) => write_string(output, text),
        yaml_serde::Value::Sequence(items) => {
            output.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_value(output, item)?;
            }
            output.push(']');
        }
        yaml_serde::Value::Mapping(items) => {
            if items
                .keys()
                .any(|key| !key.is_string() || key.as_str() == Some("\0"))
            {
                if items
                    .keys()
                    .any(|key| key.is_mapping() || key.is_sequence())
                {
                    return Err("unsupported YAML value: a list or mapping is a key");
                }
                let mut result = Ok(());
                write_pairs(output, items.iter(), |output, (key, item)| {
                    let written = write_value(output, key).and_then(|()| {
                        output.push(',');
                        write_value(output, item)
                    });
                    result = result.and(written);
                });
                return result;
            }
            output.push('{');
            for (index, (key, item)) in items.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_value(output, key)?;
                output.push(':');
                write_value(output, item)?;
            }
            output.push('}');
        }
        yaml_serde::Value::Tagged(_) => return Err("unsupported YAML value: unknown tag"),
    }
    Ok(())
}

unsafe extern "C" fn dumps(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(data) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"YAML data must be JSON-compatible");
    };
    let value: serde_json::Value = match serde_json::from_str(&data) {
        Ok(value) => value,
        Err(error) => return value_error_message(&format!("unsupported YAML data: {error}")),
    };
    match yaml_serde::to_string(&yaml_value(value)) {
        Ok(value) => return_string(&value),
        Err(error) => value_error_message(&format!("could not encode YAML: {error}")),
    }
}
