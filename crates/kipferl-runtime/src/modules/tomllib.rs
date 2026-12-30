use super::py_api::{Py, callback, type_error, value_error};
use super::toml_core;
use crate::native::{NativeModule, NativeModuleKind, NativeSignature, Value, execute_module};

const SIGNATURES: &[NativeSignature] = &[NativeSignature {
    signature: c"_loads(data, keep_floats)",
    callback: loads,
}];

const SOURCE: &str = r#"
class TOMLDecodeError(ValueError):
    """An error raised if a document is not valid TOML."""

def loads(data, /, *, parse_float=float):
    if not isinstance(data, str):
        raise TypeError("a bytes-like object is required, not 'str'")
    try:
        document, texts = _loads(data, parse_float is not float)
    except ValueError as error:
        raise TOMLDecodeError(str(error)) from None
    floats = []
    for text in texts:
        value = parse_float(text)
        if isinstance(value, (dict, list)):
            raise ValueError("parse_float must not return dicts or lists")
        floats.append(value)
    return _decode(document, floats)

def load(source, /, *, parse_float=float):
    if hasattr(source, 'read'):
        data = source.read()
    else:
        stream = open(source, 'rb')
        data = stream.read()
        stream.close()
    if isinstance(data, str):
        raise TypeError("File must be opened in binary mode, e.g. use `open('foo.toml', 'rb')`")
    return loads(data.decode(), parse_float=parse_float)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"tomllib",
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
    assert!(execute_module(module, SOURCE), "embedded tomllib module");
}

callback!(loads, |arguments| {
    let text = arguments
        .get(0)?
        .string()
        .ok_or_else(|| type_error("TOML input must be a string"))?;
    let result = if arguments.get(1)?.truthy()? {
        toml_core::loads_with_floats(&text)
    } else {
        toml_core::loads(&text).map(|document| (document, Vec::new()))
    };
    let (document, floats) = result.map_err(|error| value_error(&error))?;
    let floats = floats.into_iter().map(Py::from).collect();
    Ok(Py::Tuple(vec![Py::from(document), Py::List(floats)]))
});
