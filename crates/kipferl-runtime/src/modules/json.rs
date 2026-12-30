//! The native half of `json`; the classes are in `python/json*.py`.

use super::codec::character_count;
use super::json_encode::{Encoder, write_string};
use super::json_scan::{Fault, Hooks, Scanner};
use super::py_api::{
    self, Args, Kept, Obj, Py, PyResult, Raised, bind, callback, raise_object, type_error,
};
use super::py_containers::{catch, with_text};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const NATIVE: NativeModule = NativeModule {
    name: c"_json",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"json",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize_classes),
};

fn initialize_classes(_: Value) {
    py_api::run_python_asset!(
        py_api::new_module(c"json.decoder"),
        c"json.decoder",
        "python/json_decoder.py"
    );
    py_api::run_python_asset!(
        py_api::new_module(c"json.encoder"),
        c"json.encoder",
        "python/json_encoder.py"
    );
    if let Some(module) = py_api::module(c"json") {
        py_api::run_python_asset!(module, c"json", "python/json.py");
    }
}

fn initialize(_: Value) {
    let Some(module) = py_api::module(c"_json") else {
        return;
    };
    bind(
        module,
        c"scan(text, index, strict, object_hook, object_pairs_hook, parse_float, parse_int, parse_constant)",
        scan,
    );
    bind(module, c"scanstring(string, end, strict=True)", scan_string);
    bind(module, c"skip_blank(text, index)", skip_blank);
    bind(module, c"encode_basestring(string)", encode_text);
    bind(module, c"encode_basestring_ascii(string)", encode_ascii);
    bind(
        module,
        c"encode(value, default, skipkeys, ensure_ascii, check_circular, allow_nan, indent, item_separator, key_separator, sort_keys, write)",
        encode,
    );
}

/// Byte offset of a character index, or the end of the text.
fn byte_offset(text: &[u8], index: i64) -> usize {
    let mut remaining = usize::try_from(index).unwrap_or(0);
    if remaining <= text.len() && text.is_ascii() {
        return remaining;
    }
    for (offset, byte) in text.iter().enumerate() {
        if byte & 0xc0 != 0x80 {
            if remaining == 0 {
                return offset;
            }
            remaining = remaining.saturating_sub(1);
        }
    }
    text.len()
}

fn character_index(text: &[u8], offset: usize) -> i64 {
    let before = text.get(..offset).unwrap_or(text);
    i64::try_from(character_count(before)).unwrap_or(i64::MAX)
}

fn decode_error(message: &str, document: Obj, text: &[u8], offset: usize) -> PyResult<Raised> {
    let module = py_api::module(c"json.decoder")
        .ok_or_else(|| type_error("json.decoder is not available"))?;
    let class = module.attribute(c"JSONDecodeError")?;
    let position = Py::Int(character_index(text, offset));
    let error = class.call(&[message.into(), Py::Obj(document), position])?;
    Ok(raise_object(error))
}

fn text_argument(args: &Args) -> PyResult<(Obj, Vec<u8>)> {
    let document = args.get(0)?;
    if !document.is_instance(crate::native::predefined_type(
        kipferl_pocketpy_sys::py_PredefinedType_tp_str,
    )) {
        return Err(type_error(&format!(
            "first argument must be a string, not {}",
            document.type_name()
        )));
    }
    Ok((document, with_text(&document, <[u8]>::to_vec)))
}

fn answer<T>(result: Result<T, Fault>, document: Obj, text: &[u8]) -> PyResult<T> {
    result.or_else(|fault| {
        Err(match fault {
            Fault::Raised(raised) => raised,
            Fault::Syntax(message, offset) => decode_error(message, document, text, offset)?,
        })
    })
}

callback!(scan, |args| {
    let (document, text) = text_argument(args)?;
    let mut scanner = Scanner {
        text: &text,
        position: byte_offset(&text, args.get(1)?.index()?),
        strict: args.get(2)?.truthy()?,
        hooks: Hooks {
            object: args.some(3),
            pairs: args.some(4),
            float: args.some(5),
            int: args.some(6),
            constant: args.some(7),
        },
    };
    let value = scanner.value();
    let value = Kept::new(answer(value, document, &text)?);
    let end = character_index(&text, scanner.position);
    Ok(Py::Tuple(vec![Py::Obj(value.get()), Py::Int(end)]))
});

callback!(scan_string, |args| {
    let (document, text) = text_argument(args)?;
    let mut scanner = Scanner {
        text: &text,
        position: byte_offset(&text, args.get(1)?.index()?),
        strict: args.get(2)?.truthy()?,
        hooks: Hooks::default(),
    };
    let value = scanner.string();
    let value = answer(value, document, &text)?;
    let end = character_index(&text, scanner.position);
    Ok(Py::Tuple(vec![Py::Str(value), Py::Int(end)]))
});

callback!(skip_blank, |args| {
    let (_, text) = text_argument(args)?;
    let mut scanner = Scanner {
        text: &text,
        position: byte_offset(&text, args.get(1)?.index()?),
        strict: true,
        hooks: Hooks::default(),
    };
    scanner.blank();
    Ok(Py::Int(character_index(&text, scanner.position)))
});

fn quoted(args: &Args, ascii: bool) -> PyResult<Py> {
    let (_, text) = text_argument(args)?;
    let mut out = Vec::new();
    write_string(&mut out, &text, ascii);
    Ok(Py::Str(out))
}

callback!(encode_text, |args| quoted(args, false));
callback!(encode_ascii, |args| quoted(args, true));

callback!(encode, |args| {
    let separator = |index: usize| -> PyResult<Vec<u8>> {
        let value = args.get(index)?;
        value.str_bytes().ok_or_else(|| {
            type_error(&format!(
                "separators must be str, not {}",
                value.type_name()
            ))
        })
    };
    let mut encoder = Encoder::new(separator(7)?, separator(8)?);
    encoder.default = args.some(1);
    encoder.skip_keys = args.get(2)?.truthy()?;
    encoder.ascii = args.get(3)?.truthy()?;
    encoder.check_circular = args.get(4)?.truthy()?;
    encoder.allow_nan = args.get(5)?.truthy()?;
    encoder.indent = args.some(6).and_then(|indent| indent.str_bytes());
    encoder.sort_keys = args.get(9)?.truthy()?;
    let Some(write) = args.some(10) else {
        encoder.write(&args.get(0)?)?;
        return Ok(Py::Str(encoder.out));
    };
    // CPython writes piece by piece, so text before an error reaches the file.
    let value = args.get(0)?;
    let failure = catch(|| encoder.write(&value))?.err().map(Kept::new);
    write.call(&[Py::Str(encoder.out)])?;
    failure.map_or(Ok(Py::None), |error| Err(raise_object(error.get())))
});
