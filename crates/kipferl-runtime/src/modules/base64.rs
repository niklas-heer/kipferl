use super::py_api::{
    self, Args, Kept, Obj, Py, PyResult, Raised, callback, module, raise_named, type_error,
    value_error,
};
use super::{binascii, encoding_core};
use crate::native::{NativeModule, NativeModuleKind, NativeSignature, Value};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"b64encode(s, altchars=None)",
        callback: b64encode,
    },
    NativeSignature {
        signature: c"b64decode(s, altchars=None, validate=False)",
        callback: b64decode,
    },
    NativeSignature {
        signature: c"urlsafe_b64encode(s)",
        callback: urlsafe_b64encode,
    },
    NativeSignature {
        signature: c"urlsafe_b64decode(s)",
        callback: urlsafe_b64decode,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"base64",
    kind: NativeModuleKind::Extend,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

/// Programs reach the error class as `base64.binascii.Error`, too.
fn initialize(_: Value) {
    if let (Some(module), Ok(binascii)) = (module(c"base64"), py_api::import(c"binascii")) {
        let _ = module.set_dict(c"binascii", &binascii.to_py());
    }
}

const STANDARD: [u8; 2] = *b"+/";
const URLSAFE: [u8; 2] = *b"-_";

callback!(b64encode, |arguments| {
    let input = arguments.get(0)?.bytes_like()?;
    let mut output = encoding_core::base64_encode(&input, false);
    if let Some(characters) = arguments.some(1) {
        if characters
            .string()
            .is_some_and(|text| text.chars().count() != 2)
        {
            return Err(wrong_length(&characters.to_py()));
        }
        let wanted = pair(&characters, Obj::bytes_like)?;
        translate(&mut output, STANDARD, wanted);
    }
    Ok(Py::Bytes(output))
});

callback!(b64decode, |arguments| {
    let mut input = decodable(&arguments.get(0)?)?;
    if let Some(characters) = arguments.some(1) {
        translate(&mut input, pair(&characters, decodable)?, STANDARD);
    }
    decode(&input, arguments.get(2)?.truthy()?)
});

callback!(urlsafe_b64encode, |arguments: &Args| {
    let input = arguments.get(0)?.bytes_like()?;
    Ok(Py::Bytes(encoding_core::base64_encode(&input, true)))
});

callback!(urlsafe_b64decode, |arguments| {
    let mut input = decodable(&arguments.get(0)?)?;
    translate(&mut input, URLSAFE, STANDARD);
    decode(&input, false)
});

fn decode(input: &[u8], strict: bool) -> PyResult<Py> {
    encoding_core::base64_decode(input, strict)
        .map(Py::Bytes)
        .map_err(|problem| binascii::error(&problem.to_string()))
}

/// The bytes of a bytes-like object or of an ASCII string.
fn decodable(value: &Obj) -> PyResult<Vec<u8>> {
    if let Some(text) = value.str_bytes() {
        if !text.is_ascii() {
            return Err(value_error(
                "string argument should contain only ASCII characters",
            ));
        }
        return Ok(text);
    }
    value.bytes_like().map_err(|_| {
        type_error(&format!(
            "argument should be a bytes-like object or ASCII string, not '{}'",
            value.type_name()
        ))
    })
}

/// The two characters that replace `+` and `/`.
fn pair(value: &Obj, read: fn(&Obj) -> PyResult<Vec<u8>>) -> PyResult<[u8; 2]> {
    let characters = read(value)?;
    if let Ok(characters) = <[u8; 2]>::try_from(characters.as_slice()) {
        return Ok(characters);
    }
    Err(wrong_length(&if value.is_str() {
        Py::Bytes(characters)
    } else {
        value.to_py()
    }))
}

/// `CPython` states the length as an assertion with the value.
fn wrong_length(characters: &Py) -> Raised {
    let text = Kept::build(characters).and_then(|kept| kept.get().repr());
    text.map_or_else(
        |raised| raised,
        |text| raise_named(c"AssertionError", &[text.to_py()]),
    )
}

fn translate(data: &mut [u8], from: [u8; 2], to: [u8; 2]) {
    let [first, second] = from;
    let [new_first, new_second] = to;
    for byte in data {
        // Like bytes.maketrans(), the last of two equal characters counts.
        if *byte == second {
            *byte = new_second;
        } else if *byte == first {
            *byte = new_first;
        }
    }
}
