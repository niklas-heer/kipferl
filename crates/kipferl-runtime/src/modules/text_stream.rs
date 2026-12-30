//! Text on top of a `ByteStream`: decoding, encoding and line ends.
use super::codec::{self, CodecError, Encoding, Errors};
use super::stream::{ByteStream, Fail};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Newline {
    /// `newline=None`: every line end reads as `\n`.
    Translate,
    /// `newline=""`: lines end at any line end, which is kept.
    Any,
    LineFeed,
    CarriageReturn,
    Both,
}

impl Newline {
    pub const fn parse(value: Option<&[u8]>) -> Option<Self> {
        Some(match value {
            None => Self::Translate,
            Some(b"") => Self::Any,
            Some(b"\n") => Self::LineFeed,
            Some(b"\r") => Self::CarriageReturn,
            Some(b"\r\n") => Self::Both,
            Some(_) => return None,
        })
    }

    /// The argument that chooses this mode.
    pub const fn text(self) -> Option<&'static str> {
        match self {
            Self::Translate => None,
            Self::Any => Some(""),
            Self::LineFeed => Some("\n"),
            Self::CarriageReturn => Some("\r"),
            Self::Both => Some("\r\n"),
        }
    }

    const fn is_universal(self) -> bool {
        matches!(self, Self::Translate | Self::Any)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TextFail {
    Stream(Fail),
    /// Input that is malformed in the file's encoding.
    Decode(CodecError, Vec<u8>),
    /// Text that the file's encoding cannot represent.
    Encode(CodecError, Vec<u8>),
}

impl From<Fail> for TextFail {
    fn from(fail: Fail) -> Self {
        Self::Stream(fail)
    }
}

/// Line ends seen so far, for the `newlines` attribute.
#[derive(Clone, Copy, Default)]
pub struct Seen {
    pub carriage_return: bool,
    pub line_feed: bool,
    pub both: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent property that Python programs can read or set."
)]
pub struct TextState {
    pub encoding: Encoding,
    pub errors: Errors,
    pub newline: Newline,
    pub line_buffering: bool,
    pub write_through: bool,
    pub seen: Seen,
    /// `tell()` is unavailable while a `for` loop reads ahead.
    pub iterating: bool,
    /// The input was transcoded to UTF-8, so positions have no meaning.
    pub transcoded: bool,
    started_reading: bool,
    started_writing: bool,
}

enum LineEnd {
    /// The line takes this many bytes, of which the second number are its end.
    At(usize, usize),
    /// Nothing found; everything before this offset has been searched.
    Missing(usize),
}

fn find(haystack: &[u8], from: usize, needle: impl Fn(u8) -> bool) -> Option<usize> {
    haystack
        .get(from..)?
        .iter()
        .position(|byte| needle(*byte))
        .map(|index| index.saturating_add(from))
}

impl TextState {
    pub const fn new(encoding: Encoding, errors: Errors, newline: Newline) -> Self {
        Self {
            encoding,
            errors,
            newline,
            line_buffering: false,
            write_through: false,
            seen: Seen {
                carriage_return: false,
                line_feed: false,
                both: false,
            },
            iterating: false,
            transcoded: false,
            started_reading: false,
            started_writing: false,
        }
    }

    /// Forget where the stream was, after a seek.
    pub const fn restart(&mut self, at_start: bool) {
        self.iterating = false;
        self.started_reading = !at_start;
        self.started_writing = !at_start;
    }

    /// An appended or repositioned file gets no second byte order mark.
    pub const fn skip_mark(&mut self) {
        self.started_writing = true;
    }

    fn prepare(&mut self, stream: &mut ByteStream) -> Result<(), TextFail> {
        if self.started_reading || self.transcoded {
            return Ok(());
        }
        match self.encoding {
            Encoding::Utf8Sig => {
                while stream.unread().len() < 3
                    && b"\xEF\xBB\xBF".starts_with(stream.unread())
                    && stream.fill()? > 0
                {}
                if stream.unread().starts_with(b"\xEF\xBB\xBF") {
                    stream.consume(3);
                }
            }
            encoding if !encoding.is_ascii_compatible() => {
                // Line ends are not single bytes here, so convert it all.
                while stream.fill()? > 0 {}
                let input = stream.unread().to_vec();
                let text = codec::decode(&input, encoding, self.errors)
                    .map_err(|error| TextFail::Decode(error, input))?;
                stream.replace_unread(text);
                self.transcoded = true;
            }
            _ => {}
        }
        self.started_reading = true;
        Ok(())
    }

    const fn input_encoding(&self) -> (Encoding, Errors) {
        if self.transcoded {
            return (Encoding::Utf8, Errors::SurrogatePass);
        }
        match self.encoding {
            Encoding::Utf8Sig => (Encoding::Utf8, self.errors),
            other => (other, self.errors),
        }
    }

    fn decode(&self, bytes: Vec<u8>) -> Result<Vec<u8>, TextFail> {
        let (encoding, errors) = self.input_encoding();
        if encoding == Encoding::Utf8 {
            return match String::from_utf8(bytes) {
                Ok(text) => Ok(text.into_bytes()),
                Err(error) => {
                    let bytes = error.into_bytes();
                    codec::decode(&bytes, encoding, errors)
                        .map_err(|error| TextFail::Decode(error, bytes))
                }
            };
        }
        codec::decode(&bytes, encoding, errors).map_err(|error| TextFail::Decode(error, bytes))
    }

    fn line_end(&self, unread: &[u8], from: usize, complete: bool) -> LineEnd {
        let at = |index: usize, width: usize| LineEnd::At(index.saturating_add(width), width);
        match self.newline {
            Newline::LineFeed => find(unread, from, |byte| byte == b'\n')
                .map_or(LineEnd::Missing(unread.len()), |index| at(index, 1)),
            Newline::CarriageReturn => find(unread, from, |byte| byte == b'\r')
                .map_or(LineEnd::Missing(unread.len()), |index| at(index, 1)),
            Newline::Both => {
                let mut from = from;
                while let Some(index) = find(unread, from, |byte| byte == b'\r') {
                    match unread.get(index.saturating_add(1)) {
                        Some(b'\n') => return at(index, 2),
                        Some(_) => from = index.saturating_add(1),
                        None => return LineEnd::Missing(index),
                    }
                }
                LineEnd::Missing(unread.len())
            }
            Newline::Translate | Newline::Any => {
                let Some(index) = find(unread, from, |byte| byte == b'\n' || byte == b'\r') else {
                    return LineEnd::Missing(unread.len());
                };
                if unread.get(index) == Some(&b'\n') {
                    return at(index, 1);
                }
                match unread.get(index.saturating_add(1)) {
                    Some(b'\n') => at(index, 2),
                    None if !complete => LineEnd::Missing(index),
                    _ => at(index, 1),
                }
            }
        }
    }

    const fn note(&mut self, end: &[u8]) {
        match end {
            b"\r\n" => self.seen.both = true,
            b"\r" => self.seen.carriage_return = true,
            b"\n" => self.seen.line_feed = true,
            _ => {}
        }
    }

    /// The next line in UTF-8, empty at the end of the file.
    pub fn read_line(
        &mut self,
        stream: &mut ByteStream,
        limit: Option<usize>,
    ) -> Result<Vec<u8>, TextFail> {
        self.prepare(stream)?;
        let mut from = 0;
        let mut complete = false;
        let (size, end) = loop {
            match self.line_end(stream.unread(), from, complete) {
                LineEnd::At(size, end) => break (size, end),
                LineEnd::Missing(_) if complete => break (stream.unread().len(), 0),
                LineEnd::Missing(searched) => {
                    from = searched;
                    // Enough characters end the line without waiting for more.
                    if let Some(limit) = limit
                        && self.measure(stream.unread(), limit, false).is_some()
                    {
                        return self.read(stream, Some(limit));
                    }
                }
            }
            complete = stream.fill()? == 0;
        };
        if let Some(limit) = limit {
            let body = stream
                .unread()
                .get(..size.saturating_sub(end))
                .unwrap_or(&[]);
            let (encoding, _) = self.input_encoding();
            let characters = if encoding.is_single_byte() {
                body.len()
            } else {
                codec::character_count(body)
            };
            if characters.saturating_add(end) > limit {
                return self.read(stream, Some(limit));
            }
        }
        let mut bytes = stream.take(size);
        if end > 0 {
            let body = bytes.len().saturating_sub(end);
            if self.newline.is_universal() {
                self.note(bytes.get(body..).unwrap_or(&[]));
            }
            if self.newline == Newline::Translate {
                bytes.truncate(body);
                bytes.push(b'\n');
            }
        }
        self.decode(bytes)
    }

    /// Up to `limit` characters in UTF-8, or all of the remaining text.
    pub fn read(
        &mut self,
        stream: &mut ByteStream,
        limit: Option<usize>,
    ) -> Result<Vec<u8>, TextFail> {
        self.prepare(stream)?;
        let Some(limit) = limit else {
            if stream.target == super::stream::Target::Object || self.transcoded {
                while !self.transcoded && stream.fill()? > 0 {}
            } else {
                stream.fill_all()?;
            }
            let bytes = stream.take(usize::MAX);
            let text = self.decode(bytes)?;
            return Ok(self.translate(text));
        };
        // Find the end of the characters first and take the bytes only then,
        // so that an interruption loses nothing.
        let mut complete = false;
        loop {
            if let Some(size) = self.measure(stream.unread(), limit, complete) {
                let bytes = stream.take(size);
                let text = self.decode(bytes)?;
                return Ok(self.translate(text));
            }
            complete = stream.fill()? == 0;
        }
    }

    /// Bytes that hold `limit` characters, if that many have been read.
    fn measure(&self, unread: &[u8], limit: usize, complete: bool) -> Option<usize> {
        let (encoding, _) = self.input_encoding();
        let mut offset = 0_usize;
        for _ in 0..limit {
            let Some(rest) = unread.get(offset..).filter(|rest| !rest.is_empty()) else {
                return complete.then_some(offset);
            };
            let width = match rest {
                [b'\r'] if !complete && self.newline.is_universal() => return None,
                [b'\r', b'\n', ..] if self.newline == Newline::Translate => 2,
                [first, ..] if first.is_ascii() || encoding.is_single_byte() => 1,
                _ => {
                    let head = rest.get(..4).unwrap_or(rest);
                    let valid = match std::str::from_utf8(head) {
                        Ok(_) => head.len(),
                        Err(error) => error.valid_up_to(),
                    };
                    if valid > 0 {
                        codec::next_code_point(head).map_or(1, |(_, width)| width)
                    } else if !complete && codec::incomplete_tail(head) == head.len() {
                        return None;
                    } else {
                        // Malformed bytes count one by one; the decoder
                        // decides what they become.
                        1
                    }
                }
            };
            offset = offset.saturating_add(width);
        }
        Some(offset)
    }

    /// Apply universal newlines to decoded text.
    fn translate(&mut self, text: Vec<u8>) -> Vec<u8> {
        if !self.newline.is_universal() {
            return text;
        }
        if !text.contains(&b'\r') {
            self.seen.line_feed |= text.contains(&b'\n');
            return text;
        }
        let mut output = Vec::with_capacity(text.len());
        let mut rest = text.as_slice();
        while let Some(index) = find(rest, 0, |byte| byte == b'\r' || byte == b'\n') {
            let tail = rest.get(index..).unwrap_or(&[]);
            let end = tail.strip_prefix(b"\r\n").map_or(1, |_| 2);
            self.note(tail.get(..end).unwrap_or(&[]));
            output.extend_from_slice(rest.get(..index).unwrap_or(&[]));
            output.push(b'\n');
            rest = tail.get(end..).unwrap_or(&[]);
        }
        if self.newline == Newline::Any {
            return text;
        }
        output.extend_from_slice(rest);
        output
    }

    /// Convert text for the file. The caller passes the result to the stream.
    pub fn encode(&mut self, text: &[u8]) -> Result<Vec<u8>, TextFail> {
        let translated;
        let text = match self.newline {
            Newline::CarriageReturn | Newline::Both if text.contains(&b'\n') => {
                let end: &[u8] = if self.newline == Newline::Both {
                    b"\r\n"
                } else {
                    b"\r"
                };
                translated = text
                    .split(|byte| *byte == b'\n')
                    .collect::<Vec<_>>()
                    .join(end);
                translated.as_slice()
            }
            _ => text,
        };
        let first = !self.started_writing && !text.is_empty();
        let bytes = codec::encode(text, self.encoding, self.errors, first)
            .map_err(|error| TextFail::Encode(error, text.to_vec()))?;
        self.started_writing |= first;
        Ok(bytes)
    }

    /// Whether written text must reach the file at once.
    pub fn must_flush(&self, text: &[u8]) -> bool {
        self.write_through
            || (self.line_buffering && text.iter().any(|byte| matches!(byte, b'\n' | b'\r')))
    }
}

#[cfg(test)]
mod tests {
    use super::super::codec::{Encoding, Errors};
    use super::super::stream::{Access, ByteStream, Fail, Shared, Target, lock};
    use super::{Newline, TextFail, TextState};

    fn source(content: &[u8]) -> Shared {
        let access = Access {
            read: true,
            write: false,
            append: false,
        };
        let stream = ByteStream::open(-1, Target::Object, access, 0);
        lock(&stream).feed(content);
        stream
    }

    fn text(newline: Newline) -> TextState {
        TextState::new(Encoding::Utf8, Errors::Strict, newline)
    }

    #[test]
    fn waits_for_the_byte_after_a_carriage_return() {
        let stream = source(b"a\r");
        let mut stream = lock(&stream);
        let mut state = text(Newline::Translate);
        let more = Err(TextFail::Stream(Fail::NeedMore));
        assert_eq!(state.read_line(&mut stream, None), more);
        stream.feed(b"\nb");
        assert_eq!(state.read_line(&mut stream, None), Ok(b"a\n".to_vec()));
        assert_eq!(state.read(&mut stream, Some(5)), more);
        stream.feed(b"");
        assert_eq!(state.read(&mut stream, Some(5)), Ok(b"b".to_vec()));
        drop(stream);
        assert!(state.seen.both && !state.seen.carriage_return);
    }

    #[test]
    fn counts_characters_across_split_sequences() {
        let stream = source(b"\xc3");
        let mut stream = lock(&stream);
        let mut state = text(Newline::Any);
        assert_eq!(
            state.read(&mut stream, Some(2)),
            Err(TextFail::Stream(Fail::NeedMore))
        );
        stream.feed("éx€".as_bytes().get(1..).expect("fixture"));
        assert_eq!(state.read(&mut stream, Some(2)), Ok("éx".into()));
        assert_eq!(state.read_line(&mut stream, Some(1)), Ok("€".into()));
        drop(stream);
    }

    #[test]
    fn keeps_or_translates_line_ends() {
        for (newline, lines) in [
            (Newline::Translate, vec!["a\n", "b\n", "c\n"]),
            (Newline::Any, vec!["a\r\n", "b\r", "c\n"]),
            (Newline::LineFeed, vec!["a\r\n", "b\rc\n"]),
            (Newline::CarriageReturn, vec!["a\r", "\nb\r", "c\n"]),
            (Newline::Both, vec!["a\r\n", "b\rc\n"]),
        ] {
            let stream = source(b"a\r\nb\rc\n");
            let mut stream = lock(&stream);
            let mut state = text(newline);
            let mut read = Vec::new();
            loop {
                match state.read_line(&mut stream, None) {
                    Ok(line) if line.is_empty() => break,
                    Ok(line) => read.push(String::from_utf8(line).expect("text")),
                    Err(_) => stream.feed(b""),
                }
            }
            assert_eq!(read, lines, "{newline:?}");
        }
    }
}
