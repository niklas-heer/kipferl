const STANDARD_COLORS: &[(&str, u8)] = &[
    ("black", 0),
    ("red", 1),
    ("green", 2),
    ("yellow", 3),
    ("blue", 4),
    ("magenta", 5),
    ("cyan", 6),
    ("white", 7),
    ("gray", 8),
    ("grey", 8),
];

const FOREGROUND_CODES: &[&str; 16] = &[
    "30", "31", "32", "33", "34", "35", "36", "37", "90", "91", "92", "93", "94", "95", "96", "97",
];

const BACKGROUND_CODES: &[&str; 16] = &[
    "40", "41", "42", "43", "44", "45", "46", "47", "100", "101", "102", "103", "104", "105",
    "106", "107",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Color {
    /// A colour of the palette. The first 16 are the named ones.
    Index(u8),
    Rgb(u8, u8, u8),
}

impl Color {
    /// A name such as `red` or `bright_red`, or a hex code such as `#ff5500`.
    pub fn parse(value: &str) -> Option<Self> {
        if value.starts_with('#') {
            return parse_hex(value).map(|(red, green, blue)| Self::Rgb(red, green, blue));
        }
        color_index(value).map(Self::Index)
    }

    /// What stands between `ESC [` and `m`.
    pub fn code(self, background: bool) -> String {
        let named = if background {
            BACKGROUND_CODES
        } else {
            FOREGROUND_CODES
        };
        let channel = if background { 48 } else { 38 };
        match self {
            Self::Index(index) => named
                .get(usize::from(index))
                .map_or_else(|| format!("{channel};5;{index}"), ToString::to_string),
            Self::Rgb(red, green, blue) => format!("{channel};2;{red};{green};{blue}"),
        }
    }

    pub fn sequence(self, background: bool) -> String {
        format!("\x1b[{}m", self.code(background))
    }
}

fn color_index(value: &str) -> Option<u8> {
    if let Some(name) = value.strip_prefix("bright_") {
        return STANDARD_COLORS.iter().find_map(|&(candidate, index)| {
            (candidate == name && index < 8).then_some(index.saturating_add(8))
        });
    }
    STANDARD_COLORS
        .iter()
        .find_map(|&(candidate, index)| (candidate == value).then_some(index))
}

fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    let value = value.strip_prefix('#')?;
    match value.as_bytes() {
        [red, green, blue] => Some((
            hex_digit(*red)?.saturating_mul(17),
            hex_digit(*green)?.saturating_mul(17),
            hex_digit(*blue)?.saturating_mul(17),
        )),
        [
            red_high,
            red_low,
            green_high,
            green_low,
            blue_high,
            blue_low,
        ] => Some((
            (hex_digit(*red_high)? << 4) | hex_digit(*red_low)?,
            (hex_digit(*green_high)? << 4) | hex_digit(*green_low)?,
            (hex_digit(*blue_high)? << 4) | hex_digit(*blue_low)?,
        )),
        _ => None,
    }
}

fn hex_digit(value: u8) -> Option<u8> {
    u8::try_from(char::from(value).to_digit(16)?).ok()
}

#[cfg(test)]
mod tests {
    use super::Color;

    #[test]
    fn colours_have_names_hex_codes_and_numbers() {
        for (name, foreground, background) in [
            ("black", "30", "40"),
            ("red", "31", "41"),
            ("grey", "90", "100"),
            ("bright_red", "91", "101"),
            ("bright_white", "97", "107"),
            ("#ff5500", "38;2;255;85;0", "48;2;255;85;0"),
            ("#f50", "38;2;255;85;0", "48;2;255;85;0"),
        ] {
            let color = Color::parse(name).expect(name);
            assert_eq!(color.code(false), foreground);
            assert_eq!(color.code(true), background);
        }
        assert_eq!(Color::Index(196).sequence(false), "\x1b[38;5;196m");
        assert_eq!(Color::Index(255).sequence(true), "\x1b[48;5;255m");
        for wrong in ["", "purple", "bright_gray", "ff5500", "#ggg", "#12345", "#"] {
            assert_eq!(Color::parse(wrong), None, "{wrong}");
        }
    }
}
