//! `tui`: boxes, tables, rules, messages and progress for people.
//!
//! The signatures here are the ones in `stubs/tui.pyi`. A test compares them.

use super::ansi::named_color;
use super::ansi_core::Color;
use super::py_api::{
    Args, Error, Kept, Obj, Py, PyResult, callback, raise, type_error, value_error,
};
use super::terminal_output::{columns, write};
use super::terminal_text::{fill, lines, one_line, pad, width};
use super::tui_core::{self, BorderStyle, Style};
use crate::native::{NativeIntConstant, NativeModule, NativeSignature};

/// The largest box, rule or bar, in columns.
const MAX_COLUMNS: usize = 1_000_000;
/// The largest table, in characters.
const MAX_TABLE: usize = 100_000_000;
const DEFAULT_RULE: usize = 80;
const DEFAULT_BAR: usize = 40;
/// A label gives up its space before a progress bar becomes shorter than this.
const SHORT_BAR: usize = 10;

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"style(text, fg=None, bg=None, bold=False, dim=False, italic=False, underline=False, strikethrough=False)",
        callback: style,
    },
    NativeSignature {
        signature: c"box(content, title=None, border='rounded', border_color=None, padding=1)",
        callback: box_output,
    },
    NativeSignature {
        signature: c"rule(title=None, char='─', color=None, width=None, align=2)",
        callback: rule,
    },
    NativeSignature {
        signature: c"progress(current, total, label=None, width=40, color=None, elapsed=None)",
        callback: progress,
    },
    NativeSignature {
        signature: c"progress_done()",
        callback: progress_done,
    },
    NativeSignature {
        signature: c"visible_len(text)",
        callback: visible_len,
    },
    NativeSignature {
        signature: c"success(message)",
        callback: success,
    },
    NativeSignature {
        signature: c"error(message)",
        callback: error,
    },
    NativeSignature {
        signature: c"warning(message)",
        callback: warning,
    },
    NativeSignature {
        signature: c"info(message)",
        callback: info,
    },
    NativeSignature {
        signature: c"spinner_frame(index)",
        callback: spinner_frame,
    },
    NativeSignature {
        signature: c"spinner(frame, message=None, color=None)",
        callback: spinner,
    },
    NativeSignature {
        signature: c"table(rows, headers=False, border='square', border_color=None)",
        callback: table,
    },
];

const INT_CONSTANTS: &[NativeIntConstant] = &[
    NativeIntConstant {
        name: c"BORDER_ROUNDED",
        value: 0,
    },
    NativeIntConstant {
        name: c"BORDER_SQUARE",
        value: 1,
    },
    NativeIntConstant {
        name: c"BORDER_DOUBLE",
        value: 2,
    },
    NativeIntConstant {
        name: c"BORDER_HEAVY",
        value: 3,
    },
    NativeIntConstant {
        name: c"BORDER_NONE",
        value: 4,
    },
    NativeIntConstant {
        name: c"ALIGN_LEFT",
        value: 0,
    },
    NativeIntConstant {
        name: c"ALIGN_RIGHT",
        value: 1,
    },
    NativeIntConstant {
        name: c"ALIGN_CENTER",
        value: 2,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"tui",
    kind: crate::native::NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: INT_CONSTANTS,
    type_aliases: &[],
    initializer: None,
};

/// The text of a `str`. A lone surrogate cannot be shown and becomes "�".
fn characters(value: Obj) -> Option<String> {
    value
        .str_bytes()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn text(arguments: &Args, index: usize, name: &str) -> PyResult<String> {
    characters(arguments.get(index)?).ok_or_else(|| type_error(&format!("{name} must be a string")))
}

fn optional_text(arguments: &Args, index: usize, name: &str) -> PyResult<Option<String>> {
    arguments
        .some(index)
        .map(|value| {
            characters(value).ok_or_else(|| {
                type_error(&format!(
                    "{name} must be a string or None, not {}",
                    value.type_name()
                ))
            })
        })
        .transpose()
}

/// Text that is only shown, so it can be any value.
fn optional_label(arguments: &Args, index: usize) -> PyResult<Option<String>> {
    arguments.some(index).map(shown).transpose()
}

/// The text of any value, as `print()` shows it.
fn shown(value: Obj) -> PyResult<String> {
    if let Some(text) = characters(value) {
        return Ok(text);
    }
    Ok(characters(value.str()?).unwrap_or_default())
}

fn integer(value: Obj, name: &str) -> PyResult<i64> {
    value
        .value()
        .integer()
        .ok_or_else(|| type_error(&format!("{name} must be int, not {}", value.type_name())))
}

/// An argument that counts columns. `None` stands for the default.
fn size(arguments: &Args, index: usize, name: &str, default: usize) -> PyResult<usize> {
    let Some(value) = arguments.some(index) else {
        return Ok(default);
    };
    let size = usize::try_from(integer(value, name)?)
        .map_err(|_| value_error(&format!("{name} must be non-negative")))?;
    if size > MAX_COLUMNS {
        return Err(raise(Error::Runtime, &format!("{name} is too large")));
    }
    Ok(size)
}

fn color(arguments: &Args, index: usize, name: &str) -> PyResult<Option<Color>> {
    optional_text(arguments, index, name)?.map_or(Ok(None), |color| named_color(&color))
}

/// A border by its name or by its `BORDER_*` number.
fn border(arguments: &Args, index: usize, default: BorderStyle) -> PyResult<BorderStyle> {
    let named = arguments.some(index);
    let Some(value) = named.filter(|name| characters(*name).as_deref() != Some("")) else {
        return Ok(default);
    };
    let style = if let Some(number) = value.value().integer() {
        BorderStyle::numbered(number)
    } else if let Some(name) = characters(value) {
        BorderStyle::named(&name)
    } else {
        return Err(type_error(&format!(
            "border must be a string, not {}",
            value.type_name()
        )));
    };
    style.ok_or_else(|| {
        let shown: String = value
            .repr()
            .ok()
            .and_then(characters)
            .unwrap_or_default()
            .chars()
            .take(40)
            .collect();
        value_error(&format!(
            "unknown border {shown}, use 'rounded', 'square', 'double', 'heavy' or 'none'"
        ))
    })
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Right,
    Center,
}

/// Where a title stands, by its `ALIGN_*` number.
fn align(arguments: &Args, index: usize) -> PyResult<Align> {
    let Some(value) = arguments.some(index) else {
        return Ok(Align::Center);
    };
    match integer(value, "align")? {
        0 => Ok(Align::Left),
        1 => Ok(Align::Right),
        2 => Ok(Align::Center),
        number => Err(value_error(&format!(
            "unknown align {number}, use tui.ALIGN_LEFT, tui.ALIGN_CENTER or tui.ALIGN_RIGHT"
        ))),
    }
}

callback!(visible_len, |arguments| {
    let text = shown(arguments.get(0)?)?;
    if text.len() >= 4096 {
        return Err(value_error("text too long"));
    }
    Ok(Py::Int(i64::try_from(width(&text)).unwrap_or(i64::MAX)))
});

callback!(style, |arguments| {
    let text = text(arguments, 0, "text")?;
    let foreground = color(arguments, 1, "fg")?;
    let background = color(arguments, 2, "bg")?;
    let mut decorations = [false; 5];
    for (index, decoration) in (3..).zip(&mut decorations) {
        *decoration = arguments.get(index)?.truthy()?;
    }
    Ok(Style::new(decorations, foreground, background)
        .apply(&text)
        .into())
});

callback!(box_output, |arguments| {
    let content = text(arguments, 0, "content")?;
    let title = optional_label(arguments, 1)?.filter(|title| !title.is_empty());
    let chars = tui_core::border_chars(border(arguments, 2, BorderStyle::Rounded)?);
    let edge = Style::color(color(arguments, 3, "border_color")?);
    let padding = size(arguments, 4, "padding", 1)?;
    let sides = padding.saturating_mul(2);
    let room = columns().map(|columns| columns.saturating_sub(sides.saturating_add(2)).max(1));

    // The title stands between a border character and a space on each side.
    let title = title.map(|title| {
        one_line(
            &title,
            room.map(|room| room.saturating_add(sides).saturating_sub(4)),
        )
    });
    let title_width = title.as_deref().map_or(0, width);
    let content = lines(&content, room);
    let content_width = content
        .iter()
        .map(|line| width(line))
        .chain(title.is_some().then(|| {
            let least = title_width.saturating_add(4).saturating_sub(sides);
            let usual = title_width.saturating_add(2);
            room.map_or(usual, |room| usual.min(room)).max(least)
        }))
        .max()
        .unwrap_or(0);
    let inner_width = content_width.saturating_add(sides);
    if inner_width > MAX_COLUMNS {
        return Err(raise(Error::Runtime, "box is too large"));
    }

    let mut output = edge.start.clone();
    output.push_str(chars.tl);
    if let Some(title) = title {
        output.push_str(chars.h);
        output.push_str(edge.end);
        output.push_str(&Style::bold().apply(&format!(" {title} ")));
        output.push_str(&edge.start);
        let used = title_width.saturating_add(3);
        output.push_str(&chars.h.repeat(inner_width.saturating_sub(used)));
    } else {
        output.push_str(&chars.h.repeat(inner_width));
    }
    output.push_str(chars.tr);
    output.push_str(edge.end);
    output.push('\n');

    let side = edge.apply(chars.v);
    let space = " ".repeat(padding);
    for line in content {
        let line = pad(&line, content_width);
        output.extend([&side, &space, &line, &space, &side, "\n"]);
    }

    let bottom = format!("{}{}{}", chars.bl, chars.h.repeat(inner_width), chars.br);
    output.push_str(&edge.apply(&bottom));
    output.push('\n');
    write(&output)?;
    Ok(Py::None)
});

callback!(rule, |arguments| {
    let title = optional_label(arguments, 0)?.filter(|title| !title.is_empty());
    let character = optional_text(arguments, 1, "char")?.unwrap_or_else(|| "─".to_owned());
    let line = Style::color(color(arguments, 2, "color")?);
    let available = columns();
    let columns = match arguments.some(3).map(|value| value.value().integer()) {
        // As with a width of 0, only the title is left.
        Some(Some(..0)) => 0,
        _ => size(arguments, 3, "width", DEFAULT_RULE)?,
    };
    let align = align(arguments, 4)?;
    let columns = available.map_or(columns, |available| available.min(columns));

    let output = title.map_or_else(
        || line.apply(&fill(&character, columns)),
        |title| {
            let room = available.map(|available| available.saturating_sub(2));
            let title = one_line(&title, room);
            let part = |columns| line.apply(&fill(&character, columns));
            let title_width = width(&title);
            let beside = columns.saturating_sub(title_width.saturating_add(1));
            match align {
                Align::Left => format!("{title} {}", part(beside)),
                Align::Right => format!("{} {title}", part(beside)),
                Align::Center => {
                    let around = beside.saturating_sub(1);
                    let left = around.checked_div(2).unwrap_or(0);
                    let right = around.saturating_sub(left);
                    format!("{} {title} {}", part(left), part(right))
                }
            }
        },
    );
    write(&format!("{output}\n"))?;
    Ok(Py::None)
});

fn status_message(arguments: &Args, color: &str, symbol: &str) -> PyResult<Py> {
    let message = shown(arguments.get(0)?)?;
    let output = if tui_core::no_color() {
        format!("{symbol} {message}\n")
    } else {
        format!("\x1b[1;{color}m{symbol} \x1b[0m{message}\n")
    };
    write(&output)?;
    Ok(Py::None)
}

callback!(success, |arguments| status_message(
    arguments,
    "32",
    tui_core::SYMBOL_SUCCESS
));
callback!(error, |arguments| status_message(
    arguments,
    "31",
    tui_core::SYMBOL_ERROR
));
callback!(warning, |arguments| status_message(
    arguments,
    "33",
    tui_core::SYMBOL_WARNING
));
callback!(info, |arguments| status_message(
    arguments,
    "34",
    tui_core::SYMBOL_INFO
));

/// Replace the line that the cursor is on. It must fit the terminal, because
/// the next call cannot replace a line that went on below.
fn write_status_line(line: &str) -> PyResult<Py> {
    write(&format!("\r{line}\x1b[K"))?;
    Ok(Py::None)
}

/// The columns of a line that is drawn again and again. The last column stays
/// free, because the cursor waits there.
fn status_columns() -> Option<usize> {
    columns().map(|columns| columns.saturating_sub(1))
}

callback!(progress, |arguments| {
    let current = integer(arguments.get(0)?, "current")?;
    let total = integer(arguments.get(1)?, "total")?;
    let label = optional_label(arguments, 2)?;
    let mut bar = size(arguments, 3, "width", DEFAULT_BAR)?;
    let style = Style::color(color(arguments, 4, "color")?);
    let elapsed = arguments
        .some(5)
        .map(|value| {
            value
                .value()
                .number()
                .map(tui_core::elapsed)
                .or_else(|| characters(value).map(|text| one_line(&text, None)))
                .ok_or_else(|| {
                    type_error(&format!(
                        "elapsed must be a number, a string or None, not {}",
                        value.type_name()
                    ))
                })
        })
        .transpose()?;

    let mut behind = format!(" {}", tui_core::percent(current, total));
    if let Some(elapsed) = elapsed {
        behind.push_str("  ");
        behind.push_str(&elapsed);
    }
    let room = status_columns().map(|columns| columns.saturating_sub(width(&behind)));
    let mut before = String::new();
    if let Some(label) = label {
        let room = room.map(|room| room.saturating_sub(bar.min(SHORT_BAR).saturating_add(1)));
        let label = one_line(&label, room);
        if room != Some(0) {
            before = format!("{label} ");
        }
    }
    if let Some(room) = room {
        bar = bar.min(room.saturating_sub(width(&before)));
    }
    let bar = style.apply(&tui_core::progress_bar(current, total, bar));
    write_status_line(&format!("{before}{bar}{behind}"))
});

callback!(progress_done, |_| {
    write("\n")?;
    Ok(Py::None)
});

callback!(spinner_frame, |arguments| Ok(Py::from(
    tui_core::spinner_frame(integer(arguments.get(0)?, "index")?)
)));

callback!(spinner, |arguments| {
    let frame = tui_core::spinner_frame(integer(arguments.get(0)?, "frame")?);
    let message = optional_label(arguments, 1)?;
    let style = Style::color(color(arguments, 2, "color")?);
    let mut line = style.apply(frame);
    if let Some(message) = message {
        let room = status_columns().map(|columns| columns.saturating_sub(2));
        line.push(' ');
        line.push_str(&one_line(&message, room));
    }
    write_status_line(&line)
});

/// The cells of a table. A cell can be any value; `None` leaves it empty. A
/// row that is `None` is left out.
fn cells(table: Obj) -> PyResult<Vec<Vec<String>>> {
    let rows = table.map_items(|row| {
        if row.is_none() {
            return Ok(None);
        }
        row.map_items(|cell| {
            if cell.is_none() {
                Ok(String::new())
            } else {
                shown(cell)
            }
        })
        .ok_or_else(|| {
            type_error(&format!(
                "each row must be a list or tuple, not {}",
                row.type_name()
            ))
        })?
        .map(Some)
    });
    let rows = rows.ok_or_else(|| {
        type_error(&format!(
            "rows must be a list or tuple, not {}",
            table.type_name()
        ))
    })??;
    Ok(rows.into_iter().flatten().collect())
}

/// The lines of a cell in a column that got `limit` columns.
fn cell_lines(cell: &str, limit: Option<usize>) -> Vec<String> {
    match limit {
        Some(limit) if limit < tui_core::WRAPPED => vec![one_line(cell, Some(limit))],
        limit => lines(cell, limit),
    }
}

/// The width of each column when its cells may take `limits`.
fn column_widths(rows: &[Vec<String>], limits: &[Option<usize>]) -> Vec<usize> {
    limits
        .iter()
        .enumerate()
        .map(|(column, limit)| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .flat_map(|cell| cell_lines(cell, *limit))
                .map(|line| width(&line))
                .max()
                .unwrap_or(0)
        })
        .collect()
}

callback!(table, |arguments| {
    let rows = Kept::new(arguments.get(0)?);
    let headers = arguments.get(1)?.truthy()?;
    let style = border(arguments, 2, BorderStyle::Square)?;
    let edge = Style::color(color(arguments, 3, "border_color")?);
    let rows = cells(rows.get())?;
    let count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if count == 0 {
        return Ok(Py::None);
    }

    let open = style == BorderStyle::None;
    // Borders and the spaces beside them, or two spaces between open columns.
    let between = if open {
        count.saturating_sub(1).saturating_mul(2)
    } else {
        count.saturating_mul(3).saturating_add(1)
    };
    let natural = column_widths(&rows, &vec![None; count]);
    let mut limits = natural.clone();
    if let Some(columns) = columns() {
        tui_core::shrink(&mut limits, columns.saturating_sub(between));
    }
    let limits: Vec<Option<usize>> = natural
        .iter()
        .zip(&limits)
        .map(|(natural, limit)| (limit < natural).then_some(*limit))
        .collect();
    let widths = if limits.iter().all(Option::is_none) {
        natural
    } else {
        column_widths(&rows, &limits)
    };
    let total = widths
        .iter()
        .fold(between, |total, width| total.saturating_add(*width));
    if total.saturating_mul(rows.len()) > MAX_TABLE {
        return Err(raise(Error::Runtime, "table is too large"));
    }

    let chars = tui_core::border_chars(style);
    let horizontal = |left: &str, middle: &str, right: &str| {
        let parts: Vec<String> = widths
            .iter()
            .map(|width| chars.h.repeat(width.saturating_add(2)))
            .collect();
        let line = format!("{left}{}{right}", parts.join(middle));
        format!("{}\n", edge.apply(&line))
    };
    let side = edge.apply(chars.v);
    let bold = Style::bold();

    let mut output = String::new();
    if !open {
        output.push_str(&horizontal(chars.tl, chars.th, chars.tr));
    }
    let last = rows.len().saturating_sub(1);
    for (index, row) in rows.iter().enumerate() {
        let header = headers && index == 0;
        let row: Vec<Vec<String>> = limits
            .iter()
            .enumerate()
            .map(|(column, limit)| {
                row.get(column)
                    .map_or_else(Vec::new, |cell| cell_lines(cell, *limit))
            })
            .collect();
        for line in 0..row.iter().map(Vec::len).max().unwrap_or(0).max(1) {
            let parts = widths.iter().zip(&row).map(|(width, cell)| {
                let text = cell.get(line).map_or("", String::as_str);
                let text = pad(text, *width);
                let end = text.trim_end_matches(' ').len();
                let (text, space) = text.split_at_checked(end).unwrap_or((&text, ""));
                if header && !text.is_empty() {
                    format!("{}{space}", bold.apply(text))
                } else {
                    format!("{text}{space}")
                }
            });
            if open {
                let line = parts.collect::<Vec<_>>().join("  ");
                output.push_str(line.trim_end_matches(' '));
            } else {
                output.push_str(&side);
                for part in parts {
                    output.extend([" ", &part, " ", &side]);
                }
            }
            output.push('\n');
        }
        if header && index != last && !open {
            output.push_str(&horizontal(chars.lv, chars.cross, chars.rv));
        }
    }
    if !open {
        output.push_str(&horizontal(chars.bl, chars.bh, chars.br));
    }
    write(&output)?;
    Ok(Py::None)
});
