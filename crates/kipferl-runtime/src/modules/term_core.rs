/// How long to wait after an Escape for the rest of a sequence. A slow
/// connection splits an arrow key into parts, and a person who presses Escape
/// does not notice this time.
pub(super) const SEQUENCE_MILLISECONDS: u8 = 100;

/// Whether `bytes` are the start of a sequence that another part can finish.
pub(super) fn is_unfinished(bytes: &[u8]) -> bool {
    match bytes {
        [0x1b] => true,
        [0x1b, b'[' | b'O', rest @ ..] => !rest.iter().any(|byte| (0x40..=0x7e).contains(byte)),
        _ => false,
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum DecodedKey<'a> {
    None,
    Named(&'static str),
    Text(&'a [u8]),
}

/// The first key in `bytes`, and how many bytes belong to it.
pub(super) fn decode_key(bytes: &[u8]) -> (DecodedKey<'_>, usize) {
    let Some(first) = bytes.first() else {
        return (DecodedKey::None, 0);
    };
    if let [0x1b, b'[' | b'O', rest @ ..] = bytes {
        // The bytes of the sequence up to and with its final one.
        let length = rest
            .iter()
            .position(|byte| (0x40..=0x7e).contains(byte))
            .map_or(bytes.len(), |end| end.saturating_add(3));
        let sequence = bytes.get(..length).unwrap_or(bytes);
        let key = match sequence.get(2..).unwrap_or_default() {
            b"A" => DecodedKey::Named("up"),
            b"B" => DecodedKey::Named("down"),
            b"C" => DecodedKey::Named("right"),
            b"D" => DecodedKey::Named("left"),
            b"H" | b"1~" | b"7~" => DecodedKey::Named("home"),
            b"F" | b"4~" | b"8~" => DecodedKey::Named("end"),
            b"3~" => DecodedKey::Named("delete"),
            b"5~" => DecodedKey::Named("pageup"),
            b"6~" => DecodedKey::Named("pagedown"),
            _ => DecodedKey::Text(sequence),
        };
        return (key, length);
    }
    let named = match *first {
        b'\r' | b'\n' => Some("enter"),
        0x1b => Some("escape"),
        0x7f | 0x08 => Some("backspace"),
        b'\t' => Some("tab"),
        3 => Some("ctrl-c"),
        _ => None,
    };
    if let Some(named) = named {
        return (DecodedKey::Named(named), 1);
    }
    let length = character_length(*first).min(bytes.len());
    (
        DecodedKey::Text(bytes.get(..length).unwrap_or(bytes)),
        length,
    )
}

/// How many bytes the UTF-8 character has that starts with `first`.
pub(super) const fn character_length(first: u8) -> usize {
    match first {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 1,
    }
}

/// The bytes that the last read cut off from a character.
pub(super) fn missing_bytes(text: &[u8]) -> u64 {
    let wanted = text.first().map_or(0, |first| character_length(*first));
    u64::try_from(wanted.saturating_sub(text.len())).unwrap_or(0)
}

pub(super) fn cursor_position(x: i64, y: i64) -> Option<String> {
    bounded(
        format!("\x1b[{};{}H", y.wrapping_add(1), x.wrapping_add(1)),
        32,
    )
}

/// Terminals read 0 as 1, so a move by nothing has to stay out.
pub(super) fn cursor_move(count: i64, direction: char) -> String {
    debug_assert!(matches!(direction, 'A' | 'B' | 'C' | 'D'));
    if count <= 0 {
        return String::new();
    }
    format!("\x1b[{count}{direction}")
}

fn bounded(value: String, capacity: usize) -> Option<String> {
    (value.len() <= capacity).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::{DecodedKey, cursor_move, cursor_position, decode_key, missing_bytes};

    #[test]
    fn key_vectors_match_zig() {
        for (bytes, expected) in [
            (&b"\x1b[A"[..], "up"),
            (&b"\x1bOA"[..], "up"),
            (&b"\x1b[1~"[..], "home"),
            (&b"\x1b[4~"[..], "end"),
            (&b"\x1b[B"[..], "down"),
            (&b"\x1b[C"[..], "right"),
            (&b"\x1b[D"[..], "left"),
            (&b"\x1b[H"[..], "home"),
            (&b"\x1b[F"[..], "end"),
            (&b"\x1b[3~"[..], "delete"),
            (&b"\x1b[5~"[..], "pageup"),
            (&b"\x1b[6~"[..], "pagedown"),
            (&b"\r"[..], "enter"),
            (&b"\n"[..], "enter"),
            (&b"\x1b"[..], "escape"),
            (&b"\x7f"[..], "backspace"),
            (&b"\x08"[..], "backspace"),
            (&b"\t"[..], "tab"),
            (&b"\x03"[..], "ctrl-c"),
        ] {
            assert_eq!(
                decode_key(bytes),
                (DecodedKey::Named(expected), bytes.len())
            );
        }
        assert_eq!(decode_key(b""), (DecodedKey::None, 0));
        assert_eq!(decode_key(b"x"), (DecodedKey::Text(b"x"), 1));
        assert_eq!(decode_key(b"\x1b[Z"), (DecodedKey::Text(b"\x1b[Z"), 3));
    }

    #[test]
    fn keys_that_arrive_together_stay_apart() {
        assert_eq!(decode_key(b"\x1b[A\x1b[A"), (DecodedKey::Named("up"), 3));
        assert_eq!(decode_key(b"abc"), (DecodedKey::Text(b"a"), 1));
        assert_eq!(
            decode_key("éa".as_bytes()),
            (DecodedKey::Text("é".as_bytes()), 2)
        );
        assert_eq!(
            decode_key(b"\x1b[1;5C"),
            (DecodedKey::Text(b"\x1b[1;5C"), 6)
        );
        assert_eq!(missing_bytes(b"\xf0\x9f"), 2);
        assert_eq!(missing_bytes(b"a"), 0);
    }

    #[test]
    fn terminal_sequences_match_zig() {
        assert_eq!(cursor_position(2, 3).as_deref(), Some("\x1b[4;3H"));
        assert_eq!(cursor_position(-1, -1).as_deref(), Some("\x1b[0;0H"));
        assert_eq!(cursor_move(1, 'A'), "\x1b[1A");
        assert_eq!(cursor_move(0, 'A'), "");
        assert_eq!(cursor_move(-2, 'D'), "");
        assert!(cursor_position(i64::MAX, i64::MAX).is_none());
    }
}
