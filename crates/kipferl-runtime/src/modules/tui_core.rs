use super::ansi_core::Color;

const PROGRESS_FILL: &str = "█";
const PROGRESS_EMPTY: &str = "░";
const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub(super) const SYMBOL_SUCCESS: &str = "✓";
pub(super) const SYMBOL_ERROR: &str = "✗";
pub(super) const SYMBOL_WARNING: &str = "⚠";
pub(super) const SYMBOL_INFO: &str = "ℹ";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BorderStyle {
    Rounded,
    Square,
    Double,
    Heavy,
    None,
}

impl BorderStyle {
    /// The names that scripts use. The place of each is its `BORDER_*` number.
    const ALL: [(&str, Self); 5] = [
        ("rounded", Self::Rounded),
        ("square", Self::Square),
        ("double", Self::Double),
        ("heavy", Self::Heavy),
        ("none", Self::None),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find_map(|(known, style)| (*known == name).then_some(*style))
    }

    pub fn numbered(number: i64) -> Option<Self> {
        let (_, style) = Self::ALL.get(usize::try_from(number).ok()?)?;
        Some(*style)
    }
}

pub(super) struct BorderChars {
    pub h: &'static str,
    pub v: &'static str,
    pub tl: &'static str,
    pub tr: &'static str,
    pub bl: &'static str,
    pub br: &'static str,
    pub th: &'static str,
    pub bh: &'static str,
    pub lv: &'static str,
    pub rv: &'static str,
    pub cross: &'static str,
}

pub(super) const fn border_chars(style: BorderStyle) -> BorderChars {
    let (h, v, th, bh, lv, rv, cross) = match style {
        BorderStyle::Double => ("═", "║", "╦", "╩", "╠", "╣", "╬"),
        BorderStyle::Heavy => ("━", "┃", "┳", "┻", "┣", "┫", "╋"),
        BorderStyle::None => (" ", " ", " ", " ", " ", " ", " "),
        BorderStyle::Rounded | BorderStyle::Square => ("─", "│", "┬", "┴", "├", "┤", "┼"),
    };
    let (tl, tr, bl, br) = match style {
        BorderStyle::Rounded => ("╭", "╮", "╰", "╯"),
        BorderStyle::Square => ("┌", "┐", "└", "┘"),
        BorderStyle::Double => ("╔", "╗", "╚", "╝"),
        BorderStyle::Heavy => ("┏", "┓", "┗", "┛"),
        BorderStyle::None => (" ", " ", " ", " "),
    };
    BorderChars {
        h,
        v,
        tl,
        tr,
        bl,
        br,
        th,
        bh,
        lv,
        rv,
        cross,
    }
}

/// Whether `NO_COLOR` (<https://no-color.org>) asks for unstyled output.
///
/// Only a non-empty value counts. When it does, `tui` and `input` add no
/// styling of their own; text a script passes in is written unchanged, and
/// the `ansi` module still returns the escape codes a script asks for.
pub(super) fn no_color() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
}

/// What `tui` writes before and after its own styled text. Both are empty
/// without a style and under `NO_COLOR`.
#[derive(Default)]
pub(super) struct Style {
    pub start: String,
    pub end: &'static str,
}

impl Style {
    fn of(codes: &[String]) -> Self {
        if codes.is_empty() || no_color() {
            return Self::default();
        }
        Self {
            start: format!("\x1b[{}m", codes.join(";")),
            end: "\x1b[0m",
        }
    }

    pub fn color(color: Option<Color>) -> Self {
        Self::of(
            &color
                .map(|color| color.code(false))
                .into_iter()
                .collect::<Vec<_>>(),
        )
    }

    pub fn bold() -> Self {
        Self::of(&["1".to_owned()])
    }

    /// `decorations` are bold, dim, italic, underline and strikethrough.
    pub fn new(
        decorations: [bool; 5],
        foreground: Option<Color>,
        background: Option<Color>,
    ) -> Self {
        let codes: Vec<String> = decorations
            .into_iter()
            .zip(["1", "2", "3", "4", "9"])
            .filter(|(wanted, _)| *wanted)
            .map(|(_, code)| code.to_owned())
            .chain(foreground.map(|color| color.code(false)))
            .chain(background.map(|color| color.code(true)))
            .collect();
        Self::of(&codes)
    }

    pub fn apply(&self, text: &str) -> String {
        format!("{}{text}{}", self.start, self.end)
    }
}

/// How much of `total` is done, as a part of `whole`. It stays between nothing
/// and everything.
fn part(current: i64, total: i64, whole: usize) -> usize {
    if total <= 0 {
        return 0;
    }
    let whole_wide = i128::try_from(whole).unwrap_or(i128::MAX);
    i128::from(current.clamp(0, total))
        .saturating_mul(whole_wide)
        .checked_div(i128::from(total))
        .and_then(|part| usize::try_from(part).ok())
        .unwrap_or(0)
}

pub(super) fn progress_bar(current: i64, total: i64, width: usize) -> String {
    let filled = part(current, total, width);
    format!(
        "{}{}",
        PROGRESS_FILL.repeat(filled),
        PROGRESS_EMPTY.repeat(width.saturating_sub(filled))
    )
}

pub(super) fn percent(current: i64, total: i64) -> String {
    format!("{}%", part(current, total, 100))
}

pub(super) fn spinner_frame(index: i64) -> &'static str {
    usize::try_from(index.rem_euclid(10))
        .ok()
        .and_then(|index| SPINNER_FRAMES.get(index))
        .copied()
        .unwrap_or("⠋")
}

pub(super) fn elapsed(seconds: f64) -> String {
    // Halves round away from zero, as they always did here.
    format!("{:.1}s", (seconds * 10.0).round() / 10.0)
}

/// The narrowest column whose cells go on in the next line. The cells of a
/// column with less space are cut.
pub(super) const WRAPPED: usize = 4;
/// The narrowest column at all: one letter and "…".
const NARROWEST: usize = 2;

/// Make columns narrower until all of them take at most `room`. The widest
/// ones give up space first. Columns that cannot fit stay as they are: a table
/// without readable cells helps nobody.
pub(super) fn shrink(widths: &mut [usize], room: usize) {
    let sum = |limit: usize, widths: &[usize]| -> usize {
        widths
            .iter()
            .fold(0, |sum, width| sum.saturating_add(limit.min(*width)))
    };
    if sum(usize::MAX, widths) <= room || sum(NARROWEST, widths) > room {
        return;
    }
    let widest = widths.iter().copied().max().unwrap_or(0);
    let limit = (NARROWEST..=widest)
        .rev()
        .find(|limit| sum(*limit, widths) <= room)
        .unwrap_or(NARROWEST);
    let mut left = room.saturating_sub(sum(limit, widths));
    for width in widths.iter_mut().filter(|width| **width > limit) {
        *width = limit.saturating_add(usize::from(left > 0));
        left = left.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{BorderStyle, border_chars, elapsed, percent, progress_bar, shrink, spinner_frame};

    #[test]
    fn borders_have_names_and_numbers() {
        assert_eq!(BorderStyle::named("double"), Some(BorderStyle::Double));
        assert_eq!(BorderStyle::named("Double"), None);
        assert_eq!(BorderStyle::numbered(4), Some(BorderStyle::None));
        assert_eq!(BorderStyle::numbered(-1), None);
        assert_eq!(BorderStyle::numbered(5), None);
        assert_eq!(border_chars(BorderStyle::Rounded).tl, "╭");
        assert_eq!(border_chars(BorderStyle::Double).cross, "╬");
    }

    #[test]
    fn progress_stays_between_nothing_and_everything() {
        for (current, total, bar, text) in [
            (5, 10, "█████░░░░░", "50%"),
            (0, 10, "░░░░░░░░░░", "0%"),
            (150, 10, "██████████", "100%"),
            (-3, 10, "░░░░░░░░░░", "0%"),
            (1, 0, "░░░░░░░░░░", "0%"),
            (i64::MAX, i64::MAX, "██████████", "100%"),
            (i64::MAX / 2, i64::MAX, "████░░░░░░", "49%"),
        ] {
            assert_eq!(progress_bar(current, total, 10), bar);
            assert_eq!(percent(current, total), text);
        }
    }

    #[test]
    fn spinner_frames_repeat() {
        assert_eq!(spinner_frame(0), "⠋");
        assert_eq!(spinner_frame(13), "⠸");
        assert_eq!(spinner_frame(-1), "⠏");
        assert_eq!(elapsed(1.25), "1.3s");
        assert_eq!(elapsed(-1.25), "-1.3s");
    }

    #[test]
    fn the_widest_columns_give_up_space_first() {
        let shrunk = |widths: &[usize], room| {
            let mut widths = widths.to_vec();
            shrink(&mut widths, room);
            widths
        };
        assert_eq!(shrunk(&[5, 40, 30], 80), [5, 40, 30]);
        assert_eq!(shrunk(&[5, 40, 30], 46), [5, 21, 20]);
        assert_eq!(shrunk(&[5, 40, 6], 20), [5, 9, 6]);
        // Too many columns: a table that is too wide is easier to read.
        assert_eq!(shrunk(&[9, 9, 9], 10), [4, 3, 3]);
        assert_eq!(shrunk(&[9, 1, 9], 5), [2, 1, 2]);
        assert_eq!(shrunk(&[9, 9, 9], 5), [9, 9, 9]);
    }
}
