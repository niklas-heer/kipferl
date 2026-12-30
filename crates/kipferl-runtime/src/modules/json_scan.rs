//! JSON text to Python objects, with the positions and messages of `CPython`.

use std::ffi::c_int;

use super::codec::push_code_point;
use super::py_api::{Kept, Obj, Py, PyResult, Raised, raise_named};
use super::py_containers::{
    Roots, append, boolean, float, insert, integer, new_dict, new_list, new_text, none,
};

/// `CPython` 3.12 stops here as well.
pub const DEEPEST: usize = 9998;

#[derive(Default)]
pub struct Hooks {
    pub object: Option<Obj>,
    pub pairs: Option<Obj>,
    pub float: Option<Obj>,
    pub int: Option<Obj>,
    pub constant: Option<Obj>,
}

pub enum Fault {
    Raised(Raised),
    Syntax(&'static str, usize),
}

impl From<Raised> for Fault {
    fn from(raised: Raised) -> Self {
        Self::Raised(raised)
    }
}

type Scan<T> = Result<T, Fault>;

pub struct Scanner<'a> {
    pub text: &'a [u8],
    pub position: usize,
    pub strict: bool,
    pub hooks: Hooks,
}

/// A container whose items are still being read.
struct Open {
    container: Obj,
    /// The key that waits for its value; None in an array.
    key: Option<Obj>,
    is_object: bool,
    /// How many roots there were before this container.
    roots: c_int,
}

const EXPECT_NAME: &str = "Expecting property name enclosed in double quotes";
const EXPECT_COMMA: &str = "Expecting ',' delimiter";
const EXPECT_COLON: &str = "Expecting ':' delimiter";
const EXPECT_VALUE: &str = "Expecting value";
const UNTERMINATED: &str = "Unterminated string starting at";
const BAD_UNICODE: &str = "Invalid \\uXXXX escape";

impl Open {
    fn new(roots: &Roots, container: Obj, is_object: bool) -> Self {
        let before = roots.len();
        roots.push(&container);
        Self {
            container,
            key: None,
            is_object,
            roots: before,
        }
    }
}

impl Scanner<'_> {
    /// Read one value and leave `position` behind it.
    pub fn value(&mut self) -> Scan<Obj> {
        let mut open: Vec<Open> = Vec::new();
        let roots = Roots::new();
        loop {
            // Read a scalar, or open a container and continue with its items.
            let mut finished = match self.peek() {
                Some(b'{') => {
                    Self::deeper(open.len(), "object")?;
                    self.step();
                    self.blank();
                    let container = if self.hooks.pairs.is_some() {
                        new_list()
                    } else {
                        new_dict()
                    };
                    let mut level = Open::new(&roots, container, true);
                    if self.peek() == Some(b'}') {
                        self.step();
                        self.close(&level, &roots)?
                    } else {
                        level.key = Some(self.key(&roots)?);
                        open.push(level);
                        continue;
                    }
                }
                Some(b'[') => {
                    Self::deeper(open.len(), "array")?;
                    self.step();
                    self.blank();
                    let level = Open::new(&roots, new_list(), false);
                    if self.peek() == Some(b']') {
                        self.step();
                        self.close(&level, &roots)?
                    } else {
                        open.push(level);
                        continue;
                    }
                }
                _ => self.scalar()?,
            };
            // Store it, and close every container that ends here.
            loop {
                let Some(mut level) = open.pop() else {
                    return Ok(finished);
                };
                self.store(&mut level, &finished)?;
                roots.truncate(level.roots.saturating_add(1));
                let end = if level.is_object { b'}' } else { b']' };
                match self.peek() {
                    Some(byte) if byte == end => {
                        self.step();
                        finished = self.close(&level, &roots)?;
                    }
                    Some(b',') => {
                        self.step();
                        self.blank();
                        if level.is_object {
                            level.key = Some(self.key(&roots)?);
                        }
                        open.push(level);
                        break;
                    }
                    _ => return Err(Fault::Syntax(EXPECT_COMMA, self.position)),
                }
            }
        }
    }

    /// Put a finished value into its container and skip to what follows.
    fn store(&mut self, level: &mut Open, value: &Obj) -> Scan<()> {
        let container = level.container;
        match level.key.take() {
            Some(key) if self.hooks.pairs.is_some() => {
                let pair = Py::Tuple(vec![Py::Obj(key), Py::Obj(*value)]);
                append(&container, &Kept::build(&pair)?.get());
            }
            Some(key) => insert(&container, &key, value)?,
            None => append(&container, value),
        }
        self.blank();
        Ok(())
    }

    /// The value of a finished container, which only its owner keeps alive.
    fn close(&self, level: &Open, roots: &Roots) -> PyResult<Obj> {
        let container = level.container;
        let hook = match (&self.hooks.pairs, &self.hooks.object) {
            _ if !level.is_object => return Ok(container),
            (Some(hook), _) | (None, Some(hook)) => hook,
            (None, None) => return Ok(container),
        };
        let result = hook.call(&[Py::Obj(container)]);
        roots.truncate(level.roots);
        result
    }

    fn deeper(depth: usize, kind: &str) -> PyResult<()> {
        if depth < DEEPEST {
            return Ok(());
        }
        let message = format!(
            "maximum recursion depth exceeded while decoding a JSON {kind} from a unicode string"
        );
        Err(raise_named(c"RecursionError", &[message.into()]))
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.position).copied()
    }

    const fn step(&mut self) {
        self.position = self.position.saturating_add(1);
    }

    pub fn blank(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.step();
        }
    }

    /// Read `"name" :` up to the start of the value.
    fn key(&mut self, roots: &Roots) -> Scan<Obj> {
        if self.peek() != Some(b'"') {
            return Err(Fault::Syntax(EXPECT_NAME, self.position));
        }
        self.step();
        let key = new_text(self.string()?)?;
        roots.push(&key);
        self.blank();
        if self.peek() != Some(b':') {
            return Err(Fault::Syntax(EXPECT_COLON, self.position));
        }
        self.step();
        self.blank();
        Ok(key)
    }

    fn scalar(&mut self) -> Scan<Obj> {
        let rest = self.text.get(self.position..).unwrap_or_default();
        match rest.first() {
            Some(b'"') => {
                self.step();
                return Ok(new_text(self.string()?)?);
            }
            Some(b'-' | b'0'..=b'9') if !rest.starts_with(b"-I") => return self.number(),
            _ => {}
        }
        let words: [(&str, Option<Obj>); 6] = [
            ("null", Some(none())),
            ("true", Some(boolean(true))),
            ("false", Some(boolean(false))),
            ("NaN", None),
            ("Infinity", None),
            ("-Infinity", None),
        ];
        for (word, value) in words {
            if rest.starts_with(word.as_bytes()) {
                self.position = self.position.saturating_add(word.len());
                if let Some(value) = value {
                    return Ok(value);
                }
                return Ok(match &self.hooks.constant {
                    Some(hook) => hook.call(&[word.into()])?,
                    None => float(word.parse().unwrap_or(f64::NAN)),
                });
            }
        }
        Err(Fault::Syntax(EXPECT_VALUE, self.position))
    }

    fn digits(&self, start: usize) -> usize {
        let rest = self.text.get(start..).unwrap_or_default();
        let count = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
        start.saturating_add(count)
    }

    fn number(&mut self) -> Scan<Obj> {
        let start = self.position;
        let negative = self.peek() == Some(b'-');
        let first = start.saturating_add(usize::from(negative));
        let mut end = match self.text.get(first) {
            Some(b'0') => first.saturating_add(1),
            Some(b'1'..=b'9') => self.digits(first),
            _ => return Err(Fault::Syntax(EXPECT_VALUE, start)),
        };
        let mut is_float = false;
        if self.text.get(end) == Some(&b'.') {
            let fraction = end.saturating_add(1);
            let stop = self.digits(fraction);
            if stop > fraction {
                is_float = true;
                end = stop;
            }
        }
        if matches!(self.text.get(end), Some(b'e' | b'E')) {
            let sign = end.saturating_add(1);
            let signed = matches!(self.text.get(sign), Some(b'+' | b'-'));
            let exponent = sign.saturating_add(usize::from(signed));
            let stop = self.digits(exponent);
            if stop > exponent {
                is_float = true;
                end = stop;
            }
        }
        self.position = end;
        let bytes = self.text.get(start..end).unwrap_or_default();
        let text = str::from_utf8(bytes).unwrap_or_default();
        let hook = if is_float {
            &self.hooks.float
        } else {
            &self.hooks.int
        };
        if let Some(hook) = hook {
            return Ok(hook.call(&[text.into()])?);
        }
        if is_float {
            return Ok(float(text.parse().unwrap_or(f64::NAN)));
        }
        if let Ok(value) = text.parse() {
            return Ok(integer(value));
        }
        let int = super::py_api::type_object(crate::native::predefined_type(
            kipferl_pocketpy_sys::py_PredefinedType_tp_int,
        ));
        Ok(int.call(&[text.into()])?)
    }

    /// Read a string body; `position` is behind the opening quote.
    pub fn string(&mut self) -> Scan<Vec<u8>> {
        let begin = self.position.saturating_sub(1);
        let mut out = Vec::new();
        loop {
            let rest = self.text.get(self.position..).unwrap_or_default();
            let plain = rest
                .iter()
                .position(|&byte| byte == b'"' || byte == b'\\' || (byte < 0x20 && self.strict))
                .ok_or(Fault::Syntax(UNTERMINATED, begin))?;
            out.extend_from_slice(rest.get(..plain).unwrap_or_default());
            self.position = self.position.saturating_add(plain);
            match self.peek() {
                Some(b'"') => {
                    self.step();
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.step();
                    self.escape(begin, &mut out)?;
                }
                _ => return Err(Fault::Syntax("Invalid control character at", self.position)),
            }
        }
    }

    fn escape(&mut self, begin: usize, out: &mut Vec<u8>) -> Scan<()> {
        let character = self.peek().ok_or(Fault::Syntax(UNTERMINATED, begin))?;
        let plain = match character {
            b'"' | b'\\' | b'/' => character,
            b'b' => 8,
            b'f' => 12,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => {
                self.step();
                let mut code = self.four_digits()?;
                let low_follows = self
                    .text
                    .get(self.position..)
                    .is_some_and(|rest| rest.starts_with(b"\\u"));
                if (0xd800..0xdc00).contains(&code) && low_follows {
                    let back = self.position;
                    self.position = back.saturating_add(2);
                    let low = self.four_digits()?;
                    if (0xdc00..0xe000).contains(&low) {
                        code = ((code & 0x3ff) << 10 | (low & 0x3ff)).saturating_add(0x10000);
                    } else {
                        self.position = back;
                    }
                }
                push_code_point(out, code);
                return Ok(());
            }
            _ => {
                let position = self.position.saturating_sub(1);
                return Err(Fault::Syntax("Invalid \\escape", position));
            }
        };
        out.push(plain);
        self.step();
        Ok(())
    }

    fn four_digits(&mut self) -> Scan<u32> {
        let fault = Fault::Syntax(BAD_UNICODE, self.position.saturating_sub(1));
        let end = self.position.saturating_add(4);
        let Some(digits) = self.text.get(self.position..end) else {
            return Err(fault);
        };
        let mut code: u32 = 0;
        for &digit in digits {
            let Some(digit) = char::from(digit).to_digit(16) else {
                return Err(fault);
            };
            code = code << 4 | digit;
        }
        self.position = end;
        Ok(code)
    }
}
