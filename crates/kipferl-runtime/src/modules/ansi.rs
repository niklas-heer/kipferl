use super::ansi_core::Color;
use super::py_api::{Args, Obj, Py, PyResult, callback, type_error, value_error};
use crate::native::{NativeModule, NativeSignature};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"reset()",
        callback: reset,
    },
    NativeSignature {
        signature: c"fg(color)",
        callback: foreground,
    },
    NativeSignature {
        signature: c"bg(color)",
        callback: background,
    },
    NativeSignature {
        signature: c"rgb(r, g, b, bg=False)",
        callback: rgb,
    },
    NativeSignature {
        signature: c"bold()",
        callback: bold,
    },
    NativeSignature {
        signature: c"dim()",
        callback: dim,
    },
    NativeSignature {
        signature: c"italic()",
        callback: italic,
    },
    NativeSignature {
        signature: c"underline()",
        callback: underline,
    },
    NativeSignature {
        signature: c"blink()",
        callback: blink,
    },
    NativeSignature {
        signature: c"reverse()",
        callback: reverse,
    },
    NativeSignature {
        signature: c"hidden()",
        callback: hidden,
    },
    NativeSignature {
        signature: c"strikethrough()",
        callback: strikethrough,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"ansi",
    kind: crate::native::NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: None,
};

callback!(foreground, |arguments| color(arguments, false));
callback!(background, |arguments| color(arguments, true));

/// The colour that a script names in text. An empty text means none.
pub(super) fn named_color(name: &str) -> PyResult<Option<Color>> {
    if name.is_empty() {
        return Ok(None);
    }
    Color::parse(name).map(Some).ok_or_else(|| {
        let shown: String = name.chars().take(40).collect();
        value_error(&format!(
            "unknown color {shown:?}, use a name such as 'red' or 'bright_red', or a hex code such as '#ff5500'"
        ))
    })
}

fn color(arguments: &Args, background: bool) -> PyResult<Py> {
    let value = arguments.get(0)?;
    let color = if let Some(index) = value.value().integer() {
        let index =
            u8::try_from(index).map_err(|_| value_error("a color number must be from 0 to 255"))?;
        Some(Color::Index(index))
    } else if let Some(name) = value.string() {
        named_color(&name)?
    } else {
        return Err(type_error("color must be a string or int"));
    };
    Ok(color
        .map_or_else(String::new, |color| color.sequence(background))
        .into())
}

/// A part of a colour. Only the lowest 8 bits count, so a calculation that
/// goes a little too far does not end the program.
fn channel(value: Obj, name: &str) -> PyResult<u8> {
    let value = value
        .value()
        .integer()
        .ok_or_else(|| type_error(&format!("{name} must be int")))?;
    let [low, ..] = value.to_le_bytes();
    Ok(low)
}

callback!(rgb, |arguments| {
    let color = Color::Rgb(
        channel(arguments.get(0)?, "r")?,
        channel(arguments.get(1)?, "g")?,
        channel(arguments.get(2)?, "b")?,
    );
    Ok(color.sequence(arguments.get(3)?.truthy()?).into())
});

callback!(reset, |_| Ok(Py::from("\x1b[0m")));
callback!(bold, |_| Ok(Py::from("\x1b[1m")));
callback!(dim, |_| Ok(Py::from("\x1b[2m")));
callback!(italic, |_| Ok(Py::from("\x1b[3m")));
callback!(underline, |_| Ok(Py::from("\x1b[4m")));
callback!(blink, |_| Ok(Py::from("\x1b[5m")));
callback!(reverse, |_| Ok(Py::from("\x1b[7m")));
callback!(hidden, |_| Ok(Py::from("\x1b[8m")));
callback!(strikethrough, |_| Ok(Py::from("\x1b[9m")));
