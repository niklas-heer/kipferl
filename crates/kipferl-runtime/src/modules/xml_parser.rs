//! A parser for XML 1.0 with namespaces, which reports events. It follows
//! Expat, the parser of `CPython`: the errors have the same codes and places,
//! and data can arrive in parts. It never opens a file or a connection.
//! External entities stay unread, and entities that grow the data more than a
//! hundred times are refused.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::rc::Rc;

use super::xml_scan::{self, Attribute, Kind, Scan, Stop, Token, byte, next};

const XML_NAMESPACE: &[u8] = b"http://www.w3.org/XML/1998/namespace";
const XMLNS_NAMESPACE: &[u8] = b"http://www.w3.org/2000/xmlns/";

/// The limits of Expat for entities: the size of all data, and how many times
/// it can be larger than the document.
const FREE_EXPANSION: u64 = 8 * 1024 * 1024;
const EXPANSION_FACTOR: u64 = 100;

/// Events that a caller can ask for. Elements and text always come.
pub const COMMENTS: i64 = 1;
pub const INSTRUCTIONS: i64 = 2;
pub const NAMESPACES: i64 = 4;
pub const DOCTYPES: i64 = 8;
/// Report text in the pieces that Expat reports, not joined.
pub const PIECES: i64 = 16;

pub enum Event {
    Start(Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>),
    End(Vec<u8>),
    Data(Vec<u8>),
    Comment(Vec<u8>),
    Instruction(Vec<u8>, Vec<u8>),
    StartNamespace(Vec<u8>, Vec<u8>),
    EndNamespace(Vec<u8>),
    /// The name, the public and the system identifier.
    Doctype(Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>),
    /// An entity without a value in the document, with its line and column.
    Entity(Vec<u8>, usize, usize),
}

pub struct Failure {
    pub code: u8,
    pub line: usize,
    pub column: usize,
}

/// An error of Expat, at an index of the data.
struct Fault {
    code: u8,
    at: usize,
}

const fn fault<T>(code: u8, at: usize) -> Result<T, Fault> {
    Err(Fault { code, at })
}

enum Flow {
    Next(usize),
    /// More data has to come first.
    Wait,
    /// Read the text of an entity, and go on behind the reference.
    Enter(Vec<u8>, Rc<[u8]>, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Start,
    Prolog,
    /// Between `[` and `]` of the document type
    Subset,
    AfterSubset,
    Content,
    /// Inside `<![CDATA[`
    Section,
    Epilog,
    Finished,
}

struct Tag {
    /// As the document writes it.
    name: Vec<u8>,
    full: Vec<u8>,
    /// How many namespaces were bound outside.
    bindings: usize,
}

/// An entity whose text is being read.
struct Frame {
    name: Vec<u8>,
    text: Rc<[u8]>,
    at: usize,
    level: usize,
}

struct Entity {
    text: Option<Rc<[u8]>>,
    is_binary: bool,
    is_open: bool,
}

struct AttributeDefault {
    name: Vec<u8>,
    value: Option<Vec<u8>>,
    is_text: bool,
}

#[derive(Default)]
struct Definitions {
    entities: HashMap<Vec<u8>, Entity>,
    attributes: HashMap<Vec<u8>, Vec<AttributeDefault>>,
    /// There was a document type.
    is_known: bool,
    /// Parts of the definitions may be elsewhere, so unknown names are no error.
    is_incomplete: bool,
    /// A parameter entity was not read, so the definitions after it do not count.
    is_skipped: bool,
}

/// Why a document type cannot be read, with the place for an incomplete token.
enum Trouble {
    Fault(Fault),
    Stop(Stop, usize),
}

/// Reads the tokens of a document type and leaves out the spaces.
struct Declarations<'a> {
    text: &'a [u8],
    at: usize,
    more: bool,
}

impl<'a> Declarations<'a> {
    fn token(&mut self) -> Result<Token, Trouble> {
        loop {
            let token = xml_scan::prolog_token(self.text, self.at)
                .map_err(|stop| Trouble::Stop(stop, self.at))?;
            self.at = token.end;
            if token.kind != Kind::Space {
                return Ok(token);
            }
        }
    }

    fn slice(&self, token: &Token) -> &'a [u8] {
        inside(self.text, token.start, 0, token.end, 0)
    }

    const fn syntax(&self, token: &Token) -> Trouble {
        if self.more && token.end >= self.text.len() && token.kind.is_open() {
            return Trouble::Stop(Stop::Partial, self.text.len());
        }
        Trouble::Fault(unexpected(token))
    }

    fn expect(&self, token: &Token, kind: Kind) -> Result<(), Trouble> {
        if token.kind == kind {
            Ok(())
        } else {
            Err(self.syntax(token))
        }
    }

    fn name(&mut self) -> Result<&'a [u8], Trouble> {
        let token = self.token()?;
        self.expect(&token, Kind::Name)?;
        Ok(self.slice(&token))
    }

    fn literal(&mut self) -> Result<Vec<u8>, Trouble> {
        let token = self.token()?;
        self.expect(&token, Kind::Literal)?;
        Ok(inside(self.text, token.start, 1, token.end, 1).to_vec())
    }

    /// The public and the system identifier. A notation needs only one.
    fn identifiers(&mut self, token: &Token, is_notation: bool) -> Identifiers {
        match self.slice(token) {
            b"SYSTEM" => Ok((None, Some(self.literal()?))),
            b"PUBLIC" => {
                let public = self.literal()?;
                if let Some(place) = public.iter().position(|byte| !xml_scan::is_public(*byte)) {
                    let end = self.at.saturating_sub(1).saturating_sub(public.len());
                    return Err(Trouble::Fault(Fault {
                        code: 32,
                        at: end.saturating_add(place),
                    }));
                }
                let words: Vec<&[u8]> = public
                    .split(|byte| matches!(byte, b' ' | b'\r' | b'\n'))
                    .filter(|word| !word.is_empty())
                    .collect();
                let public = Some(words.join(&b' '));
                if is_notation {
                    return Ok((public, None));
                }
                Ok((public, Some(self.literal()?)))
            }
            _ => Err(self.syntax(token)),
        }
    }

    /// The declared content of an element.
    fn content_model(&mut self) -> Result<(), Trouble> {
        let token = self.token()?;
        if token.kind == Kind::Name && matches!(self.slice(&token), b"EMPTY" | b"ANY") {
            return Ok(());
        }
        self.expect(&token, Kind::OpenGroup)?;
        // The connectors of the open groups
        let mut groups = vec![None];
        let mut token = self.token()?;
        if token.kind == Kind::Pound && self.slice(&token) == b"#PCDATA" {
            token = self.token()?;
            let is_only = token.kind == Kind::CloseGroup;
            while token.kind == Kind::Bar {
                self.name()?;
                token = self.token()?;
            }
            self.expect(&token, Kind::CloseGroup)?;
            return match self.slice(&token) {
                b")*" => Ok(()),
                b")" if is_only => Ok(()),
                _ => Err(self.syntax(&token)),
            };
        }
        while !groups.is_empty() {
            match token.kind {
                Kind::OpenGroup => {
                    groups.push(None);
                    token = self.token()?;
                    continue;
                }
                Kind::Name | Kind::Repeated => {}
                _ => return Err(self.syntax(&token)),
            }
            loop {
                token = self.token()?;
                if token.kind != Kind::CloseGroup {
                    break;
                }
                groups.pop();
                if groups.is_empty() {
                    return Ok(());
                }
            }
            if let Some(connector) = groups.last_mut()
                && matches!(token.kind, Kind::Bar | Kind::Comma)
                && connector.is_none_or(|known| known == token.kind)
            {
                *connector = Some(token.kind);
            } else {
                return Err(self.syntax(&token));
            }
            token = self.token()?;
        }
        Ok(())
    }

    /// The values of an attribute type, from `(` to `)`.
    fn choices(&mut self, token: &Token) -> Result<(), Trouble> {
        self.expect(token, Kind::OpenGroup)?;
        loop {
            let word = self.token()?;
            if !matches!(word.kind, Kind::Name | Kind::Word) {
                return Err(self.syntax(&word));
            }
            let token = self.token()?;
            if token.kind == Kind::CloseGroup {
                return Ok(());
            }
            self.expect(&token, Kind::Bar)?;
        }
    }
}

type Identifiers = Result<(Option<Vec<u8>>, Option<Vec<u8>>), Trouble>;

pub enum Encoding {
    Unknown,
    Utf8,
    Utf16 { is_big: bool },
    Table(Box<[Option<char>]>),
}

pub struct Parser {
    wants: i64,
    encoding: Encoding,
    /// The program chose the encoding, so the one in the document does not count.
    is_forced: bool,
    /// Bytes that are not UTF-8 yet.
    raw: Vec<u8>,
    data: Vec<u8>,
    at: usize,
    stage: Stage,
    is_standalone: bool,
    tags: Vec<Tag>,
    bindings: Vec<(Vec<u8>, Vec<u8>)>,
    frames: Vec<Frame>,
    /// Where the outermost entity was named.
    origin: usize,
    definitions: Definitions,
    /// The place of `counted` in the document.
    line: usize,
    column: usize,
    counted: usize,
    previous: u8,
    /// The size of a token that was incomplete at the last try.
    incomplete: usize,
    /// The byte order mark came with this data.
    has_mark: bool,
    /// Where that token starts
    partial: usize,
    read: u64,
    expanded: u64,
    events: Vec<Event>,
    failure: Option<Failure>,
}

impl Parser {
    pub fn new(wants: i64) -> Self {
        Self {
            wants,
            encoding: Encoding::Unknown,
            is_forced: false,
            raw: Vec::new(),
            data: Vec::new(),
            at: 0,
            stage: Stage::Start,
            is_standalone: false,
            tags: Vec::new(),
            bindings: Vec::new(),
            frames: Vec::new(),
            origin: 0,
            definitions: Definitions::default(),
            line: 1,
            column: 0,
            counted: 0,
            previous: 0,
            incomplete: 0,
            partial: 0,
            has_mark: false,
            read: 0,
            expanded: 0,
            events: Vec::new(),
            failure: None,
        }
    }

    pub const fn set_wants(&mut self, wants: i64) {
        self.wants |= wants;
    }

    pub const fn has_encoding(&self) -> bool {
        !matches!(self.encoding, Encoding::Unknown)
    }

    pub const fn set_forced(&mut self, is_forced: bool) {
        self.is_forced = is_forced;
    }

    /// `has_mark` is true for a document with a byte order mark, which counts
    /// as a column.
    pub fn set_encoding(&mut self, encoding: Encoding, has_mark: bool) {
        self.column = usize::from(has_mark);
        self.has_mark = has_mark;
        self.encoding = encoding;
    }

    pub fn events(&mut self) -> Vec<Event> {
        mem::take(&mut self.events)
    }

    pub const fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Read the next part of the document. The first error stays. With
    /// `is_patient`, an incomplete token waits until the data has doubled, so
    /// that many small parts do not read a long token again and again.
    pub fn parse(&mut self, data: &[u8], is_final: bool, is_patient: bool) {
        if self.failure.is_some() {
            return;
        }
        if self.stage == Stage::Finished {
            self.fail(36, self.at);
            return;
        }
        self.read = self.read.saturating_add(xml_scan::size(data));
        self.raw.extend_from_slice(data);
        self.decode(is_final);
        let undecoded = if self.has_encoding() {
            0
        } else {
            self.raw.len()
        };
        let left = self
            .data
            .len()
            .saturating_sub(self.partial)
            .saturating_add(undecoded);
        if !is_final && is_patient && left < self.incomplete.saturating_mul(2) {
            return;
        }
        let text = mem::take(&mut self.data);
        let before = mem::take(&mut self.partial);
        let result = self.run(&text, !is_final);
        self.data = text;
        match result {
            Ok(()) => {
                self.partial = self.partial.max(self.at);
                self.incomplete = if self.partial == before && !mem::take(&mut self.has_mark) {
                    left
                } else {
                    0
                };
                self.locate(self.at);
                self.data.drain(..self.at);
                self.partial = self.partial.saturating_sub(self.at);
                self.at = 0;
                self.counted = 0;
                if is_final {
                    self.stage = Stage::Finished;
                }
            }
            Err(fault) => self.fail(fault.code, fault.at),
        }
    }

    /// End with an error at the current place, for an encoding.
    pub fn fail(&mut self, code: u8, at: usize) {
        let (line, column) = self.locate(at);
        self.failure = Some(Failure { code, line, column });
    }

    /// Count lines and columns up to an index, which never goes back.
    fn locate(&mut self, at: usize) -> (usize, usize) {
        let text = mem::take(&mut self.data);
        let place = self.locate_in(&text, at);
        self.data = text;
        place
    }

    fn locate_in(&mut self, text: &[u8], at: usize) -> (usize, usize) {
        for byte in text.get(self.counted..at).unwrap_or(&[]) {
            let previous = mem::replace(&mut self.previous, *byte);
            match byte {
                b'\n' if previous == b'\r' => {}
                b'\n' | b'\r' => {
                    self.line = self.line.saturating_add(1);
                    self.column = 0;
                }
                0x80..=0xBF => {}
                _ => self.column = self.column.saturating_add(1),
            }
        }
        self.counted = self.counted.max(at);
        (self.line, self.column)
    }

    /// Turn the bytes that have come into UTF-8. Bytes without a meaning
    /// become `0xFF`, which is an error at its place.
    fn decode(&mut self, is_final: bool) {
        match &self.encoding {
            Encoding::Unknown => {}
            Encoding::Utf8 => self.data.append(&mut self.raw),
            Encoding::Table(table) => {
                let mut buffer = [0; 4];
                for byte in self.raw.drain(..) {
                    match table.get(usize::from(byte)).copied().flatten() {
                        Some(letter) => self
                            .data
                            .extend_from_slice(letter.encode_utf8(&mut buffer).as_bytes()),
                        None => self.data.push(0xFF),
                    }
                }
            }
            Encoding::Utf16 { is_big } => {
                let mut units = Vec::new();
                for pair in self.raw.chunks_exact(2) {
                    if let [first, second] = *pair {
                        let unit = u16::from_be_bytes([first, second]);
                        units.push(if *is_big { unit } else { unit.swap_bytes() });
                    }
                }
                // The second half of a pair can still come.
                if !is_final
                    && units
                        .last()
                        .is_some_and(|unit| (0xD800..0xDC00).contains(unit))
                {
                    units.pop();
                }
                let used = units.len();
                let mut buffer = [0; 4];
                for letter in char::decode_utf16(units) {
                    match letter {
                        Ok(letter) => self
                            .data
                            .extend_from_slice(letter.encode_utf8(&mut buffer).as_bytes()),
                        Err(_) => self.data.push(0xFF),
                    }
                }
                self.raw.drain(..used.saturating_mul(2));
            }
        }
    }

    /// The start of the document while its encoding is not known.
    pub fn undecoded(&mut self, data: &[u8]) -> &mut Vec<u8> {
        self.raw.extend_from_slice(data);
        &mut self.raw
    }

    fn run(&mut self, text: &[u8], more: bool) -> Result<(), Fault> {
        loop {
            if let Some(frame) = self.frames.last() {
                let (inner, at) = (Rc::clone(&frame.text), frame.at);
                self.run_entity(&inner, at)?;
                continue;
            }
            let at = self.at;
            let step = match self.stage {
                Stage::Start | Stage::Prolog => self.prolog_step(text, at, more),
                Stage::Subset | Stage::AfterSubset => self.subset_step(text, at, more),
                Stage::Content | Stage::Section => self.content_step(text, at, more, None),
                Stage::Epilog | Stage::Finished => self.epilog_step(text, at, more),
            };
            match step? {
                Flow::Next(after) => self.at = after,
                Flow::Wait => return Ok(()),
                Flow::Enter(name, inner, after) => {
                    self.origin = at;
                    self.at = after;
                    self.enter(name, inner);
                }
            }
        }
    }

    fn run_entity(&mut self, text: &[u8], at: usize) -> Result<(), Fault> {
        let origin = self.origin;
        let level = self.frames.last().map_or(0, |frame| frame.level);
        if at >= text.len() && self.stage != Stage::Section {
            if self.tags.len() != level {
                return fault(13, origin);
            }
            if let Some(frame) = self.frames.pop()
                && let Some(entity) = self.definitions.entities.get_mut(&frame.name)
            {
                entity.is_open = false;
            }
            return Ok(());
        }
        let step = self
            .content_step(text, at, false, Some(level))
            .map_err(|found| Fault {
                code: found.code,
                at: origin,
            })?;
        match step {
            Flow::Wait => {}
            Flow::Next(after) => self.move_frame(after),
            Flow::Enter(name, inner, after) => {
                self.move_frame(after);
                self.enter(name, inner);
            }
        }
        Ok(())
    }

    fn move_frame(&mut self, after: usize) {
        if let Some(frame) = self.frames.last_mut() {
            frame.at = after;
        }
    }

    fn enter(&mut self, name: Vec<u8>, text: Rc<[u8]>) {
        self.frames.push(Frame {
            name,
            text,
            at: 0,
            level: self.tags.len(),
        });
    }

    /// Count the text of an entity that is read once more.
    fn expand(&mut self, text: &[u8], at: usize) -> Result<(), Fault> {
        self.expanded = self.expanded.saturating_add(xml_scan::size(text));
        let all = self.read.saturating_add(self.expanded);
        if all >= FREE_EXPANSION && all > self.read.saturating_mul(EXPANSION_FACTOR) {
            return fault(43, at);
        }
        Ok(())
    }

    fn data(&mut self, text: &[u8]) {
        if self.wants & PIECES == 0
            && let Some(Event::Data(last)) = self.events.last_mut()
        {
            last.extend_from_slice(text);
            return;
        }
        self.events.push(Event::Data(text.to_vec()));
    }

    fn piece(&mut self, text: &[u8], start: usize, end: usize) {
        let piece = inside(text, start, 0, end, 0);
        self.data(if piece.first() == Some(&b'\r') {
            b"\n"
        } else {
            piece
        });
    }

    fn comment(&mut self, text: &[u8]) {
        if self.wants & COMMENTS != 0 {
            self.events
                .push(Event::Comment(xml_scan::with_newlines(text)));
        }
    }

    fn instruction(&mut self, target: &[u8], text: &[u8]) {
        if self.wants & INSTRUCTIONS != 0 {
            let text = xml_scan::with_newlines(text);
            self.events.push(Event::Instruction(target.to_vec(), text));
        }
    }

    // Before and after the root element

    fn prolog_step(&mut self, text: &[u8], at: usize, more: bool) -> Result<Flow, Fault> {
        if at >= text.len() {
            return if more { Ok(Flow::Wait) } else { fault(3, at) };
        }
        let is_first = mem::replace(&mut self.stage, Stage::Prolog) == Stage::Start;
        let token = match xml_scan::prolog_token(text, at) {
            Ok(token) => token,
            Err(stop) => {
                if is_first {
                    self.stage = Stage::Start;
                }
                return settle(stop, at, more);
            }
        };
        let after = token.end;
        if after == text.len() && more && token.kind.is_open() {
            return Ok(Flow::Wait);
        }
        match token.kind {
            Kind::Space => {}
            Kind::Comment => self.comment(inside(text, at, 4, after, 3)),
            Kind::Instruction(target) => {
                let (name, rest) = xml_scan::instruction(text, at, target, after);
                self.instruction(name, rest);
            }
            Kind::XmlDeclaration if is_first => {
                let found = xml_scan::xml_declaration(text, at, after).map_err(|place| Fault {
                    code: 30,
                    at: place,
                })?;
                self.is_standalone = found.is_standalone;
                if let Some((start, end)) = found.encoding
                    && !self.is_encoding(inside(text, start, 0, end, 0))
                {
                    return fault(19, start);
                }
            }
            Kind::Element => {
                self.stage = Stage::Content;
                return Ok(Flow::Next(at));
            }
            Kind::Declaration(name_end)
                if inside(text, at, 2, name_end, 0) == b"DOCTYPE" && !self.definitions.is_known =>
            {
                return self.doctype(text, name_end, more);
            }
            _ => return Err(unexpected(&token)),
        }
        Ok(Flow::Next(after))
    }

    /// Whether a declared encoding can be right for the width of the characters.
    fn is_encoding(&self, name: &[u8]) -> bool {
        let is = |other: &[u8]| name.eq_ignore_ascii_case(other);
        if self.is_forced {
            return true;
        }
        match self.encoding {
            Encoding::Utf16 { is_big } => {
                is(b"utf-16") || is(if is_big { b"utf-16be" } else { b"utf-16le" })
            }
            _ => !is(b"utf-16") && !is(b"utf-16be") && !is(b"utf-16le"),
        }
    }

    fn epilog_step(&mut self, text: &[u8], at: usize, more: bool) -> Result<Flow, Fault> {
        if at >= text.len() {
            // A document that has ended waits for nothing.
            return Ok(Flow::Wait);
        }
        let token = match xml_scan::prolog_token(text, at) {
            Ok(token) => token,
            Err(stop) => return settle(stop, at, more),
        };
        match token.kind {
            Kind::Space => {}
            Kind::Comment => self.comment(inside(text, at, 4, token.end, 3)),
            Kind::Instruction(target) => {
                let (name, rest) = xml_scan::instruction(text, at, target, token.end);
                self.instruction(name, rest);
            }
            _ => return fault(9, at),
        }
        Ok(Flow::Next(token.end))
    }

    /// The start of the document type, up to its definitions.
    fn doctype(&mut self, text: &[u8], name_end: usize, more: bool) -> Result<Flow, Fault> {
        let mut reader = Declarations {
            text,
            at: name_end,
            more,
        };
        let result = self.read_doctype(&mut reader);
        self.after_declaration(result, &reader)
    }

    fn subset_step(&mut self, text: &[u8], at: usize, more: bool) -> Result<Flow, Fault> {
        if let Ok(token) = xml_scan::prolog_token(text, at)
            && token.kind == Kind::Space
        {
            return Ok(Flow::Next(token.end));
        }
        let mut reader = Declarations { text, at, more };
        let result = if self.stage == Stage::Subset {
            self.read_definition(&mut reader)
        } else {
            reader.token().and_then(|token| {
                reader.expect(&token, Kind::Close)?;
                self.stage = Stage::Prolog;
                Ok(())
            })
        };
        self.after_declaration(result, &reader)
    }

    const fn after_declaration(
        &mut self,
        result: Result<(), Trouble>,
        reader: &Declarations,
    ) -> Result<Flow, Fault> {
        let more = reader.more;
        match result {
            Ok(()) => Ok(Flow::Next(reader.at)),
            Err(Trouble::Fault(found)) => Err(found),
            // The end of the data between two tokens
            Err(Trouble::Stop(_, place)) if place >= reader.text.len() && !more => fault(3, place),
            Err(Trouble::Stop(stop, place)) => {
                self.partial = place;
                settle(stop, place, more)
            }
        }
    }

    fn read_doctype(&mut self, reader: &mut Declarations) -> Result<(), Trouble> {
        let name = reader.name()?.to_vec();
        let mut public = None;
        let mut system = None;
        let mut token = reader.token()?;
        if token.kind == Kind::Name {
            (public, system) = reader.identifiers(&token, false)?;
            token = reader.token()?;
        }
        let has_subset = token.kind == Kind::OpenBracket;
        if !has_subset {
            reader.expect(&token, Kind::Close)?;
        }
        self.definitions.is_known = true;
        self.definitions.is_incomplete = system.is_some();
        if has_subset {
            self.stage = Stage::Subset;
        }
        if self.wants & DOCTYPES != 0 {
            self.events.push(Event::Doctype(name, public, system));
        }
        Ok(())
    }

    /// Read one definition of the internal subset, or its end.
    fn read_definition(&mut self, reader: &mut Declarations) -> Result<(), Trouble> {
        let token = reader.token()?;
        // After a reference to a parameter entity the values are not certain.
        let counts = !self.definitions.is_skipped || self.is_standalone;
        match token.kind {
            Kind::CloseBracket => self.stage = Stage::AfterSubset,
            Kind::Comment => self.comment(inside(reader.text, token.start, 4, token.end, 3)),
            Kind::Instruction(target) => {
                let (name, rest) =
                    xml_scan::instruction(reader.text, token.start, target, token.end);
                self.instruction(name, rest);
            }
            Kind::ParameterReference => {
                self.definitions.is_incomplete = true;
                self.definitions.is_skipped = true;
            }
            Kind::Declaration(name_end) => {
                match inside(reader.text, token.start, 2, name_end, 0) {
                    b"ENTITY" => self.read_entity(reader, counts)?,
                    b"ATTLIST" => self.read_attributes(reader, counts)?,
                    b"ELEMENT" => {
                        reader.name()?;
                        reader.content_model()?;
                        let token = reader.token()?;
                        reader.expect(&token, Kind::Close)?;
                    }
                    b"NOTATION" => {
                        reader.name()?;
                        let token = reader.token()?;
                        reader.identifiers(&token, true)?;
                        // A public identifier can stand alone here.
                        let mut token = reader.token()?;
                        if token.kind == Kind::Literal {
                            token = reader.token()?;
                        }
                        reader.expect(&token, Kind::Close)?;
                    }
                    _ => return Err(reader.syntax(&token)),
                }
            }
            _ => return Err(reader.syntax(&token)),
        }
        Ok(())
    }

    fn read_entity(&mut self, reader: &mut Declarations, counts: bool) -> Result<(), Trouble> {
        let mut token = reader.token()?;
        let is_parameter = token.kind == Kind::Percent;
        if is_parameter {
            token = reader.token()?;
        }
        reader.expect(&token, Kind::Name)?;
        let name = reader.slice(&token).to_vec();
        token = reader.token()?;
        let mut entity = Entity {
            text: None,
            is_binary: false,
            is_open: false,
        };
        if token.kind == Kind::Literal {
            let (start, end) = (next(token.start), token.end.saturating_sub(1));
            let value = xml_scan::entity_value(reader.text, start, end)
                .map_err(|(code, at)| Trouble::Fault(Fault { code, at }))?;
            entity.text = Some(value.into());
            token = reader.token()?;
        } else {
            reader.identifiers(&token, false)?;
            token = reader.token()?;
            if token.kind == Kind::Name && reader.slice(&token) == b"NDATA" && !is_parameter {
                reader.name()?;
                entity.is_binary = true;
                token = reader.token()?;
            }
        }
        reader.expect(&token, Kind::Close)?;
        if counts && !is_parameter {
            self.definitions.entities.entry(name).or_insert(entity);
        }
        Ok(())
    }

    fn read_attributes(&mut self, reader: &mut Declarations, counts: bool) -> Result<(), Trouble> {
        let element = reader.name()?.to_vec();
        loop {
            let token = reader.token()?;
            if token.kind == Kind::Close {
                return Ok(());
            }
            reader.expect(&token, Kind::Name)?;
            let name = reader.slice(&token).to_vec();
            let mut token = reader.token()?;
            let mut is_text = false;
            if token.kind == Kind::Name {
                match reader.slice(&token) {
                    b"CDATA" => is_text = true,
                    b"ID" | b"IDREF" | b"IDREFS" | b"ENTITY" | b"ENTITIES" | b"NMTOKEN"
                    | b"NMTOKENS" => {}
                    b"NOTATION" => {
                        token = reader.token()?;
                        reader.choices(&token)?;
                    }
                    _ => return Err(reader.syntax(&token)),
                }
            } else {
                reader.choices(&token)?;
            }
            token = reader.token()?;
            let mut value = None;
            if token.kind == Kind::Pound {
                match reader.slice(&token) {
                    b"#REQUIRED" | b"#IMPLIED" => {}
                    b"#FIXED" => {
                        token = reader.token()?;
                        reader.expect(&token, Kind::Literal)?;
                    }
                    _ => return Err(reader.syntax(&token)),
                }
            } else {
                reader.expect(&token, Kind::Literal)?;
            }
            if token.kind == Kind::Literal {
                let (start, end) = (next(token.start), token.end.saturating_sub(1));
                let text = self
                    .attribute_value(reader.text, start, end, is_text, token.start)
                    .map_err(Trouble::Fault)?;
                value = Some(text);
            }
            let known = self
                .definitions
                .attributes
                .entry(element.clone())
                .or_default();
            if counts && known.iter().all(|other| other.name != name) {
                known.push(AttributeDefault {
                    name,
                    value,
                    is_text,
                });
            }
        }
    }

    // Inside the root element

    /// Read one token. `level` is the depth of the entity that is being read.
    fn content_step(
        &mut self,
        text: &[u8],
        at: usize,
        more: bool,
        level: Option<usize>,
    ) -> Result<Flow, Fault> {
        if self.stage == Stage::Section {
            return self.section_step(text, at, more);
        }
        let step = match text.get(at) {
            None if more => return Ok(Flow::Wait),
            None => return fault(3, at),
            Some(b'<') => self.markup(text, at, level),
            Some(b'&') => return self.reference(text, at, more),
            Some(_) => xml_scan::text_end(text, at, more).map(|end| {
                self.piece(text, at, end);
                Ok(Flow::Next(end))
            }),
        };
        step.unwrap_or_else(|stop| settle(stop, at, more))
    }

    fn section_step(&mut self, text: &[u8], at: usize, more: bool) -> Result<Flow, Fault> {
        if at >= text.len() {
            return if more { Ok(Flow::Wait) } else { fault(20, at) };
        }
        match xml_scan::section_end(text, at) {
            Ok(None) => {
                self.stage = Stage::Content;
                Ok(Flow::Next(at.saturating_add(3)))
            }
            Ok(Some(end)) => {
                self.piece(text, at, end);
                Ok(Flow::Next(end))
            }
            Err(Stop::Partial) if !more => fault(20, at),
            Err(stop) => settle(stop, at, more),
        }
    }

    fn markup(
        &mut self,
        text: &[u8],
        at: usize,
        level: Option<usize>,
    ) -> Scan<Result<Flow, Fault>> {
        let after = match byte(text, next(at))? {
            b'!' => {
                if byte(text, at.saturating_add(2))? == b'[' {
                    let end = xml_scan::section_start(text, at)?;
                    self.stage = Stage::Section;
                    end
                } else {
                    let end = xml_scan::comment_end(text, at)?;
                    self.comment(inside(text, at, 4, end, 3));
                    end
                }
            }
            b'?' => {
                let (target, end) = xml_scan::instruction_end(text, at)?;
                if inside(text, at, 2, target, 0) == b"xml" {
                    return Ok(fault(17, at));
                }
                let (name, rest) = xml_scan::instruction(text, at, target, end);
                self.instruction(name, rest);
                end
            }
            b'/' => {
                let (name_end, end) = xml_scan::end_tag(text, at)?;
                if self.tags.len() == level.unwrap_or(0) {
                    return Ok(fault(13, at));
                }
                let name = inside(text, at, 2, name_end, 0);
                if self.tags.last().is_none_or(|tag| tag.name != name) {
                    return Ok(fault(7, at.saturating_add(2)));
                }
                self.close_element();
                end
            }
            _ => {
                let tag = xml_scan::start_tag(text, at)?;
                if let Err(found) = self.open_element(text, at, tag.name_end, &tag.attributes) {
                    return Ok(Err(found));
                }
                if tag.is_empty {
                    self.close_element();
                }
                tag.end
            }
        };
        Ok(Ok(Flow::Next(after)))
    }

    fn reference(&mut self, text: &[u8], at: usize, more: bool) -> Result<Flow, Fault> {
        let end = match xml_scan::reference_end(text, at) {
            Ok(end) => end,
            Err(stop) => return settle(stop, at, more),
        };
        let name = inside(text, at, 1, end, 1);
        match xml_scan::simple_reference(name) {
            Some('\0') => return fault(14, at),
            Some(letter) => {
                self.data(letter.encode_utf8(&mut [0; 4]).as_bytes());
                return Ok(Flow::Next(end));
            }
            None => {}
        }
        let must_exist = !self.definitions.is_incomplete || self.is_standalone;
        let Some(entity) = self.definitions.entities.get_mut(name) else {
            if must_exist {
                return fault(11, at);
            }
            self.unknown_entity(text, name, at);
            return Ok(Flow::Next(end));
        };
        if entity.is_open {
            return fault(12, at);
        }
        if entity.is_binary {
            return fault(15, at);
        }
        let Some(inner) = entity.text.clone() else {
            self.unknown_entity(text, name, at);
            return Ok(Flow::Next(end));
        };
        entity.is_open = true;
        self.expand(&inner, at)?;
        Ok(Flow::Enter(name.to_vec(), inner, end))
    }

    fn unknown_entity(&mut self, text: &[u8], name: &[u8], at: usize) {
        let (line, column) = if self.frames.is_empty() {
            self.locate_in(text, at)
        } else {
            // Inside an entity, the place is that of the outermost reference,
            // which is behind the counted text already.
            (self.line, self.column)
        };
        self.events.push(Event::Entity(name.to_vec(), line, column));
    }

    /// Resolve the references and spaces of a value. Entities can hold other
    /// ones, so this keeps the open ones in a list and does not call itself.
    fn attribute_value(
        &mut self,
        text: &[u8],
        start: usize,
        end: usize,
        is_text: bool,
        tag: usize,
    ) -> Result<Vec<u8>, Fault> {
        let mut value = Vec::new();
        let mut open: Vec<(Vec<u8>, Rc<[u8]>, usize)> = Vec::new();
        let mut outer = start;
        let mut buffer = [0; 4];
        loop {
            let inner = open.last().map(|(_, text, at)| (Rc::clone(text), *at));
            let is_inner = inner.is_some();
            let (part, at, limit) = match &inner {
                Some((text, at)) => (&**text, *at, text.len()),
                None => (text, outer, end),
            };
            // Expat gives the start of the tag for an error inside an entity, and
            // for an unknown entity.
            let place = |at| if is_inner { tag } else { at };
            if at >= limit {
                let Some((name, ..)) = open.pop() else {
                    break;
                };
                if let Some(entity) = self.definitions.entities.get_mut(&name) {
                    entity.is_open = false;
                }
                continue;
            }
            let part = part.get(..limit).unwrap_or(part);
            let mut after = next(at);
            let mut entered = None;
            match part.get(at) {
                Some(b'\r') => {
                    value.push(b' ');
                    if part.get(after) == Some(&b'\n') {
                        after = next(after);
                    }
                }
                Some(b' ' | b'\n' | b'\t') => value.push(b' '),
                Some(b'<') => return fault(4, place(at)),
                Some(b'&') => {
                    after = match xml_scan::reference_end(part, at) {
                        Ok(after) => after,
                        Err(Stop::Invalid(found)) => return fault(4, place(found)),
                        Err(_) => return fault(4, place(at)),
                    };
                    let name = inside(part, at, 1, after, 1);
                    match xml_scan::simple_reference(name) {
                        Some('\0') => return fault(14, place(at)),
                        Some(letter) => {
                            value.extend_from_slice(letter.encode_utf8(&mut buffer).as_bytes());
                        }
                        None => {
                            let must_exist = !self.definitions.is_incomplete || self.is_standalone;
                            match self.definitions.entities.get_mut(name) {
                                None if must_exist => return fault(11, tag),
                                None => {}
                                Some(entity) if entity.is_open => return fault(12, place(at)),
                                Some(entity) if entity.is_binary => return fault(15, place(at)),
                                Some(Entity { text: None, .. }) => return fault(16, place(at)),
                                Some(entity) => {
                                    entity.is_open = true;
                                    entered = entity.text.clone().map(|text| (name.to_vec(), text));
                                }
                            }
                        }
                    }
                }
                _ => {
                    after = part
                        .get(at..)
                        .unwrap_or(&[])
                        .iter()
                        .position(|byte| matches!(byte, b' ' | b'\n' | b'\t' | b'\r' | b'<' | b'&'))
                        .map_or(limit, |length| at.saturating_add(length));
                    value.extend_from_slice(inside(part, at, 0, after, 0));
                }
            }
            match open.last_mut() {
                Some((_, _, at)) => *at = after,
                None => outer = after,
            }
            if let Some((name, inner)) = entered {
                self.expand(&inner, tag)?;
                open.push((name, inner, 0));
            }
        }
        if !is_text {
            let words: Vec<&[u8]> = value
                .split(|byte| *byte == b' ')
                .filter(|word| !word.is_empty())
                .collect();
            value = words.join(&b' ');
        }
        Ok(value)
    }

    fn open_element(
        &mut self,
        text: &[u8],
        at: usize,
        name_end: usize,
        attributes: &[Attribute],
    ) -> Result<(), Fault> {
        let name = inside(text, at, 1, name_end, 0);
        let outside = self.bindings.len();
        let mut found: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(attributes.len());
        let mut seen = HashSet::new();
        for attribute in attributes {
            let key = inside(text, attribute.start, 0, attribute.end, 0);
            let is_new = if attributes.len() > 8 {
                seen.insert(key)
            } else {
                found.iter().all(|(other, _)| other != key) && !self.is_bound_since(outside, key)
            };
            if !is_new {
                return fault(8, attribute.start);
            }
            let is_text = self
                .definitions
                .attributes
                .get(name)
                .and_then(|known| known.iter().find(|known| known.name == key))
                .is_none_or(|known| known.is_text);
            let value =
                self.attribute_value(text, attribute.value, attribute.value_end, is_text, at)?;
            if let Some(prefix) = xml_scan::declared_prefix(key) {
                self.bind(prefix, value, at)?;
            } else {
                found.push((key.to_vec(), value));
            }
        }
        self.add_defaults(name, outside, &mut found, at)?;
        for (key, _) in &mut found {
            if key.contains(&b':') {
                *key = self.full_name(key, false).ok_or(Fault { code: 27, at })?;
            }
        }
        if found.len() > 1 && found.iter().any(|(key, _)| key.first() == Some(&b'{')) {
            let mut names = HashSet::new();
            if !found.iter().all(|(key, _)| names.insert(key.as_slice())) {
                return fault(8, at);
            }
        }
        let full = self.full_name(name, true).ok_or(Fault { code: 27, at })?;
        self.events.push(Event::Start(full.clone(), found));
        self.tags.push(Tag {
            name: name.to_vec(),
            full,
            bindings: outside,
        });
        Ok(())
    }

    /// Whether this element has bound the namespace that `key` declares.
    fn is_bound_since(&self, outside: usize, key: &[u8]) -> bool {
        xml_scan::declared_prefix(key).is_some_and(|prefix| {
            let new = self.bindings.get(outside..).unwrap_or(&[]);
            new.iter().any(|(other, _)| other == prefix)
        })
    }

    /// Add the attributes that the document type gives to an element.
    fn add_defaults(
        &mut self,
        name: &[u8],
        outside: usize,
        found: &mut Vec<(Vec<u8>, Vec<u8>)>,
        at: usize,
    ) -> Result<(), Fault> {
        let Some(known) = self.definitions.attributes.get(name) else {
            return Ok(());
        };
        let mut missing = Vec::new();
        for default in known {
            if let Some(value) = &default.value
                && found.iter().all(|(key, _)| *key != default.name)
                && !self.is_bound_since(outside, &default.name)
            {
                missing.push((default.name.clone(), value.clone()));
            }
        }
        for (key, value) in missing {
            if let Some(prefix) = xml_scan::declared_prefix(&key) {
                self.bind(prefix, value, at)?;
            } else {
                found.push((key, value));
            }
        }
        Ok(())
    }

    fn bind(&mut self, prefix: &[u8], uri: Vec<u8>, at: usize) -> Result<(), Fault> {
        if prefix == b"xmlns" {
            return fault(39, at);
        }
        if (prefix == b"xml") != (uri == XML_NAMESPACE) {
            return fault(if prefix == b"xml" { 38 } else { 40 }, at);
        }
        if uri == XMLNS_NAMESPACE {
            return fault(40, at);
        }
        if uri.is_empty() && !prefix.is_empty() {
            return fault(28, at);
        }
        // `{` and `}` mark the namespace in a full name.
        if uri.contains(&b'}') {
            return fault(2, at);
        }
        if self.wants & NAMESPACES != 0 {
            self.events
                .push(Event::StartNamespace(prefix.to_vec(), uri.clone()));
        }
        self.bindings.push((prefix.to_vec(), uri));
        Ok(())
    }

    /// `prefix:name` as `{namespace}name`, or nothing for an unknown prefix.
    fn full_name(&self, name: &[u8], is_element: bool) -> Option<Vec<u8>> {
        let colon = name.iter().position(|byte| *byte == b':');
        let (prefix, local) = match colon {
            Some(colon) => (name.get(..colon)?, name.get(next(colon)..)?),
            None => (&b""[..], name),
        };
        let bound = self
            .bindings
            .iter()
            .rev()
            .find(|(other, _)| other == prefix);
        let uri = match bound {
            Some((_, uri)) if colon.is_some() || is_element => uri.as_slice(),
            None if prefix == b"xml" => XML_NAMESPACE,
            None if colon.is_some() => return None,
            _ => b"",
        };
        if uri.is_empty() {
            return Some(local.to_vec());
        }
        Some([b"{", uri, b"}", local].concat())
    }

    fn close_element(&mut self) {
        let Some(tag) = self.tags.pop() else {
            return;
        };
        self.events.push(Event::End(tag.full));
        while self.bindings.len() > tag.bindings {
            if let Some((prefix, _)) = self.bindings.pop()
                && self.wants & NAMESPACES != 0
            {
                self.events.push(Event::EndNamespace(prefix));
            }
        }
        if self.tags.is_empty() {
            self.stage = Stage::Epilog;
        }
    }
}

const fn unexpected(token: &Token) -> Fault {
    let code = match token.kind {
        Kind::ParameterReference => 10,
        Kind::XmlDeclaration => 17,
        _ => 2,
    };
    Fault {
        code,
        at: token.start,
    }
}

const fn settle(stop: Stop, at: usize, more: bool) -> Result<Flow, Fault> {
    match stop {
        Stop::Invalid(place) => fault(4, place),
        _ if more => Ok(Flow::Wait),
        Stop::Partial => fault(5, at),
        Stop::PartialCharacter => fault(6, at),
    }
}

/// The text between two places, without a number of bytes at each side.
fn inside(text: &[u8], start: usize, skip: usize, end: usize, drop: usize) -> &[u8] {
    text.get(start.saturating_add(skip)..end.saturating_sub(drop))
        .unwrap_or(&[])
}
