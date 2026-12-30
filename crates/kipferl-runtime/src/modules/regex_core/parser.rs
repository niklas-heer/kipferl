//! Pattern parser with `CPython` 3.12's syntax, error texts, and positions.
//!
//! The structure follows `Lib/re/_parser.py` so that every message points at
//! the same character. Bytes patterns are parsed as Latin-1 text.

use super::unicode::{encode, is_identifier, python_repr};

pub const FLAG_TEMPLATE: u32 = 1;
pub const FLAG_IGNORECASE: u32 = 2;
pub const FLAG_LOCALE: u32 = 4;
pub const FLAG_MULTILINE: u32 = 8;
pub const FLAG_DOTALL: u32 = 16;
pub const FLAG_UNICODE: u32 = 32;
pub const FLAG_VERBOSE: u32 = 64;
pub const FLAG_DEBUG: u32 = 128;
pub const FLAG_ASCII: u32 = 256;
pub const TYPE_FLAGS: u32 = FLAG_ASCII | FLAG_LOCALE | FLAG_UNICODE;
const GLOBAL_FLAGS: u32 = FLAG_DEBUG | FLAG_TEMPLATE;

/// `sre`'s `MAXREPEAT`: the repetition count that means "without limit".
pub const MAX_REPEAT: u32 = u32::MAX;
const MAX_GROUPS: usize = 1_073_741_823;
/// Nesting beyond this would exhaust `CPython`'s recursion limit as well.
const MAX_NESTING: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// `re.error`, with the offset of the offending character when known.
    Pattern {
        message: String,
        position: Option<usize>,
    },
    /// `ValueError` for contradictory flags.
    Value(&'static str),
    /// `OverflowError` for a repetition count that does not fit.
    Overflow(&'static str),
    /// `RecursionError` for deeply nested groups.
    Recursion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Digit,
    NotDigit,
    Space,
    NotSpace,
    Word,
    NotWord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetItem {
    Literal(u32),
    Range(u32, u32),
    Category(Category),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Beginning,
    BeginningString,
    End,
    EndString,
    Boundary,
    NonBoundary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatKind {
    Greedy,
    Lazy,
    Possessive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Literal(u32),
    NotLiteral(u32),
    Any,
    In {
        negate: bool,
        items: Vec<SetItem>,
    },
    At(At),
    Branch(Vec<Vec<Self>>),
    Group {
        capture: Option<usize>,
        add_flags: u32,
        remove_flags: u32,
        body: Vec<Self>,
    },
    Atomic(Vec<Self>),
    Repeat {
        kind: RepeatKind,
        minimum: u32,
        maximum: u32,
        body: Vec<Self>,
    },
    Reference(usize),
    Conditional {
        group: usize,
        yes: Vec<Self>,
        no: Vec<Self>,
    },
    Look {
        behind: bool,
        negate: bool,
        body: Vec<Self>,
    },
}

/// A category and message for Python's `warnings.warn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub future: bool,
    pub message: String,
}

#[derive(Debug)]
pub struct Parsed {
    pub nodes: Vec<Node>,
    pub flags: u32,
    pub group_count: usize,
    pub names: Vec<(String, usize)>,
    pub widths: Vec<Option<(u64, u64)>>,
    pub warnings: Vec<Warning>,
}

/// One source character, or a backslash with the character it escapes. A lone
/// surrogate is no `char`: it looks like U+FFFD, and `code` has its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Token {
    first: char,
    escaped: Option<char>,
    code: u32,
}

fn shown(code: u32) -> char {
    char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
}

impl Token {
    const fn length(self) -> usize {
        if self.escaped.is_some() { 2 } else { 1 }
    }

    const fn is(self, character: char) -> bool {
        self.escaped.is_none() && self.first == character
    }

    fn text(self) -> String {
        std::iter::once(self.first).chain(self.escaped).collect()
    }
}

pub struct Tokenizer<'a> {
    characters: &'a [u32],
    is_text: bool,
    index: usize,
    next: Option<Token>,
}

impl<'a> Tokenizer<'a> {
    pub fn new(characters: &'a [u32], is_text: bool) -> Result<Self, Error> {
        let mut tokenizer = Self {
            characters,
            is_text,
            index: 0,
            next: None,
        };
        tokenizer.advance()?;
        Ok(tokenizer)
    }

    fn advance(&mut self) -> Result<(), Error> {
        let Some(&(mut code)) = self.characters.get(self.index) else {
            self.next = None;
            return Ok(());
        };
        let first = shown(code);
        self.index = self.index.saturating_add(1);
        let escaped = if first == '\\' {
            let Some(&character) = self.characters.get(self.index) else {
                return Err(Error::Pattern {
                    message: "bad escape (end of pattern)".to_owned(),
                    position: Some(self.characters.len().saturating_sub(1)),
                });
            };
            self.index = self.index.saturating_add(1);
            code = character;
            Some(shown(character))
        } else {
            None
        };
        self.next = Some(Token {
            first,
            escaped,
            code,
        });
        Ok(())
    }

    fn accept(&mut self, character: char) -> Result<bool, Error> {
        if self.next_is(character) {
            self.advance()?;
            return Ok(true);
        }
        Ok(false)
    }

    fn next_is(&self, character: char) -> bool {
        self.next.is_some_and(|token| token.is(character))
    }

    fn get(&mut self) -> Result<Option<Token>, Error> {
        let token = self.next;
        self.advance()?;
        Ok(token)
    }

    /// Take the next plain character when `accepts` allows it.
    fn get_if(&mut self, accepts: fn(char) -> bool) -> Result<Option<char>, Error> {
        match self.next {
            Some(Token {
                first,
                escaped: None,
                ..
            }) if accepts(first) => {
                self.advance()?;
                Ok(Some(first))
            }
            _ => Ok(None),
        }
    }

    fn get_while(
        &mut self,
        limit: usize,
        accepts: fn(char) -> bool,
        output: &mut String,
    ) -> Result<(), Error> {
        for _ in 0..limit {
            let Some(character) = self.get_if(accepts)? else {
                break;
            };
            output.push(character);
        }
        Ok(())
    }

    fn get_until(&mut self, terminator: char, name: &str) -> Result<String, Error> {
        let mut result = String::new();
        let mut length: usize = 0;
        loop {
            let Some(token) = self.get()? else {
                if length == 0 {
                    return Err(self.error(format!("missing {name}"), 0));
                }
                return Err(self.error(format!("missing {terminator}, unterminated name"), length));
            };
            if token.is(terminator) {
                if length == 0 {
                    return Err(self.error(format!("missing {name}"), 1));
                }
                return Ok(result);
            }
            result.push_str(&token.text());
            length = length.saturating_add(token.length());
        }
    }

    fn tell(&self) -> usize {
        self.index
            .saturating_sub(self.next.map_or(0, Token::length))
    }

    fn seek(&mut self, index: usize) -> Result<(), Error> {
        self.index = index;
        self.advance()
    }

    fn error(&self, message: String, offset: usize) -> Error {
        let message = if self.is_text {
            message
        } else {
            message
                .chars()
                .flat_map(|character| {
                    if character.is_ascii() {
                        character.to_string().chars().collect::<Vec<_>>()
                    } else {
                        format!("\\x{:02x}", u32::from(character)).chars().collect()
                    }
                })
                .collect()
        };
        Error::Pattern {
            message,
            position: Some(self.tell().saturating_sub(offset)),
        }
    }

    fn check_group_name(&self, name: &str, offset: usize) -> Result<(), Error> {
        let valid = is_identifier(name) && (self.is_text || name.is_ascii());
        if valid {
            return Ok(());
        }
        Err(self.error(
            format!(
                "bad character in group name {}",
                python_repr(name, !self.is_text)
            ),
            name.chars().count().saturating_add(offset),
        ))
    }
}

const fn is_octal(character: char) -> bool {
    character.is_digit(8)
}

const fn is_decimal(character: char) -> bool {
    character.is_ascii_digit()
}

const fn is_hexadecimal(character: char) -> bool {
    character.is_ascii_hexdigit()
}

const fn simple_escape(character: char) -> Option<u32> {
    Some(match character {
        'a' => 7,
        'b' => 8,
        'f' => 12,
        'n' => 10,
        'r' => 13,
        't' => 9,
        'v' => 11,
        '\\' => 92,
        _ => return None,
    })
}

const fn category(character: char) -> Option<Category> {
    Some(match character {
        'd' => Category::Digit,
        'D' => Category::NotDigit,
        's' => Category::Space,
        'S' => Category::NotSpace,
        'w' => Category::Word,
        'W' => Category::NotWord,
        _ => return None,
    })
}

const fn flag_value(character: char) -> Option<u32> {
    Some(match character {
        'i' => FLAG_IGNORECASE,
        'L' => FLAG_LOCALE,
        'm' => FLAG_MULTILINE,
        's' => FLAG_DOTALL,
        'x' => FLAG_VERBOSE,
        'a' => FLAG_ASCII,
        't' => FLAG_TEMPLATE,
        'u' => FLAG_UNICODE,
        _ => return None,
    })
}

/// The escapes shared by character classes and expressions: `\x`, `\u`, `\U`.
fn hexadecimal_escape(source: &mut Tokenizer<'_>, kind: char) -> Result<Option<u32>, Error> {
    let digits = match kind {
        'x' => 2,
        'u' if source.is_text => 4,
        'U' if source.is_text => 8,
        _ => return Ok(None),
    };
    let mut text = String::new();
    source.get_while(digits, is_hexadecimal, &mut text)?;
    let length = text.len().saturating_add(2);
    if text.len() != digits {
        return Err(source.error(format!("incomplete escape \\{kind}{text}"), length));
    }
    let value = u32::from_str_radix(&text, 16)
        .ok()
        .filter(|&value| value <= 0x0010_FFFF)
        .ok_or_else(|| source.error(format!("bad escape \\{kind}{text}"), length))?;
    Ok(Some(value))
}

fn named_escape(source: &mut Tokenizer<'_>) -> Result<u32, Error> {
    if !source.accept('{')? {
        return Err(source.error("missing {".to_owned(), 0));
    }
    let name = source.get_until('}', "character name")?;
    Err(source.error(
        format!("Kipferl does not support the named escape \\N{{{name}}} in patterns yet"),
        name.chars().count().saturating_add(4),
    ))
}

fn octal_value(source: &Tokenizer<'_>, digits: &str) -> Result<u32, Error> {
    let value = u32::from_str_radix(digits, 8).unwrap_or(u32::MAX);
    if value > 0o377 {
        return Err(source.error(
            format!("octal escape value \\{digits} outside of range 0-0o377"),
            digits.len().saturating_add(1),
        ));
    }
    Ok(value)
}

/// Read an escape in a class. `code` is the number of the escaped character.
fn class_escape(source: &mut Tokenizer<'_>, escaped: char, code: u32) -> Result<SetItem, Error> {
    if let Some(value) = simple_escape(escaped) {
        return Ok(SetItem::Literal(value));
    }
    if let Some(value) = category(escaped) {
        return Ok(SetItem::Category(value));
    }
    if let Some(value) = hexadecimal_escape(source, escaped)? {
        return Ok(SetItem::Literal(value));
    }
    if escaped == 'N' && source.is_text {
        return named_escape(source).map(SetItem::Literal);
    }
    if is_octal(escaped) {
        let mut digits = String::from(escaped);
        source.get_while(2, is_octal, &mut digits)?;
        return octal_value(source, &digits).map(SetItem::Literal);
    }
    if escaped.is_ascii_alphanumeric() {
        return Err(source.error(format!("bad escape \\{escaped}"), 2));
    }
    Ok(SetItem::Literal(code))
}

struct Parser<'a> {
    source: Tokenizer<'a>,
    flags: u32,
    names: Vec<(String, usize)>,
    widths: Vec<Option<(u64, u64)>>,
    look_behind_groups: Option<usize>,
    condition_positions: Vec<(usize, usize)>,
    warnings: Vec<Warning>,
}

/// Parse a pattern and combine its inline flags with `flags`.
pub fn parse(characters: &[u32], is_text: bool, flags: u32) -> Result<Parsed, Error> {
    let mut parser = Parser {
        source: Tokenizer::new(characters, is_text)?,
        flags,
        names: Vec::new(),
        widths: vec![None],
        look_behind_groups: None,
        condition_positions: Vec::new(),
        warnings: Vec::new(),
    };
    let nodes = parser.alternatives(flags & FLAG_VERBOSE != 0, 0)?;
    let flags = fix_flags(is_text, parser.flags)?;
    if parser.source.next.is_some() {
        return Err(parser.source.error("unbalanced parenthesis".to_owned(), 0));
    }
    for &(group, position) in &parser.condition_positions {
        if group >= parser.widths.len() {
            return Err(Error::Pattern {
                message: format!("invalid group reference {group}"),
                position: Some(position),
            });
        }
    }
    Ok(Parsed {
        nodes,
        flags,
        group_count: parser.widths.len().saturating_sub(1),
        names: parser.names,
        widths: parser.widths,
        warnings: parser.warnings,
    })
}

const fn fix_flags(is_text: bool, flags: u32) -> Result<u32, Error> {
    if is_text {
        if flags & FLAG_LOCALE != 0 {
            return Err(Error::Value("cannot use LOCALE flag with a str pattern"));
        }
        if flags & FLAG_ASCII == 0 {
            return Ok(flags | FLAG_UNICODE);
        }
        if flags & FLAG_UNICODE != 0 {
            return Err(Error::Value("ASCII and UNICODE flags are incompatible"));
        }
        return Ok(flags);
    }
    if flags & FLAG_UNICODE != 0 {
        return Err(Error::Value("cannot use UNICODE flag with a bytes pattern"));
    }
    if flags & FLAG_LOCALE != 0 && flags & FLAG_ASCII != 0 {
        return Err(Error::Value("ASCII and LOCALE flags are incompatible"));
    }
    Ok(flags)
}

/// The minimum and maximum number of characters a sequence can consume.
pub fn width(nodes: &[Node], groups: &[Option<(u64, u64)>]) -> (u64, u64) {
    let mut low: u64 = 0;
    let mut high: u64 = 0;
    for node in nodes {
        let (minimum, maximum) = match node {
            Node::Literal(_) | Node::NotLiteral(_) | Node::Any | Node::In { .. } => (1, 1),
            Node::At(_) | Node::Look { .. } => (0, 0),
            Node::Branch(branches) => branches
                .iter()
                .map(|branch| width(branch, groups))
                .reduce(|left, right| (left.0.min(right.0), left.1.max(right.1)))
                .unwrap_or((0, 0)),
            Node::Group { body, .. } | Node::Atomic(body) => width(body, groups),
            Node::Repeat {
                minimum,
                maximum,
                body,
                ..
            } => {
                let (low, high) = width(body, groups);
                (
                    low.saturating_mul(u64::from(*minimum)),
                    if *maximum == MAX_REPEAT && high != 0 {
                        u64::MAX
                    } else {
                        high.saturating_mul(u64::from(*maximum))
                    },
                )
            }
            Node::Reference(group) => groups.get(*group).copied().flatten().unwrap_or((0, 0)),
            Node::Conditional { yes, no, .. } => {
                let (yes_low, yes_high) = width(yes, groups);
                let (no_low, no_high) = width(no, groups);
                (yes_low.min(no_low), yes_high.max(no_high))
            }
        };
        low = low.saturating_add(minimum);
        high = high.saturating_add(maximum);
    }
    (low, high)
}

impl Parser<'_> {
    fn error<T>(&self, message: impl Into<String>, offset: usize) -> Result<T, Error> {
        Err(self.source.error(message.into(), offset))
    }

    fn warn(&mut self, message: String) {
        self.warnings.push(Warning {
            future: true,
            message,
        });
    }

    fn since(&self, start: usize) -> usize {
        self.source.tell().saturating_sub(start)
    }

    fn alternatives(&mut self, mut verbose: bool, nesting: usize) -> Result<Vec<Node>, Error> {
        if nesting > MAX_NESTING {
            return Err(Error::Recursion);
        }
        let mut branches = Vec::new();
        loop {
            let first = nesting == 0 && branches.is_empty();
            branches.push(self.sequence(verbose, nesting.saturating_add(1), first)?);
            if !self.source.accept('|')? {
                break;
            }
            if nesting == 0 {
                verbose = self.flags & FLAG_VERBOSE != 0;
            }
        }
        if branches.len() == 1 {
            return Ok(branches.pop().unwrap_or_default());
        }
        Ok(vec![Node::Branch(branches)])
    }

    fn sequence(
        &mut self,
        mut verbose: bool,
        nesting: usize,
        first: bool,
    ) -> Result<Vec<Node>, Error> {
        let mut nodes: Vec<Node> = Vec::new();
        while let Some(token) = self.source.next {
            if token.is('|') || token.is(')') {
                break;
            }
            self.source.advance()?;
            if let Some(escaped) = token.escaped {
                nodes.push(self.escape(escaped, token.code)?);
                continue;
            }
            let this = token.first;
            if verbose {
                if matches!(this, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c') {
                    continue;
                }
                if this == '#' {
                    while let Some(token) = self.source.get()? {
                        if token.is('\n') {
                            break;
                        }
                    }
                    continue;
                }
            }
            match this {
                '[' => nodes.push(self.character_set()?),
                '*' | '+' | '?' | '{' => self.repeat(this, &mut nodes)?,
                '.' => nodes.push(Node::Any),
                '^' => nodes.push(Node::At(At::Beginning)),
                '$' => nodes.push(Node::At(At::End)),
                '(' => {
                    if let Some(node) =
                        self.group(&mut verbose, nesting, first && nodes.is_empty())?
                    {
                        nodes.push(node);
                    }
                }
                _ => nodes.push(Node::Literal(token.code)),
            }
        }
        Ok(nodes)
    }

    fn escape(&mut self, escaped: char, code: u32) -> Result<Node, Error> {
        match escaped {
            'A' => return Ok(Node::At(At::BeginningString)),
            'b' => return Ok(Node::At(At::Boundary)),
            'B' => return Ok(Node::At(At::NonBoundary)),
            'Z' => return Ok(Node::At(At::EndString)),
            _ => {}
        }
        if let Some(value) = category(escaped) {
            return Ok(Node::In {
                negate: false,
                items: vec![SetItem::Category(value)],
            });
        }
        if let Some(value) = simple_escape(escaped) {
            return Ok(Node::Literal(value));
        }
        if let Some(value) = hexadecimal_escape(&mut self.source, escaped)? {
            return Ok(Node::Literal(value));
        }
        if escaped == 'N' && self.source.is_text {
            return named_escape(&mut self.source).map(Node::Literal);
        }
        if escaped == '0' {
            let mut digits = String::from(escaped);
            self.source.get_while(2, is_octal, &mut digits)?;
            return octal_value(&self.source, &digits).map(Node::Literal);
        }
        if is_decimal(escaped) {
            return self.numeric_escape(escaped);
        }
        if escaped.is_ascii_alphabetic() {
            return self.error(format!("bad escape \\{escaped}"), 2);
        }
        Ok(Node::Literal(code))
    }

    /// Three octal digits are a character; anything else is a group reference.
    fn numeric_escape(&mut self, escaped: char) -> Result<Node, Error> {
        let mut digits = String::from(escaped);
        if let Some(second) = self.source.get_if(is_decimal)? {
            digits.push(second);
            if is_octal(escaped)
                && is_octal(second)
                && let Some(third) = self.source.get_if(is_octal)?
            {
                digits.push(third);
                return octal_value(&self.source, &digits).map(Node::Literal);
            }
        }
        let group = digits.parse::<usize>().unwrap_or(usize::MAX);
        if group >= self.widths.len() {
            return self.error(format!("invalid group reference {group}"), digits.len());
        }
        self.reference(group, digits.len().saturating_add(1))
    }

    fn reference(&self, group: usize, offset: usize) -> Result<Node, Error> {
        if !self.is_closed(group) {
            return self.error("cannot refer to an open group", offset);
        }
        self.check_look_behind(group)?;
        Ok(Node::Reference(group))
    }

    fn is_closed(&self, group: usize) -> bool {
        self.widths.get(group).is_some_and(Option::is_some)
    }

    fn check_look_behind(&self, group: usize) -> Result<(), Error> {
        let Some(limit) = self.look_behind_groups else {
            return Ok(());
        };
        if !self.is_closed(group) {
            return self.error("cannot refer to an open group", 0);
        }
        if group >= limit {
            return self.error(
                "cannot refer to group defined in the same lookbehind subpattern",
                0,
            );
        }
        Ok(())
    }

    fn character_set(&mut self) -> Result<Node, Error> {
        let here = self.source.tell().saturating_sub(1);
        if self.source.next_is('[') {
            self.warn(format!(
                "Possible nested set at position {}",
                self.source.tell()
            ));
        }
        let negate = self.source.accept('^')?;
        let mut items: Vec<SetItem> = Vec::new();
        loop {
            let Some(this) = self.source.get()? else {
                return self.error("unterminated character set", self.since(here));
            };
            if this.is(']') && !items.is_empty() {
                break;
            }
            let low = if let Some(escaped) = this.escaped {
                class_escape(&mut self.source, escaped, this.code)?
            } else {
                if !items.is_empty()
                    && matches!(this.first, '-' | '&' | '~' | '|')
                    && self.source.next == Some(this)
                {
                    let operation = match this.first {
                        '-' => "difference",
                        '&' => "intersection",
                        '~' => "symmetric difference",
                        _ => "union",
                    };
                    self.warn(format!(
                        "Possible set {operation} at position {}",
                        self.source.tell().saturating_sub(1)
                    ));
                }
                SetItem::Literal(this.code)
            };
            if !self.source.accept('-')? {
                items.push(low);
                continue;
            }
            let Some(that) = self.source.get()? else {
                return self.error("unterminated character set", self.since(here));
            };
            if that.is(']') {
                items.push(low);
                items.push(SetItem::Literal(u32::from('-')));
                break;
            }
            let high = if let Some(escaped) = that.escaped {
                class_escape(&mut self.source, escaped, that.code)?
            } else {
                if that.is('-') {
                    self.warn(format!(
                        "Possible set difference at position {}",
                        self.source.tell().saturating_sub(2)
                    ));
                }
                SetItem::Literal(that.code)
            };
            match (low, high) {
                (SetItem::Literal(low), SetItem::Literal(high)) if low <= high => {
                    items.push(SetItem::Range(low, high));
                }
                _ => {
                    return self.error(
                        format!("bad character range {}-{}", this.text(), that.text()),
                        this.length()
                            .saturating_add(1)
                            .saturating_add(that.length()),
                    );
                }
            }
        }
        if let [first @ SetItem::Literal(value), rest @ ..] = items.as_slice()
            && rest.iter().all(|item| item == first)
        {
            return Ok(if negate {
                Node::NotLiteral(*value)
            } else {
                Node::Literal(*value)
            });
        }
        Ok(Node::In { negate, items })
    }

    /// Read `{m,n}` after its brace. `None` means the brace is a literal.
    fn repeat_bounds(&mut self, here: usize) -> Result<Option<(u32, u32)>, Error> {
        if self.source.next_is('}') {
            return Ok(None);
        }
        let mut low = String::new();
        self.source.get_while(usize::MAX, is_decimal, &mut low)?;
        let mut high = String::new();
        if self.source.accept(',')? {
            self.source.get_while(usize::MAX, is_decimal, &mut high)?;
        } else {
            high.clone_from(&low);
        }
        if !self.source.accept('}')? {
            self.source.seek(here)?;
            return Ok(None);
        }
        let bound = |digits: &str| {
            digits
                .parse::<u32>()
                .ok()
                .filter(|&value| value < MAX_REPEAT)
                .ok_or(Error::Overflow("the repetition number is too large"))
        };
        let minimum = if low.is_empty() { 0 } else { bound(&low)? };
        let maximum = if high.is_empty() {
            MAX_REPEAT
        } else {
            bound(&high)?
        };
        if maximum < minimum {
            return self.error("min repeat greater than max repeat", self.since(here));
        }
        Ok(Some((minimum, maximum)))
    }

    fn repeat(&mut self, this: char, nodes: &mut Vec<Node>) -> Result<(), Error> {
        let here = self.source.tell();
        let (minimum, maximum) = match this {
            '?' => (0, 1),
            '*' => (0, MAX_REPEAT),
            '+' => (1, MAX_REPEAT),
            _ => {
                let Some(bounds) = self.repeat_bounds(here)? else {
                    nodes.push(Node::Literal(u32::from(this)));
                    return Ok(());
                };
                bounds
            }
        };
        let offset = self.since(here).saturating_add(1);
        let item = match nodes.last() {
            None | Some(Node::At(_)) => return self.error("nothing to repeat", offset),
            Some(Node::Repeat { .. }) => return self.error("multiple repeat", offset),
            Some(_) => nodes.pop(),
        };
        let kind = if self.source.accept('?')? {
            RepeatKind::Lazy
        } else if self.source.accept('+')? {
            RepeatKind::Possessive
        } else {
            RepeatKind::Greedy
        };
        nodes.push(Node::Repeat {
            kind,
            minimum,
            maximum,
            body: item.into_iter().collect(),
        });
        Ok(())
    }

    fn close(&mut self, start: usize) -> Result<(), Error> {
        if self.source.accept(')')? {
            return Ok(());
        }
        self.error("missing ), unterminated subpattern", self.since(start))
    }

    /// Parse the text after `(`. Comments and global flags produce no node.
    fn group(
        &mut self,
        verbose: &mut bool,
        nesting: usize,
        at_start: bool,
    ) -> Result<Option<Node>, Error> {
        let start = self.source.tell().saturating_sub(1);
        let mut name = None;
        let mut capture = true;
        let mut atomic = false;
        let mut add_flags = 0;
        let mut remove_flags = 0;
        if self.source.accept('?')? {
            let Some(token) = self.source.get()? else {
                return self.error("unexpected end of pattern", 0);
            };
            match token.first {
                _ if token.escaped.is_some() => {
                    return self.unknown_extension("?", token);
                }
                'P' => {
                    if self.source.accept('<')? {
                        let text = self.source.get_until('>', "group name")?;
                        self.source.check_group_name(&text, 1)?;
                        name = Some(text);
                    } else if self.source.accept('=')? {
                        return self.named_reference().map(Some);
                    } else {
                        let Some(token) = self.source.get()? else {
                            return self.error("unexpected end of pattern", 0);
                        };
                        return self.unknown_extension("?P", token);
                    }
                }
                ':' => capture = false,
                '#' => {
                    loop {
                        if self.source.next.is_none() {
                            return self
                                .error("missing ), unterminated comment", self.since(start));
                        }
                        if self.source.get()?.is_some_and(|token| token.is(')')) {
                            break;
                        }
                    }
                    return Ok(None);
                }
                '=' | '!' | '<' => {
                    return self
                        .look_around(token.first, start, *verbose, nesting)
                        .map(Some);
                }
                '(' => return self.conditional(start, *verbose, nesting).map(Some),
                '>' => {
                    capture = false;
                    atomic = true;
                }
                character if character == '-' || flag_value(character).is_some() => {
                    let Some(flags) = self.inline_flags(character)? else {
                        if !at_start {
                            return self.error(
                                "global flags not at the start of the expression",
                                self.since(start),
                            );
                        }
                        *verbose = self.flags & FLAG_VERBOSE != 0;
                        return Ok(None);
                    };
                    (add_flags, remove_flags) = flags;
                    capture = false;
                }
                _ => return self.unknown_extension("?", token),
            }
        }
        let capture = if capture {
            Some(self.open_group(name)?)
        } else {
            None
        };
        let verbose =
            (*verbose || add_flags & FLAG_VERBOSE != 0) && remove_flags & FLAG_VERBOSE == 0;
        let body = self.alternatives(verbose, nesting.saturating_add(1))?;
        self.close(start)?;
        if let Some(group) = capture {
            let measured = width(&body, &self.widths);
            if let Some(slot) = self.widths.get_mut(group) {
                *slot = Some(measured);
            }
        }
        Ok(Some(if atomic {
            Node::Atomic(body)
        } else {
            Node::Group {
                capture,
                add_flags,
                remove_flags,
                body,
            }
        }))
    }

    fn unknown_extension<T>(&self, prefix: &str, token: Token) -> Result<T, Error> {
        self.error(
            format!("unknown extension {prefix}{}", token.text()),
            token.length().saturating_add(prefix.len()),
        )
    }

    fn open_group(&mut self, name: Option<String>) -> Result<usize, Error> {
        let group = self.widths.len();
        self.widths.push(None);
        if let Some(name) = name {
            if let Some((_, existing)) = self.names.iter().find(|(known, _)| *known == name) {
                return self.error(
                    format!(
                        "redefinition of group name {} as group {group}; was group {existing}",
                        python_repr(&name, false)
                    ),
                    name.chars().count().saturating_add(1),
                );
            }
            self.names.push((name, group));
        }
        Ok(group)
    }

    fn group_named(&self, name: &str) -> Result<usize, Error> {
        self.names
            .iter()
            .find_map(|(known, group)| (known == name).then_some(*group))
            .ok_or_else(|| {
                self.source.error(
                    format!("unknown group name {}", python_repr(name, false)),
                    name.chars().count().saturating_add(1),
                )
            })
    }

    fn named_reference(&mut self) -> Result<Node, Error> {
        let name = self.source.get_until(')', "group name")?;
        self.source.check_group_name(&name, 1)?;
        let group = self.group_named(&name)?;
        self.reference(group, name.chars().count().saturating_add(1))
    }

    fn look_around(
        &mut self,
        kind: char,
        start: usize,
        verbose: bool,
        nesting: usize,
    ) -> Result<Node, Error> {
        let behind = kind == '<';
        let mut kind = kind;
        let outer = self.look_behind_groups;
        if behind {
            let Some(token) = self.source.get()? else {
                return self.error("unexpected end of pattern", 0);
            };
            if !token.is('=') && !token.is('!') {
                return self.unknown_extension("?<", token);
            }
            kind = token.first;
            self.look_behind_groups = Some(outer.unwrap_or(self.widths.len()));
        }
        let body = self.alternatives(verbose, nesting.saturating_add(1))?;
        self.look_behind_groups = outer;
        self.close(start)?;
        Ok(Node::Look {
            behind,
            negate: kind == '!',
            body,
        })
    }

    fn conditional(&mut self, start: usize, verbose: bool, nesting: usize) -> Result<Node, Error> {
        if nesting > MAX_NESTING {
            return Err(Error::Recursion);
        }
        let name = self.source.get_until(')', "group name")?;
        let length = name.chars().count();
        let group = if name.chars().all(is_decimal) {
            let group = name.parse::<usize>().unwrap_or(usize::MAX);
            if group == 0 {
                return self.error("bad group number", length.saturating_add(1));
            }
            if group >= MAX_GROUPS {
                return self.error(
                    format!("invalid group reference {name}"),
                    length.saturating_add(1),
                );
            }
            if !self
                .condition_positions
                .iter()
                .any(|entry| entry.0 == group)
            {
                let position = self.since(length).saturating_sub(1);
                self.condition_positions.push((group, position));
            }
            group
        } else {
            self.source.check_group_name(&name, 1)?;
            self.group_named(&name)?
        };
        self.check_look_behind(group)?;
        let yes = self.sequence(verbose, nesting.saturating_add(1), false)?;
        let mut no = Vec::new();
        if self.source.accept('|')? {
            no = self.sequence(verbose, nesting.saturating_add(1), false)?;
            if self.source.next_is('|') {
                return self.error("conditional backref with more than two branches", 0);
            }
        }
        self.close(start)?;
        Ok(Node::Conditional { group, yes, no })
    }

    /// Parse inline flags. `None` means they applied to the whole pattern.
    fn inline_flags(&mut self, first: char) -> Result<Option<(u32, u32)>, Error> {
        let mut add_flags = 0;
        let mut remove_flags = 0;
        let mut current = first;
        if current != '-' {
            loop {
                let flag = flag_value(current).unwrap_or(0);
                if self.source.is_text && current == 'L' {
                    return self.error(
                        "bad inline flags: cannot use 'L' flag with a str pattern",
                        0,
                    );
                }
                if !self.source.is_text && current == 'u' {
                    return self.error(
                        "bad inline flags: cannot use 'u' flag with a bytes pattern",
                        0,
                    );
                }
                add_flags |= flag;
                if flag & TYPE_FLAGS != 0 && add_flags & TYPE_FLAGS != flag {
                    return self.error(
                        "bad inline flags: flags 'a', 'u' and 'L' are incompatible",
                        0,
                    );
                }
                let Some(token) = self.source.get()? else {
                    return self.error("missing -, : or )", 0);
                };
                if token.is(')') || token.is('-') || token.is(':') {
                    current = token.first;
                    break;
                }
                current = self.next_flag(token, "missing -, : or )")?;
            }
        }
        if current == ')' {
            self.flags |= add_flags;
            return Ok(None);
        }
        if add_flags & GLOBAL_FLAGS != 0 {
            return self.error("bad inline flags: cannot turn on global flag", 1);
        }
        if current == '-' {
            let Some(token) = self.source.get()? else {
                return self.error("missing flag", 0);
            };
            current = self.next_flag(token, "missing flag")?;
            loop {
                let flag = flag_value(current).unwrap_or(0);
                if flag & TYPE_FLAGS != 0 {
                    return self.error(
                        "bad inline flags: cannot turn off flags 'a', 'u' and 'L'",
                        0,
                    );
                }
                remove_flags |= flag;
                let Some(token) = self.source.get()? else {
                    return self.error("missing :", 0);
                };
                if token.is(':') {
                    break;
                }
                current = self.next_flag(token, "missing :")?;
            }
        }
        if remove_flags & GLOBAL_FLAGS != 0 {
            return self.error("bad inline flags: cannot turn off global flag", 1);
        }
        if add_flags & remove_flags != 0 {
            return self.error("bad inline flags: flag turned on and off", 1);
        }
        Ok(Some((add_flags, remove_flags)))
    }

    fn next_flag(&self, token: Token, missing: &str) -> Result<char, Error> {
        if token.escaped.is_none() {
            if flag_value(token.first).is_some() {
                return Ok(token.first);
            }
            if token.first.is_alphabetic() {
                return self.error("unknown flag", token.length());
            }
        }
        self.error(missing, token.length())
    }
}

/// Append a character in the encoding of Python's own text or bytes.
fn push_character(output: &mut Vec<u8>, code: u32, is_text: bool) {
    if is_text {
        encode(code, output);
    } else {
        output.extend(u8::try_from(code));
    }
}

/// One piece of a replacement template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplatePart {
    /// Encoded text, or bytes for a bytes pattern.
    Literal(Vec<u8>),
    Group(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    Pattern(Error),
    /// `IndexError` for a name the pattern does not define.
    UnknownName(String),
}

impl From<Error> for TemplateError {
    fn from(error: Error) -> Self {
        Self::Pattern(error)
    }
}

/// Parse a replacement string, as `re._parser.parse_template` does.
pub fn parse_template(
    characters: &[u32],
    is_text: bool,
    group_count: usize,
    names: &[(String, usize)],
) -> Result<Vec<TemplatePart>, TemplateError> {
    let mut source = Tokenizer::new(characters, is_text)?;
    let mut parts = Vec::new();
    let mut literal = Vec::new();
    while let Some(token) = source.get()? {
        let Some(escaped) = token.escaped else {
            push_character(&mut literal, token.code, is_text);
            continue;
        };
        let (group, offset) = if escaped == 'g' {
            if !source.accept('<')? {
                return Err(source.error("missing <".to_owned(), 0).into());
            }
            let name = source.get_until('>', "group name")?;
            let offset = name.chars().count().saturating_add(1);
            if name.chars().all(is_decimal) {
                let group = name.parse::<usize>().unwrap_or(usize::MAX);
                if group >= MAX_GROUPS {
                    return Err(source
                        .error(format!("invalid group reference {name}"), offset)
                        .into());
                }
                (group, offset)
            } else {
                source.check_group_name(&name, 1)?;
                let Some(group) = names
                    .iter()
                    .find_map(|(known, group)| (*known == name).then_some(*group))
                else {
                    return Err(TemplateError::UnknownName(format!(
                        "unknown group name {}",
                        python_repr(&name, false)
                    )));
                };
                (group, offset)
            }
        } else if escaped == '0' {
            let mut digits = String::from(escaped);
            source.get_while(2, is_octal, &mut digits)?;
            let value = u32::from_str_radix(&digits, 8).unwrap_or(0) & 0xff;
            push_character(&mut literal, value, is_text);
            continue;
        } else if is_decimal(escaped) {
            let mut digits = String::from(escaped);
            if let Some(second) = source.get_if(is_decimal)? {
                digits.push(second);
                if is_octal(escaped)
                    && is_octal(second)
                    && let Some(third) = source.get_if(is_octal)?
                {
                    digits.push(third);
                    let value = octal_value(&source, &digits)?;
                    push_character(&mut literal, value, is_text);
                    continue;
                }
            }
            (digits.parse().unwrap_or(usize::MAX), digits.len())
        } else if let Some(value) = simple_escape(escaped) {
            push_character(&mut literal, value, is_text);
            continue;
        } else if escaped.is_ascii_alphabetic() {
            return Err(source.error(format!("bad escape \\{escaped}"), 2).into());
        } else {
            literal.push(b'\\');
            push_character(&mut literal, token.code, is_text);
            continue;
        };
        if group > group_count {
            return Err(source
                .error(format!("invalid group reference {group}"), offset)
                .into());
        }
        if !literal.is_empty() {
            parts.push(TemplatePart::Literal(std::mem::take(&mut literal)));
        }
        parts.push(TemplatePart::Group(group));
    }
    if !literal.is_empty() {
        parts.push(TemplatePart::Literal(literal));
    }
    Ok(parts)
}
