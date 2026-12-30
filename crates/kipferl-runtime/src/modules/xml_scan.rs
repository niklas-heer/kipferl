//! The tokens of XML, for `xml_parser`. Every function reads from an index of
//! the data and gives the index behind the token. The rules and the places of
//! errors are those of Expat.

#[derive(Clone, Copy)]
pub enum Stop {
    /// The data ends inside the token.
    Partial,
    PartialCharacter,
    /// The token cannot be right, because of the character at this index.
    Invalid(usize),
}

pub type Scan<T> = Result<T, Stop>;

pub const fn next(at: usize) -> usize {
    at.saturating_add(1)
}

pub fn size(data: &[u8]) -> u64 {
    u64::try_from(data.len()).unwrap_or(u64::MAX)
}

pub fn byte(text: &[u8], at: usize) -> Scan<u8> {
    text.get(at).copied().ok_or(Stop::Partial)
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

fn skip_space(text: &[u8], mut at: usize) -> usize {
    while text.get(at).copied().is_some_and(is_space) {
        at = next(at);
    }
    at
}

/// The character at an index, and the index behind it.
fn character(text: &[u8], at: usize) -> Scan<(char, usize)> {
    let first = byte(text, at)?;
    let size = match first {
        b' '..=0x7F | b'\t' | b'\n' | b'\r' => return Ok((char::from(first), next(at))),
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return Err(Stop::Invalid(at)),
    };
    let after = at.saturating_add(size);
    let bytes = text.get(at..after).ok_or(Stop::PartialCharacter)?;
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.chars().next())
        .filter(|letter| !matches!(letter, '\u{FFFE}' | '\u{FFFF}'))
        .map(|letter| (letter, after))
        .ok_or(Stop::Invalid(at))
}

/// Letters that Unicode got after XML 1.0 are not part of names.
const fn is_early(letter: char) -> bool {
    !matches!(letter, '\u{3400}'..='\u{4DFF}' | '\u{A000}'..='\u{ABFF}' | '\u{D7A4}'..)
}

fn starts_name(letter: char) -> bool {
    match letter {
        'a'..='z' | 'A'..='Z' | '_' => true,
        '\0'..='\x7F' => false,
        _ => letter.is_alphabetic() && is_early(letter),
    }
}

fn continues_name(letter: char) -> bool {
    match letter {
        'a'..='z'
        | 'A'..='Z'
        | '0'..='9'
        | '_'
        | '-'
        | '.'
        | '\u{B7}'
        | '\u{300}'..='\u{345}'
        | '\u{20D0}'..='\u{20DC}' => true,
        '\0'..='\x7F' => false,
        _ => letter.is_alphanumeric() && is_early(letter),
    }
}

fn name_start(text: &[u8], at: usize) -> Scan<usize> {
    match character(text, at)? {
        (letter, after) if starts_name(letter) => Ok(after),
        _ => Err(Stop::Invalid(at)),
    }
}

/// Go on to the first character that is not part of the name.
fn name_rest(text: &[u8], mut at: usize) -> Scan<usize> {
    loop {
        match character(text, at) {
            Ok((letter, after)) if continues_name(letter) => at = after,
            Ok(_) | Err(Stop::Invalid(_)) => return Ok(at),
            Err(stop) => return Err(stop),
        }
    }
}

fn name(text: &[u8], at: usize) -> Scan<usize> {
    name_rest(text, name_start(text, at)?)
}

/// A name with at most one prefix.
fn prefixed_name(text: &[u8], at: usize) -> Scan<usize> {
    let end = name(text, at)?;
    if byte(text, end)? == b':' {
        name(text, next(end))
    } else {
        Ok(end)
    }
}

pub struct Attribute {
    pub start: usize,
    pub end: usize,
    pub value: usize,
    pub value_end: usize,
}

pub struct StartTag {
    pub name_end: usize,
    pub attributes: Vec<Attribute>,
    pub is_empty: bool,
    pub end: usize,
}

pub fn start_tag(text: &[u8], at: usize) -> Scan<StartTag> {
    let name_end = prefixed_name(text, next(at))?;
    let mut attributes = Vec::new();
    let mut place = name_end;
    loop {
        let start = skip_space(text, place);
        let (is_empty, end) = match byte(text, start)? {
            b'>' => (false, next(start)),
            b'/' if byte(text, next(start))? == b'>' => (true, start.saturating_add(2)),
            b'/' => return Err(Stop::Invalid(next(start))),
            _ if start == place => return Err(Stop::Invalid(start)),
            _ => {
                let attribute = attribute(text, start)?;
                place = next(attribute.value_end);
                attributes.push(attribute);
                continue;
            }
        };
        return Ok(StartTag {
            name_end,
            attributes,
            is_empty,
            end,
        });
    }
}

fn attribute(text: &[u8], start: usize) -> Scan<Attribute> {
    let end = prefixed_name(text, start)?;
    let equals = skip_space(text, end);
    if byte(text, equals)? != b'=' {
        return Err(Stop::Invalid(equals));
    }
    let open = skip_space(text, next(equals));
    let quote = byte(text, open)?;
    if !matches!(quote, b'"' | b'\'') {
        return Err(Stop::Invalid(open));
    }
    let mut at = next(open);
    loop {
        at = match byte(text, at)? {
            b'<' => return Err(Stop::Invalid(at)),
            b'&' => reference_end(text, at)?,
            found if found == quote => break,
            b' '..=0x7F => next(at),
            _ => character(text, at)?.1,
        };
    }
    Ok(Attribute {
        start,
        end,
        value: next(open),
        value_end: at,
    })
}

/// The end of the name and of the tag.
pub fn end_tag(text: &[u8], at: usize) -> Scan<(usize, usize)> {
    let mut end = name(text, at.saturating_add(2))?;
    // The name has to be that of the start, so nothing checks its prefix.
    while byte(text, end)? == b':' {
        end = name_rest(text, next(end))?;
    }
    let close = skip_space(text, end);
    if byte(text, close)? == b'>' {
        Ok((end, next(close)))
    } else {
        Err(Stop::Invalid(close))
    }
}

pub fn comment_end(text: &[u8], at: usize) -> Scan<usize> {
    for place in [at.saturating_add(2), at.saturating_add(3)] {
        if byte(text, place)? != b'-' {
            return Err(Stop::Invalid(place));
        }
    }
    let mut at = at.saturating_add(4);
    loop {
        let (letter, after) = character(text, at)?;
        at = after;
        if letter == '-' && byte(text, at)? == b'-' {
            let close = next(at);
            return if byte(text, close)? == b'>' {
                Ok(next(close))
            } else {
                Err(Stop::Invalid(close))
            };
        }
    }
}

/// The end of the target of a processing instruction, and its own end.
pub fn instruction_end(text: &[u8], at: usize) -> Scan<(usize, usize)> {
    let start = at.saturating_add(2);
    let target = name(text, start)?;
    let word = text.get(start..target).unwrap_or(&[]);
    // Only the lower-case form is an XML declaration.
    let is_wrong = word.eq_ignore_ascii_case(b"xml") && word != b"xml";
    let mut at = target;
    match byte(text, at)? {
        found if is_space(found) && !is_wrong => {}
        b'?' if !is_wrong => {
            return if byte(text, next(at))? == b'>' {
                Ok((target, at.saturating_add(2)))
            } else {
                Err(Stop::Invalid(next(at)))
            };
        }
        _ => return Err(Stop::Invalid(at)),
    }
    loop {
        let (letter, after) = character(text, at)?;
        at = after;
        if letter == '?' && byte(text, at)? == b'>' {
            return Ok((target, next(at)));
        }
    }
}

/// The target and the text of an instruction that has been found.
pub fn instruction(text: &[u8], at: usize, target: usize, end: usize) -> (&[u8], &[u8]) {
    let name = text.get(at.saturating_add(2)..target).unwrap_or(&[]);
    let start = skip_space(text, target);
    (name, text.get(start..end.saturating_sub(2)).unwrap_or(&[]))
}

/// The index behind `<![CDATA[`.
pub fn section_start(text: &[u8], at: usize) -> Scan<usize> {
    let mut at = at.saturating_add(3);
    for letter in b"CDATA[" {
        if byte(text, at)? != *letter {
            return Err(Stop::Invalid(at));
        }
        at = next(at);
    }
    Ok(at)
}

/// The end of the next piece of a CDATA section, or nothing at `]]>`.
pub fn section_end(text: &[u8], at: usize) -> Scan<Option<usize>> {
    match byte(text, at)? {
        b']' if byte(text, next(at))? == b']' && byte(text, at.saturating_add(2))? == b'>' => {
            return Ok(None);
        }
        b'\n' => return Ok(Some(next(at))),
        b'\r' => {
            let after = next(at);
            return Ok(Some(if byte(text, after)? == b'\n' {
                next(after)
            } else {
                after
            }));
        }
        _ => {}
    }
    let mut end = character(text, at)?.1;
    while let Ok((letter, after)) = character(text, end)
        && !matches!(letter, ']' | '\n' | '\r')
    {
        end = after;
    }
    Ok(Some(end))
}

/// The end of the next piece of text: a line end, or characters up to one or
/// to markup. `]]>` cannot be part of text.
pub fn text_end(text: &[u8], at: usize, more: bool) -> Scan<usize> {
    let second = text.get(next(at));
    match byte(text, at)? {
        b'\r' if second.is_none() && more => return Err(Stop::Partial),
        b'\r' if second == Some(&b'\n') => return Ok(at.saturating_add(2)),
        b'\r' | b'\n' => return Ok(next(at)),
        _ => {}
    }
    let mut end = at;
    loop {
        match text.get(end) {
            Some(b'<' | b'&' | b'\n' | b'\r') | None => return Ok(end),
            Some(b']') => {
                let rest = text.get(next(end)..).unwrap_or(&[]);
                if rest.starts_with(b"]>") {
                    return Err(Stop::Invalid(end.saturating_add(2)));
                }
                if more && b"]>".starts_with(rest) {
                    return if end == at {
                        Err(Stop::Partial)
                    } else {
                        Ok(end)
                    };
                }
                end = next(end);
            }
            Some(b' '..=0x7F) => end = next(end),
            Some(_) => match character(text, end) {
                Ok((_, after)) => end = after,
                Err(stop) if end == at => return Err(stop),
                Err(_) => return Ok(end),
            },
        }
    }
}

pub fn reference_end(text: &[u8], at: usize) -> Scan<usize> {
    let start = next(at);
    let end = if byte(text, start)? == b'#' {
        let is_hexadecimal = byte(text, next(start))? == b'x';
        let digits = start.saturating_add(if is_hexadecimal { 2 } else { 1 });
        let is_digit = |byte: u8| {
            if is_hexadecimal {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            }
        };
        let mut end = digits;
        while is_digit(byte(text, end)?) {
            end = next(end);
        }
        if end == digits {
            return Err(Stop::Invalid(end));
        }
        end
    } else {
        name(text, start)?
    };
    if byte(text, end)? == b';' {
        Ok(next(end))
    } else {
        Err(Stop::Invalid(end))
    }
}

/// The character of a reference by number or by one of the five fixed names,
/// without `&` and `;`. It is NUL for a wrong number.
pub fn simple_reference(name: &[u8]) -> Option<char> {
    Some(match name {
        b"lt" => '<',
        b"gt" => '>',
        b"amp" => '&',
        b"quot" => '"',
        b"apos" => '\'',
        [b'#', digits @ ..] => numbered(digits).unwrap_or('\0'),
        _ => return None,
    })
}

fn numbered(digits: &[u8]) -> Option<char> {
    let (digits, radix) = digits
        .strip_prefix(b"x")
        .map_or((digits, 10), |digits| (digits, 16));
    let mut number = 0_u32;
    for digit in digits {
        let digit = char::from(*digit).to_digit(radix)?;
        number = number.checked_mul(radix)?.checked_add(digit)?;
    }
    char::from_u32(number).filter(|letter| {
        !matches!(letter, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}')
    })
}

/// The prefix that an attribute binds: `p` for `xmlns:p`, empty for `xmlns`.
pub fn declared_prefix(key: &[u8]) -> Option<&[u8]> {
    match key.strip_prefix(b"xmlns")? {
        [] => Some(b""),
        [b':', prefix @ ..] => Some(prefix),
        _ => None,
    }
}

/// The text with every line end as `\n`.
pub fn with_newlines(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut after_return = false;
    for byte in text {
        match byte {
            b'\r' => out.push(b'\n'),
            b'\n' if after_return => {}
            _ => out.push(*byte),
        }
        after_return = *byte == b'\r';
    }
    out
}

// Before and after the root element, and in a document type

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Space,
    Comment,
    /// With the end of the target.
    Instruction(usize),
    XmlDeclaration,
    /// `<!` and a word, whose end is here.
    Declaration(usize),
    /// `<![`, which is never right before the root element
    Section,
    /// The start of the root element.
    Element,
    Name,
    /// Characters of a name that do not start one, such as a number.
    Word,
    /// A name in a content model, with `?`, `*` or `+`.
    Repeated,
    Literal,
    /// `%name;`
    ParameterReference,
    Percent,
    /// `#` and a word.
    Pound,
    OpenBracket,
    CloseBracket,
    OpenGroup,
    CloseGroup,
    Bar,
    Comma,
    /// `>`
    Close,
}

impl Kind {
    /// Whether the token can go on, or its end counts only with the next
    /// character, when it is the last one of the data.
    pub const fn is_open(self) -> bool {
        matches!(
            self,
            Self::Name
                | Self::Word
                | Self::Literal
                | Self::Pound
                | Self::CloseBracket
                | Self::CloseGroup
        )
    }
}

#[derive(Clone, Copy)]
pub struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

pub fn prolog_token(text: &[u8], start: usize) -> Scan<Token> {
    let after = next(start);
    let (kind, end) = match byte(text, start)? {
        b' ' | b'\t' | b'\n' | b'\r' => (Kind::Space, skip_space(text, start)),
        b'<' => match byte(text, after)? {
            b'!' => declaration_start(text, start)?,
            b'?' => {
                let (target, end) = instruction_end(text, start)?;
                let is_xml = text.get(start.saturating_add(2)..target) == Some(b"xml");
                let kind = if is_xml {
                    Kind::XmlDeclaration
                } else {
                    Kind::Instruction(target)
                };
                (kind, end)
            }
            0x80.. => (Kind::Element, after),
            _ => (Kind::Element, name_start(text, after)?),
        },
        quote @ (b'"' | b'\'') => (Kind::Literal, literal_end(text, after, quote)?),
        b'%' => match byte(text, after)? {
            found if is_space(found) || found == b'%' => (Kind::Percent, after),
            _ => {
                let end = name(text, after)?;
                if byte(text, end)? != b';' {
                    return Err(Stop::Invalid(end));
                }
                (Kind::ParameterReference, next(end))
            }
        },
        b'#' => (Kind::Pound, pound(text, after)?),
        b'[' => (Kind::OpenBracket, after),
        b']' if text
            .get(after..)
            .is_some_and(|rest| rest.starts_with(b"]>")) =>
        {
            (Kind::Section, after.saturating_add(2))
        }
        b']' => (Kind::CloseBracket, after),
        b'(' => (Kind::OpenGroup, after),
        b')' => match text.get(after) {
            Some(b'*' | b'+' | b'?') => (Kind::CloseGroup, next(after)),
            Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b',' | b'|' | b')') | None => {
                (Kind::CloseGroup, after)
            }
            Some(_) => return Err(Stop::Invalid(after)),
        },
        b'|' => (Kind::Bar, after),
        b',' => (Kind::Comma, after),
        b'>' => (Kind::Close, after),
        _ => word(text, start)?,
    };
    Ok(Token { kind, start, end })
}

/// A name or a word. It can end with the data, which the caller has to check.
fn word(text: &[u8], start: usize) -> Scan<(Kind, usize)> {
    let (first, after) = character(text, start)?;
    let mut kind = if starts_name(first) {
        Kind::Name
    } else if continues_name(first) || first == ':' {
        Kind::Word
    } else {
        return Err(Stop::Invalid(start));
    };
    let mut end = after;
    let mut is_prefixed = false;
    loop {
        match name_rest(text, end) {
            Ok(found) => end = found,
            Err(Stop::Partial) => return Ok((kind, text.len())),
            Err(stop) => return Err(stop),
        }
        match byte(text, end)? {
            b':' => {
                end = next(end);
                if kind == Kind::Name {
                    let follows =
                        is_prefixed || byte(text, end).map(|_| continues_at(text, end))?;
                    if is_prefixed || !follows {
                        kind = Kind::Word;
                    }
                    is_prefixed = true;
                }
            }
            b'?' | b'*' | b'+' if kind == Kind::Name => return Ok((Kind::Repeated, next(end))),
            b'>' | b')' | b',' | b'|' | b'[' | b'%' | b' ' | b'\t' | b'\r' | b'\n' => {
                return Ok((kind, end));
            }
            _ => return Err(Stop::Invalid(end)),
        }
    }
}

/// `#` and a word, from the place behind `#`.
fn pound(text: &[u8], start: usize) -> Scan<usize> {
    let (first, after) = character(text, start)?;
    if !starts_name(first) {
        return Err(Stop::Invalid(start));
    }
    let end = match name_rest(text, after) {
        Err(Stop::Partial) => return Ok(text.len()),
        other => other?,
    };
    match text.get(end) {
        Some(b' ' | b'\t' | b'\r' | b'\n' | b')' | b'>' | b'%' | b'|') => Ok(end),
        _ => Err(Stop::Invalid(end)),
    }
}

fn continues_at(text: &[u8], at: usize) -> bool {
    character(text, at).is_ok_and(|(letter, _)| continues_name(letter))
}

/// Whether a public identifier can have the character.
pub fn is_public(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b" \r\n-'()+,./:=?;!*#@$_%".contains(&byte)
}

fn declaration_start(text: &[u8], start: usize) -> Scan<(Kind, usize)> {
    let word = start.saturating_add(2);
    match byte(text, word)? {
        b'-' => return Ok((Kind::Comment, comment_end(text, start)?)),
        b'[' => return Ok((Kind::Section, next(word))),
        _ => {}
    }
    let mut end = word;
    while byte(text, end)?.is_ascii_alphabetic() || text.get(end) == Some(&b'_') {
        end = next(end);
    }
    let is_end = match byte(text, end)? {
        b'%' => {
            let after = byte(text, next(end))?;
            !is_space(after) && after != b'%'
        }
        found => is_space(found),
    };
    if is_end && end > word {
        Ok((Kind::Declaration(end), end))
    } else {
        Err(Stop::Invalid(end))
    }
}

fn literal_end(text: &[u8], mut at: usize, quote: u8) -> Scan<usize> {
    while byte(text, at)? != quote {
        at = character(text, at)?.1;
    }
    let end = next(at);
    match text.get(end) {
        None | Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'%' | b'[') => Ok(end),
        Some(_) => Err(Stop::Invalid(end)),
    }
}

/// The text that an entity stands for: references to characters are resolved,
/// those to other entities stay. An error has its code and place.
pub fn entity_value(text: &[u8], mut at: usize, end: usize) -> Result<Vec<u8>, (u8, usize)> {
    let mut value = Vec::new();
    let text = text.get(..end).unwrap_or(text);
    while let Some(byte) = text.get(at) {
        let mut after = next(at);
        match byte {
            b'%' => {
                return Err(match name(text, after) {
                    Ok(end) if text.get(end) == Some(&b';') => (10, at),
                    Ok(end) => (4, end),
                    Err(_) => (4, at),
                });
            }
            b'&' => {
                after = reference_end(text, at).map_err(|stop| match stop {
                    Stop::Invalid(place) => (4, place),
                    Stop::Partial | Stop::PartialCharacter => (4, at),
                })?;
                let name = text.get(next(at)..after.saturating_sub(1)).unwrap_or(&[]);
                if name.first() == Some(&b'#') {
                    let letter = simple_reference(name)
                        .filter(|letter| *letter != '\0')
                        .ok_or((14, at))?;
                    value.extend_from_slice(letter.encode_utf8(&mut [0; 4]).as_bytes());
                } else {
                    value.extend_from_slice(text.get(at..after).unwrap_or(&[]));
                }
            }
            b'\r' => {
                value.push(b'\n');
                if text.get(after) == Some(&b'\n') {
                    after = next(after);
                }
            }
            _ => value.push(*byte),
        }
        at = after;
    }
    Ok(value)
}

#[derive(Default)]
pub struct Declaration {
    /// Where the name of the encoding is.
    pub encoding: Option<(usize, usize)>,
    pub is_standalone: bool,
}

/// Read an XML declaration from `<?xml` to `?>`. An error is a place.
pub fn xml_declaration(text: &[u8], at: usize, end: usize) -> Result<Declaration, usize> {
    let end = end.saturating_sub(2);
    let mut found = Declaration::default();
    let mut at = at.saturating_add(5);
    let mut step = 0_u8;
    loop {
        let start = skip_space(text, at);
        if start >= end {
            return if step == 0 { Err(at) } else { Ok(found) };
        }
        if start == at || step == 3 {
            return Err(start);
        }
        let mut name_end = start;
        while name_end < end
            && text
                .get(name_end)
                .is_some_and(|byte| byte.is_ascii() && *byte != b'=' && !is_space(*byte))
        {
            name_end = next(name_end);
        }
        let equals = skip_space(text, name_end);
        if equals >= end || equals == start || text.get(equals) != Some(&b'=') {
            return Err(equals);
        }
        let open = skip_space(text, next(equals));
        let Some(quote @ (b'"' | b'\'')) = text.get(open) else {
            return Err(open);
        };
        let value = next(open);
        let mut close = value;
        while text
            .get(close)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(byte))
        {
            close = next(close);
        }
        if text.get(close) != Some(quote) {
            return Err(close);
        }
        let word = text.get(value..close).unwrap_or(&[]);
        step = match (text.get(start..name_end).unwrap_or(&[]), step) {
            (b"version", 0) => 1,
            (b"encoding", 1) => {
                if !word.first().is_some_and(u8::is_ascii_alphabetic) {
                    return Err(value);
                }
                found.encoding = Some((value, close));
                2
            }
            (b"standalone", 1 | 2) => {
                match word {
                    b"yes" => found.is_standalone = true,
                    b"no" => {}
                    _ => return Err(value),
                }
                3
            }
            _ => return Err(start),
        };
        at = next(close);
    }
}
