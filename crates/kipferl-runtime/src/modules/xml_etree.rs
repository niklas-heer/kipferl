//! `xml.etree.ElementTree`: the module is a port of the one of `CPython`. This
//! file gives it the parser of `xml_parser` in place of Expat.

use std::cell::{Cell, RefCell};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, Kept, Obj, Py, PyResult, bind, callback, value_error};
use super::py_containers::{append, insert, new_dict, new_list, new_text};
use super::xml_parser::{Encoding, Event, Parser};
use super::xml_scan::{self, Stop};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"xml.etree.ElementTree",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

pub(super) const PATH_MODULE: NativeModule = NativeModule {
    name: c"xml.etree.ElementPath",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize_path),
};

thread_local! {
    static TYPE: Cell<ffi::py_Type> = const { Cell::new(0) };
}

fn initialize(_: Value) {
    let Some(module) = py_api::module(c"xml.etree.ElementTree") else {
        return;
    };
    TYPE.set(py_api::new_type(
        module,
        c"_Expat",
        py_api::object_type(),
        Some(py_api::drop_state::<RefCell<Parser>>),
    ));
    bind(module, c"_new_parser(wants)", new_parser);
    bind(module, c"_want(parser, wants)", want);
    bind(
        module,
        c"_parse(parser, data, encoding, is_final, is_patient)",
        parse,
    );
    py_api::run_python_asset!(module, c"xml.etree.ElementTree", "python/element_tree.py");
}

fn initialize_path(_: Value) {
    if let Some(module) = py_api::module(c"xml.etree.ElementPath") {
        py_api::run_python_asset!(module, c"xml.etree.ElementPath", "python/element_path.py");
    }
}

fn parser_of(object: &Obj) -> PyResult<&RefCell<Parser>> {
    if !object.is_instance(TYPE.get()) {
        return Err(py_api::type_error("expected a parser"));
    }
    // SAFETY: the check establishes the type, and only `new_parser` creates
    // its objects.
    Ok(unsafe { object.state::<RefCell<Parser>>() })
}

callback!(new_parser, |arguments| {
    let parser = Parser::new(arguments.get(0)?.index()?);
    Ok(Py::Obj(py_api::new_object(
        TYPE.get(),
        RefCell::new(parser),
    )))
});

callback!(want, |arguments| {
    let wants = arguments.get(1)?.index()?;
    parser_of(&arguments.get(0)?)?.borrow_mut().set_wants(wants);
    Ok(Py::None)
});

callback!(
    /// Read the next bytes. The result has the events, and the code, line and
    /// column of an error or `None`.
    parse,
    |arguments| {
        let object = arguments.get(0)?;
        let parser = parser_of(&object)?;
        let data = arguments.get(1)?.bytes_like()?;
        let is_final = arguments.get(3)?.truthy()?;
        let is_patient = arguments.get(4)?.truthy()?;
        let events = {
            let mut parser = parser
                .try_borrow_mut()
                .map_err(|_| value_error("the parser is in use"))?;
            let mut data = data.as_slice();
            if !parser.has_encoding() {
                let forced = arguments.some(2).and_then(|name| name.string());
                choose_encoding(&mut parser, data, forced.as_deref(), is_final)?;
                data = &[];
            }
            parser.parse(data, is_final, is_patient);
            parser.events()
        };
        let list = Kept::new(new_list());
        for event in events {
            let event = Kept::build(&describe(event)?)?;
            append(&list.get(), &event.get());
        }
        let parser = parser.borrow();
        let failure = parser.failure().map_or(Py::None, |failure| {
            let number = |value| Py::Int(i64::try_from(value).unwrap_or(i64::MAX));
            Py::Tuple(vec![
                Py::Int(failure.code.into()),
                number(failure.line),
                number(failure.column),
            ])
        });
        Ok(Py::Tuple(vec![Py::Obj(list.get()), failure]))
    }
);

/// An event as a tuple: its number and two values.
fn describe(event: Event) -> PyResult<Py> {
    let optional = |text: Option<Vec<u8>>| text.map_or(Py::None, Py::Str);
    let (number, first, second) = match event {
        Event::Start(name, attributes) => {
            let dict = Kept::new(new_dict());
            for (key, value) in attributes {
                let key = Kept::new(new_text(key)?);
                insert(&dict.get(), &key.get(), &new_text(value)?)?;
            }
            // Building the tuple allocates, but only Python code collects.
            (0, Py::Str(name), Py::Obj(dict.get()))
        }
        Event::End(name) => (1, Py::Str(name), Py::None),
        Event::Data(text) => (2, Py::Str(text), Py::None),
        Event::Comment(text) => (3, Py::Str(text), Py::None),
        Event::Instruction(target, text) => (4, Py::Str(target), Py::Str(text)),
        Event::StartNamespace(prefix, uri) => (5, Py::Str(prefix), Py::Str(uri)),
        Event::EndNamespace(prefix) => (6, Py::Str(prefix), Py::None),
        Event::Doctype(name, public, system) => (
            7,
            Py::Str(name),
            Py::Tuple(vec![optional(public), optional(system)]),
        ),
        Event::Entity(name, line, column) => {
            let number = |value| Py::Int(i64::try_from(value).unwrap_or(i64::MAX));
            (
                8,
                Py::Str(name),
                Py::Tuple(vec![number(line), number(column)]),
            )
        }
    };
    Ok(Py::Tuple(vec![Py::Int(number), first, second]))
}

/// Find the encoding from the first bytes, the XML declaration or the choice
/// of the program. Until that is possible, the parser keeps the bytes.
fn choose_encoding(
    parser: &mut Parser,
    data: &[u8],
    forced: Option<&str>,
    is_final: bool,
) -> PyResult<()> {
    let start = parser.undecoded(data);
    let is_open = |mark: &[u8], start: &[u8]| !is_final && mark.starts_with(start);
    let is_cut = matches!(start.as_slice(), [0 | 0xEF | 0xFE | 0xFF] | [0xEF, 0xBB]);
    if is_cut && is_final {
        parser.fail(5, 0);
        return Ok(());
    }
    if is_cut || is_open(b"<", start) {
        return Ok(());
    }
    let (skip, wide) = match start.as_slice() {
        [0xFE, 0xFF, ..] => (2, Some(true)),
        [0xFF, 0xFE, ..] => (2, Some(false)),
        [0xEF, 0xBB, 0xBF, ..] => (3, None),
        [0, _, ..] => (0, Some(true)),
        [_, 0, ..] => (0, Some(false)),
        _ => (0, None),
    };
    if let Some(is_big) = wide {
        start.drain(..skip);
        parser.set_forced(forced.is_some());
        parser.set_encoding(Encoding::Utf16 { is_big }, skip > 0);
        return Ok(());
    }
    let text = start.get(skip..).unwrap_or(&[]);
    let mut name = forced.map(str::to_owned);
    if name.is_none() && text.starts_with(b"<?xml") {
        let end = text.windows(2).position(|pair| pair == b"?>");
        match end {
            Some(end) => {
                let found = xml_scan::xml_declaration(text, 0, end.saturating_add(2)).ok();
                name = found
                    .and_then(|found| found.encoding)
                    .and_then(|(start, end)| text.get(start..end))
                    .map(|name| String::from_utf8_lossy(name).into_owned());
            }
            None if !is_final
                && !matches!(xml_scan::instruction_end(text, 0), Err(Stop::Invalid(_))) =>
            {
                return Ok(());
            }
            None => {}
        }
    } else if name.is_none() && is_open(b"<?xml", text) {
        return Ok(());
    }
    let encoding = encoding(&name.unwrap_or_default())?;
    parser.undecoded(&[]).drain(..skip);
    parser.set_forced(forced.is_some());
    parser.set_encoding(encoding, skip > 0);
    Ok(())
}

fn encoding(name: &str) -> PyResult<Encoding> {
    let table = |limit: u8| {
        (0..=u8::MAX)
            .map(|byte| (byte <= limit).then(|| char::from(byte)))
            .collect()
    };
    match name.to_ascii_lowercase().as_str() {
        // The parser refuses the names of UTF-16 at their place.
        "" | "utf-8" | "utf-16" | "utf-16le" | "utf-16be" => return Ok(Encoding::Utf8),
        "us-ascii" => return Ok(Encoding::Table(table(0x7F))),
        "iso-8859-1" => return Ok(Encoding::Table(table(0xFF))),
        _ => {}
    }
    let bytes = Kept::build(&Py::Bytes((0..=u8::MAX).collect()))?;
    let text = bytes
        .get()
        .call_method(c"decode", &[Py::from(name), Py::from("replace")])?;
    let letters: Box<[_]> = text
        .string()
        .unwrap_or_default()
        .chars()
        .map(|letter| Some(letter).filter(|letter| *letter != char::REPLACEMENT_CHARACTER))
        .collect();
    if letters.len() == 256 {
        Ok(Encoding::Table(letters))
    } else {
        Err(value_error("multi-byte encodings are not supported"))
    }
}
