//! The reader of `pickle`: the data format of `CPython`, protocols 0 to 5.
//!
//! The data can come from anywhere, so every step checks what it finds. The
//! error texts are those of `CPython`.

use std::ffi::{CString, c_int};

use kipferl_pocketpy_sys as ffi;

use super::pickle_names::{other_module, to_python_3, to_this_runtime};
use super::py_api::{
    Error, Kept, Obj, Py, PyResult, Raised, attempt, builtin, import, module, raise, raise_named,
    raise_object, type_error, type_object, value_error,
};
use super::py_containers::{
    Roots, append, boolean, float, insert, integer, new_dict, new_list, new_text, none,
};
use super::reduce;
use crate::native::predefined_type;

unsafe extern "C" {
    fn py_dict_len(dict: ffi::py_Ref) -> c_int;
}

const HIGHEST_PROTOCOL: u8 = 5;
/// How much a file is asked to show at once.
const PREFETCH: usize = 128 * 1024;
const TRUNCATED: &str = "pickle data was truncated";
const OLD_FORMAT: &str = "this pickle was written by Kipferl 0.9 or older, which used another format. Load it with that version and save it as JSON, or create it again";

/// Where the data comes from.
pub enum Source {
    Data,
    /// A file: its methods `read`, `readline` and `peek`, if it has that.
    File(Obj, Obj, Option<Obj>),
}

/// What a program chose for data of Python 2.
pub struct Options {
    pub fix_imports: bool,
    pub encoding: Obj,
    pub errors: Obj,
}

pub struct Reader {
    source: Source,
    data: Vec<u8>,
    position: usize,
    /// How much of `data` the file still has in front of it.
    peeked: bool,
    protocol: u8,
    options: Options,
    /// An iterator over the buffers outside of the data.
    buffers: Option<Obj>,
    /// The `Unpickler`, whose methods can replace how names are found.
    unpickler: Option<Obj>,
    /// A dictionary from the index to the value.
    memo: Obj,
    stack: Roots,
    marks: Vec<c_int>,
}

fn error(message: &str) -> Raised {
    let class = module(c"pickle").and_then(|pickle| pickle.dict_attribute(c"UnpicklingError"));
    match class.map(|class| class.call(&[Py::from(message)])) {
        Some(Ok(error)) => raise_object(error),
        Some(Err(raised)) => raised,
        None => value_error(message),
    }
}

fn repr(value: Obj) -> PyResult<String> {
    Ok(value.repr()?.string().unwrap_or_default())
}

fn is_tuple(value: Obj) -> bool {
    value.is(ffi::py_PredefinedType_tp_tuple)
}

fn is_exactly(value: Obj, name: &'static std::ffi::CStr) -> bool {
    builtin(name).and_then(|class| class.as_type()) == Some(value.type_id())
}

impl Reader {
    /// Read one object. The caller keeps every given value alive.
    pub fn read(
        source: Source,
        data: Vec<u8>,
        options: Options,
        buffers: Option<Obj>,
        unpickler: Option<Obj>,
        memo: Obj,
    ) -> PyResult<Obj> {
        let mut reader = Self {
            source,
            data,
            position: 0,
            peeked: false,
            protocol: 0,
            options,
            buffers,
            unpickler,
            memo,
            stack: Roots::new(),
            marks: Vec::new(),
        };
        let result = reader.run()?;
        let result = Kept::new(result);
        reader.skip_peeked()?;
        // The stack is above `result`, and must leave the VM first.
        let value = result.get();
        drop(result);
        Ok(value)
    }

    // Data

    /// Move the file past the data that was only looked at.
    fn skip_peeked(&mut self) -> PyResult<()> {
        if let (true, Source::File(read, ..)) = (self.peeked, &self.source) {
            let used = i64::try_from(self.position).unwrap_or(i64::MAX);
            if used > 0 {
                read.call(&[Py::Int(used)])?;
            }
        }
        self.peeked = false;
        self.data.clear();
        self.position = 0;
        Ok(())
    }

    fn receive(&mut self, answer: Obj) -> PyResult<()> {
        self.data = answer.bytes_like()?;
        self.position = 0;
        Ok(())
    }

    /// Get at least `count` bytes from the file, if it has them.
    fn fetch(&mut self, count: usize) -> PyResult<()> {
        self.skip_peeked()?;
        let Source::File(read, _, peek) = self.source else {
            return Ok(());
        };
        if let Some(peek) = peek.filter(|_| count < PREFETCH) {
            let size = i64::try_from(PREFETCH).unwrap_or(i64::MAX);
            let missing = predefined_type(ffi::py_PredefinedType_tp_NotImplementedError);
            if let Some(shown) = attempt(missing, || peek.call(&[Py::Int(size)]))? {
                self.receive(shown)?;
                if self.data.len() >= count {
                    self.peeked = true;
                    return Ok(());
                }
            }
        }
        let size = i64::try_from(count).unwrap_or(i64::MAX);
        let answer = read.call(&[Py::Int(size)])?;
        self.receive(answer)
    }

    fn take(&mut self, count: usize) -> PyResult<Vec<u8>> {
        self.need(count)?;
        let end = self.position.saturating_add(count);
        let bytes = self.data.get(self.position..end).unwrap_or(&[]).to_vec();
        self.position = end;
        Ok(bytes)
    }

    /// Make sure that the next `count` bytes are in `data`.
    fn need(&mut self, count: usize) -> PyResult<()> {
        let left = self.data.len().saturating_sub(self.position);
        if count <= left {
            return Ok(());
        }
        if !matches!(self.source, Source::File(..)) {
            return Err(error(TRUNCATED));
        }
        // Bytes that were read, not only shown, are gone from the file.
        let mut start = if self.peeked {
            Vec::new()
        } else {
            self.data.split_off(self.position)
        };
        self.fetch(count.saturating_sub(start.len()))?;
        if !start.is_empty() {
            let has_peeked = self.peeked;
            if has_peeked {
                let wanted = count.saturating_sub(start.len());
                self.position = wanted;
                start.extend(self.data.get(..wanted).unwrap_or(&[]));
                self.skip_peeked()?;
            } else {
                start.append(&mut self.data);
            }
            self.data = start;
            self.position = 0;
        }
        if self.data.len() < count {
            return Err(error(TRUNCATED));
        }
        Ok(())
    }

    fn array<const N: usize>(&mut self) -> PyResult<[u8; N]> {
        self.need(N)?;
        let end = self.position.saturating_add(N);
        let bytes = self
            .data
            .get(self.position..end)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| error(TRUNCATED))?;
        self.position = end;
        Ok(bytes)
    }

    fn byte(&mut self) -> PyResult<u8> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    /// A line without its end.
    fn line(&mut self) -> PyResult<Vec<u8>> {
        let rest = self.data.get(self.position..).unwrap_or(&[]);
        if let Some(length) = rest.iter().position(|byte| *byte == b'\n') {
            let line = rest.get(..length).unwrap_or(&[]).to_vec();
            self.position = self.position.saturating_add(length).saturating_add(1);
            return Ok(line);
        }
        let Source::File(_, readline, _) = self.source else {
            return Err(error(TRUNCATED));
        };
        let mut line = if self.peeked {
            Vec::new()
        } else {
            rest.to_vec()
        };
        if self.peeked {
            // `readline` starts where the file is, which is before this line.
            self.skip_peeked()?;
        }
        let answer = readline.call(&[])?;
        self.receive(answer)?;
        line.append(&mut self.data);
        if line.pop() != Some(b'\n') {
            return Err(error(TRUNCATED));
        }
        Ok(line)
    }

    /// A line with a name or a number, which is never empty.
    fn text_line(&mut self) -> PyResult<String> {
        let line = self.line()?;
        if line.is_empty() {
            return Err(error(TRUNCATED));
        }
        String::from_utf8(line).map_err(|_| error("the data has a name that is not UTF-8"))
    }

    fn length_4(&mut self) -> PyResult<usize> {
        let length = u32::from_le_bytes(self.array()?);
        Ok(usize::try_from(length).unwrap_or(usize::MAX))
    }

    fn length_8(&mut self, limit: &str) -> PyResult<usize> {
        let length = u64::from_le_bytes(self.array()?);
        i64::try_from(length)
            .ok()
            .and_then(|length| usize::try_from(length).ok())
            .ok_or_else(|| raise(Error::Overflow, &format!("{limit} of {} bytes", i64::MAX)))
    }

    // Stack

    fn push(&self, value: Obj) {
        self.stack.push(&value);
    }

    /// The first index that instructions can reach.
    fn fence(&self) -> c_int {
        self.marks.last().copied().unwrap_or(0)
    }

    fn underflow(&self) -> Raised {
        error(if self.marks.is_empty() {
            "unpickling stack underflow"
        } else {
            "unexpected MARK found"
        })
    }

    /// The value `depth` places below the top.
    fn top(&self, depth: c_int) -> PyResult<Obj> {
        let index = self.stack.len().saturating_sub(depth).saturating_sub(1);
        if index < self.fence() {
            return Err(self.underflow());
        }
        self.stack.get(index).ok_or_else(|| self.underflow())
    }

    fn drop_top(&self, count: c_int) {
        self.stack.truncate(self.stack.len().saturating_sub(count));
    }

    fn mark(&mut self) -> PyResult<c_int> {
        self.marks.pop().ok_or_else(|| error("could not find MARK"))
    }

    /// The values after an index.
    fn values(&self, start: c_int) -> Vec<Obj> {
        (start..self.stack.len())
            .filter_map(|index| self.stack.get(index))
            .collect()
    }

    /// Replace the values after `start` by one.
    fn replace(&self, start: c_int, value: Obj) {
        let value = Kept::new(value);
        self.stack.truncate(start);
        self.push(value.get());
    }

    fn tuple(&self, start: c_int) -> PyResult<()> {
        let items = self.values(start).into_iter().map(Obj::to_py).collect();
        let tuple = Kept::build(&Py::Tuple(items))?;
        self.replace(start, tuple.get());
        Ok(())
    }

    fn short_tuple(&self, length: c_int) -> PyResult<()> {
        self.top(length.saturating_sub(1))?;
        self.tuple(self.stack.len().saturating_sub(length))
    }

    // Memo

    fn remember(&self, position: i64) -> PyResult<()> {
        let value = self.top(0)?;
        insert(&self.memo, &integer(position), &value)
    }

    fn recall(&self, position: i64) -> PyResult<()> {
        let key = integer(position);
        // SAFETY: the memo is a dictionary; an integer key runs no Python code.
        match unsafe { ffi::py_dict_getitem(self.memo.raw(), key.raw()) } {
            // SAFETY: a hit initializes the return register.
            1 => self.push(unsafe { Obj::read(ffi::py_retval()) }),
            0 => {
                return Err(error(&format!("Memo value not found at index {position}")));
            }
            _ => return Err(Raised),
        }
        Ok(())
    }

    fn position_line(&mut self) -> PyResult<i64> {
        let line = self.text_line()?;
        parse_integer(&line)
    }

    fn run(&mut self) -> PyResult<Obj> {
        loop {
            let left = self.data.len().saturating_sub(self.position);
            if left == 0 {
                if matches!(self.source, Source::File(..)) {
                    self.fetch(1)?;
                }
                if self.data.len() == self.position {
                    return Err(raise(Error::Eof, "Ran out of input"));
                }
            }
            let code = self.byte()?;
            if code == b'.' {
                let value = self.top(0)?;
                return Ok(value);
            }
            self.execute(code)?;
        }
    }

    fn execute(&mut self, code: u8) -> PyResult<()> {
        match code {
            0x80 => {
                let protocol = self.byte()?;
                if protocol > HIGHEST_PROTOCOL {
                    return Err(value_error(&format!(
                        "unsupported pickle protocol: {protocol}"
                    )));
                }
                self.protocol = protocol;
                super::pickle::set_protocol(protocol);
            }
            0x95 => {
                let length = self.length_8("FRAME length exceeds system's maximum")?;
                self.need(length)?;
            }
            b'(' => self.marks.push(self.stack.len()),
            b'0' => {
                if self.marks.last() == Some(&self.stack.len()) {
                    self.marks.pop();
                } else {
                    self.top(0)?;
                    self.drop_top(1);
                }
            }
            b'1' => {
                let start = self.mark()?;
                self.stack.truncate(start);
            }
            b'2' => self.push(self.top(0)?),
            b'N' => self.push(none()),
            0x88 => self.push(boolean(true)),
            0x89 => self.push(boolean(false)),
            b'K' => {
                let value = self.byte()?;
                self.push(integer(i64::from(value)));
            }
            b'M' => {
                let value = u16::from_le_bytes(self.array()?);
                self.push(integer(i64::from(value)));
            }
            b'J' => {
                let value = i32::from_le_bytes(self.array()?);
                self.push(integer(i64::from(value)));
            }
            b'I' => self.load_integer_line()?,
            b'L' => {
                let line = self.text_line()?;
                let digits = line.strip_suffix('L').unwrap_or(&line);
                if !self.push_wide_integer(digits.parse().ok())? {
                    self.push(integer(parse_integer(digits)?));
                }
            }
            0x8a => {
                let length = usize::from(self.byte()?);
                self.load_long(length)?;
            }
            0x8b => {
                let length = i32::from_le_bytes(self.array()?);
                let length = usize::try_from(length)
                    .map_err(|_| error("LONG pickle has negative byte count"))?;
                self.load_long(length)?;
            }
            b'F' => {
                let line = self.text_line()?;
                let value = parse_float(&line)?;
                self.push(float(value));
            }
            b'G' => {
                let value = f64::from_be_bytes(self.array()?);
                self.push(float(value));
            }
            _ => return self.execute_on_text(code),
        }
        Ok(())
    }

    fn execute_on_text(&mut self, code: u8) -> PyResult<()> {
        match code {
            b'S' | b'T' | b'U' => self.load_old_text(code)?,
            b'V' => {
                let line = self.line()?;
                self.push(new_text(unescape(&line)?)?);
            }
            b'X' | 0x8c | 0x8d => {
                let length = match code {
                    b'X' => self.length_4()?,
                    0x8c => usize::from(self.byte()?),
                    _ => self.length_8("BINUNICODE exceeds system's maximum size")?,
                };
                let bytes = self.take(length)?;
                self.push(checked_text(bytes)?);
            }
            b'B' | b'C' | 0x8e => {
                let length = match code {
                    b'B' => self.length_4()?,
                    b'C' => usize::from(self.byte()?),
                    _ => self.length_8("BINBYTES exceeds system's maximum size")?,
                };
                let bytes = self.take(length)?;
                let bytes = Kept::build(&Py::Bytes(bytes))?;
                self.push(bytes.get());
            }
            0x96 => {
                let length = self.length_8("BYTEARRAY8 exceeds system's maximum size")?;
                let bytes = self.take(length)?;
                let class = builtin(c"bytearray").ok_or_else(|| type_error("no bytearray"))?;
                self.push(class.call(&[Py::Bytes(bytes)])?);
            }
            0x97 => {
                let Some(buffers) = self.buffers else {
                    return Err(error(
                        "pickle stream refers to out-of-band data but no *buffers* argument was given",
                    ));
                };
                let next = buffers
                    .next()?
                    .ok_or_else(|| error("not enough out-of-band buffers"))?;
                self.push(next);
            }
            // The engine has no view that could be made read-only.
            0x98 => {
                let value = self.top(0)?;
                if value.bytes_like().is_err() {
                    return Err(Raised);
                }
            }
            _ => return self.execute_on_containers(code),
        }
        Ok(())
    }

    fn execute_on_containers(&mut self, code: u8) -> PyResult<()> {
        match code {
            b')' => {
                let empty = Kept::build(&Py::Tuple(Vec::new()))?;
                self.push(empty.get());
            }
            b'}' => self.push(new_dict()),
            b']' => self.push(new_list()),
            0x8f => {
                let class = builtin(c"set").ok_or_else(|| type_error("no set"))?;
                self.push(class.call(&[])?);
            }
            0x85 => self.short_tuple(1)?,
            0x86 => self.short_tuple(2)?,
            0x87 => self.short_tuple(3)?,
            b't' => {
                let start = self.mark()?;
                self.tuple(start)?;
            }
            b'l' => {
                let start = self.mark()?;
                let list = self.list(start);
                self.replace(start, list.get());
            }
            b'd' => {
                let start = self.mark()?;
                let items = self.values(start);
                if !items.len().is_multiple_of(2) {
                    return Err(error("odd number of items for DICT"));
                }
                let dict = Kept::new(new_dict());
                for pair in items.chunks_exact(2) {
                    if let [key, value] = pair {
                        insert(&dict.get(), key, value)?;
                    }
                }
                self.replace(start, dict.get());
            }
            0x91 => {
                let start = self.mark()?;
                let list = self.list(start);
                let class = builtin(c"frozenset").ok_or_else(|| type_error("no frozenset"))?;
                let result = class.call(&[list.get().to_py()])?;
                self.replace(start, result);
            }
            b'a' => {
                self.top(1)?;
                self.append_items(self.stack.len().saturating_sub(1))?;
            }
            b'e' => {
                let start = self.mark()?;
                self.append_items(start)?;
            }
            b's' => {
                self.top(2)?;
                self.set_items(self.stack.len().saturating_sub(2))?;
            }
            b'u' => {
                let start = self.mark()?;
                self.set_items(start)?;
            }
            0x90 => self.add_items()?,
            b'g' => {
                let position = self.position_line()?;
                self.recall(position)?;
            }
            b'h' => {
                let position = i64::from(self.byte()?);
                self.recall(position)?;
            }
            b'j' => {
                let position = i64::from(u32::from_le_bytes(self.array()?));
                self.recall(position)?;
            }
            b'p' => {
                let position = self.position_line()?;
                self.top(0)?;
                if position < 0 {
                    return Err(value_error("negative PUT argument"));
                }
                self.remember(position)?;
            }
            b'q' => {
                let position = i64::from(self.byte()?);
                self.remember(position)?;
            }
            b'r' => {
                let position = i64::from(u32::from_le_bytes(self.array()?));
                self.remember(position)?;
            }
            0x94 => {
                // SAFETY: the memo is a dictionary.
                let position = unsafe { py_dict_len(self.memo.raw()) };
                self.remember(i64::from(position))?;
            }
            _ => return self.execute_on_objects(code),
        }
        Ok(())
    }

    fn execute_on_objects(&mut self, code: u8) -> PyResult<()> {
        match code {
            b'c' => {
                let module = self.text_line()?;
                let name = self.text_line()?;
                let found = self.find_class(&module, &name)?;
                self.push(found);
            }
            0x93 => {
                let (module, name) = (self.top(1)?, self.top(0)?);
                let (Some(module), Some(name)) = (module.string(), name.string()) else {
                    return Err(error("STACK_GLOBAL requires str"));
                };
                let found = self.find_class(&module, &name)?;
                self.replace(self.stack.len().saturating_sub(2), found);
            }
            0x82 => {
                let number = i64::from(self.byte()?);
                self.load_extension(number)?;
            }
            0x83 => {
                let number = i64::from(u16::from_le_bytes(self.array()?));
                self.load_extension(number)?;
            }
            0x84 => {
                let number = i64::from(i32::from_le_bytes(self.array()?));
                self.load_extension(number)?;
            }
            b'i' => {
                let start = self.mark()?;
                let module = self.text_line()?;
                let name = self.text_line()?;
                let class = Kept::new(self.find_class(&module, &name)?);
                let result = instantiate(class.get(), &self.values(start))?;
                self.replace(start, result);
            }
            b'o' => {
                let start = self.mark()?;
                let values = self.values(start);
                let Some((class, arguments)) = values.split_first() else {
                    return Err(self.underflow());
                };
                let result = instantiate(*class, arguments)?;
                self.replace(start, result);
            }
            b'R' => {
                let (function, arguments) = (self.top(1)?, self.top(0)?);
                let Some(arguments) = arguments.sequence().filter(|_| is_tuple(arguments)) else {
                    return Err(type_error("argument list must be a tuple"));
                };
                let result = function.call(&to_arguments(&arguments))?;
                self.replace(self.stack.len().saturating_sub(2), result);
            }
            0x81 => self.load_new_object()?,
            0x92 => self.load_new_object_with_names()?,
            b'b' => self.build()?,
            b'P' => {
                let line = self.line()?;
                if !line.is_ascii() {
                    return Err(error("persistent IDs in protocol 0 must be ASCII strings"));
                }
                if self.is_old_format(&line)? {
                    return Err(error(OLD_FORMAT));
                }
                let result = self.load_persistent(&Py::Str(line))?;
                self.push(result);
            }
            b'Q' => {
                let id = self.top(0)?.to_py();
                let result = self.load_persistent(&id)?;
                self.replace(self.stack.len().saturating_sub(1), result);
            }
            0x20..=0x7e if code != b'\'' && code != b'\\' => {
                return Err(error(&format!("invalid load key, '{}'.", char::from(code))));
            }
            _ => return Err(error(&format!("invalid load key, '\\x{code:02x}'."))),
        }
        Ok(())
    }

    // Values

    fn load_integer_line(&mut self) -> PyResult<()> {
        let line = self.text_line()?;
        let value = match line.as_str() {
            "00" => boolean(false),
            "01" => boolean(true),
            _ => {
                let wrong = predefined_type(ffi::py_PredefinedType_tp_ValueError);
                let value = attempt(wrong, || parse_integer(&line))?
                    .ok_or_else(|| value_error("could not convert string to int"))?;
                integer(value)
            }
        };
        self.push(value);
        Ok(())
    }

    fn load_long(&mut self, length: usize) -> PyResult<()> {
        let bytes = self.take(length)?;
        let mut wide = [0; 16];
        let is_wide = (9..=17).contains(&length)
            && bytes.iter().skip(16).all(|byte| *byte == 0)
            && (length > 16 || bytes.last().is_some_and(|last| *last < 0x80));
        for (target, byte) in wide.iter_mut().zip(&bytes) {
            *target = *byte;
        }
        let wide = is_wide.then(|| u128::from_le_bytes(wide));
        if !self.push_wide_integer(wide)? {
            self.push(integer(integer_from(&bytes)?));
        }
        Ok(())
    }

    /// Put a number of more than 64 bits on the stack if it is the state of a
    /// UUID, the only object here that can hold it.
    fn push_wide_integer(&self, value: Option<u128>) -> PyResult<bool> {
        let Some(value) = value.filter(|value| i64::try_from(*value).is_err()) else {
            return Ok(false);
        };
        let below = |depth: c_int| {
            let index = self.stack.len().saturating_sub(depth);
            self.stack.get(index)
        };
        let (Some(name), Some(state), Some(target)) = (below(1), below(2), below(3)) else {
            return Ok(false);
        };
        let class = module(c"uuid")
            .and_then(|uuid| uuid.dict_attribute(c"UUID"))
            .and_then(|class| class.as_type());
        if !class.is_some_and(|class| target.is_instance(class))
            || !state.is(ffi::py_PredefinedType_tp_dict)
            || name.str_bytes().as_deref() != Some(b"int")
        {
            return Ok(false);
        }
        let class = import(c"copyreg")?.attribute(c"_WideInteger")?;
        self.push(class.call(&[Py::from(format!("{value:x}"))])?);
        Ok(true)
    }

    /// Text of 8-bit characters, which only Python 2 writes.
    fn load_old_text(&mut self, code: u8) -> PyResult<()> {
        let bytes = match code {
            b'S' => {
                let line = self.line()?;
                let line = line.trim_ascii_end();
                let quoted = match line {
                    [first @ (b'"' | b'\''), inner @ .., last] if first == last => inner,
                    _ => return Err(error("the STRING opcode argument must be quoted")),
                };
                unescape_bytes(quoted)?
            }
            b'T' => {
                let length = self.length_4()?;
                self.take(length)?
            }
            _ => {
                let length = usize::from(self.byte()?);
                self.take(length)?
            }
        };
        let bytes = Kept::build(&Py::Bytes(bytes))?;
        if self.options.encoding.string().as_deref() == Some("bytes") {
            self.push(bytes.get());
            return Ok(());
        }
        let options = [self.options.encoding.to_py(), self.options.errors.to_py()];
        let text = bytes.get().call_method(c"decode", &options)?;
        self.push(text);
        Ok(())
    }

    // Containers

    fn list(&self, start: c_int) -> Kept {
        let list = Kept::new(new_list());
        for value in self.values(start) {
            append(&list.get(), &value);
        }
        list
    }

    /// Append the values after `start` to the object before them.
    fn append_items(&self, start: c_int) -> PyResult<()> {
        let index = start.saturating_sub(1);
        if self.stack.len() < start || index < self.fence() {
            return Err(self.underflow());
        }
        if self.stack.len() == start {
            return Ok(());
        }
        let Some(target) = self.stack.get(index) else {
            return Err(self.underflow());
        };
        if target.is(ffi::py_PredefinedType_tp_list) {
            for value in self.values(start) {
                append(&target, &value);
            }
        } else if let Some(extend) = target.lookup(c"extend")? {
            let extend = Kept::new(extend);
            let list = self.list(start);
            extend.get().call(&[list.get().to_py()])?;
        } else {
            let append = Kept::new(target.attribute(c"append")?);
            for value in self.values(start) {
                append.get().call(&[value.to_py()])?;
            }
        }
        self.stack.truncate(start);
        Ok(())
    }

    fn set_items(&self, start: c_int) -> PyResult<()> {
        let index = start.saturating_sub(1);
        if self.stack.len() < start || index < self.fence() {
            return Err(self.underflow());
        }
        let items = self.values(start);
        if items.is_empty() {
            return Ok(());
        }
        if !items.len().is_multiple_of(2) {
            return Err(error("odd number of items for SETITEMS"));
        }
        let Some(target) = self.stack.get(index) else {
            return Err(self.underflow());
        };
        let is_dict = target.is(ffi::py_PredefinedType_tp_dict);
        for pair in items.chunks_exact(2) {
            let [key, value] = pair else { continue };
            if is_dict {
                insert(&target, key, value)?;
            } else {
                target.call_method(c"__setitem__", &[key.to_py(), value.to_py()])?;
            }
        }
        self.stack.truncate(start);
        Ok(())
    }

    fn add_items(&mut self) -> PyResult<()> {
        let start = self.mark()?;
        let index = start.saturating_sub(1);
        if index < self.fence() {
            return Err(self.underflow());
        }
        if self.stack.len() == start {
            return Ok(());
        }
        let Some(target) = self.stack.get(index) else {
            return Err(self.underflow());
        };
        if is_exactly(target, c"set") {
            let list = self.list(start);
            target.call_method(c"update", &[list.get().to_py()])?;
        } else {
            let add = Kept::new(target.attribute(c"add")?);
            for value in self.values(start) {
                add.get().call(&[value.to_py()])?;
            }
        }
        self.stack.truncate(start);
        Ok(())
    }

    // Objects

    /// Find a class or function through the method that a program can replace.
    fn find_class(&self, module: &str, name: &str) -> PyResult<Obj> {
        if let Some(unpickler) = self.unpickler {
            return unpickler.call_method(c"find_class", &[Py::from(module), Py::from(name)]);
        }
        find_global(module, name, self.protocol, self.options.fix_imports)
    }

    fn load_extension(&self, number: i64) -> PyResult<()> {
        if number <= 0 {
            return Err(error("EXT specifies code <= 0"));
        }
        let copyreg = import(c"copyreg")?;
        let key = copyreg.attribute(c"_inverted_registry")?;
        let key = Kept::new(key.call_method(c"get", &[Py::Int(number)])?);
        let parts = key.get().sequence().unwrap_or_default();
        let (Some(module), Some(name)) = (
            parts.first().and_then(Obj::string),
            parts.get(1).and_then(Obj::string),
        ) else {
            return Err(value_error(&format!(
                "unregistered extension code {number}"
            )));
        };
        self.push(self.find_class(&module, &name)?);
        Ok(())
    }

    fn persistent_hook(&self) -> PyResult<Option<Obj>> {
        self.unpickler
            .map_or(Ok(None), |unpickler| unpickler.lookup(c"persistent_load"))
    }

    /// Whether Kipferl 0.9 wrote the data. It starts with `PK`, the types that
    /// it uses, as in `12(module.Name)`, and a line with a number. `id` is the
    /// first line without the `P`. No pickle looks like this, because `P` with
    /// its line is an instruction, and none is a line end after digits.
    fn is_old_format(&mut self, id: &[u8]) -> PyResult<bool> {
        if id != b"K" && !(id.starts_with(b"K") && id.ends_with(b")")) {
            return Ok(false);
        }
        let is_number = |line: &[u8]| {
            let end = line.iter().position(|byte| !byte.is_ascii_digit());
            end.is_some_and(|end| end > 0 && line.get(end) == Some(&b'\n'))
        };
        if let Source::File(_, readline, _) = self.source
            && self.position == self.data.len()
            // Reading on is right only if the program cannot load the data.
            && self.persistent_hook()?.is_none()
        {
            self.skip_peeked()?;
            return Ok(is_number(&readline.call(&[])?.bytes_like()?));
        }
        Ok(is_number(self.data.get(self.position..).unwrap_or(&[])))
    }

    fn load_persistent(&self, id: &Py) -> PyResult<Obj> {
        let Some(hook) = self.persistent_hook()? else {
            return Err(error(
                "A load persistent id instruction was encountered, but no persistent_load function was specified.",
            ));
        };
        let id = Kept::build(id)?;
        hook.call(&[id.get().to_py()])
    }

    fn load_new_object(&self) -> PyResult<()> {
        let (class, arguments) = (self.top(1)?, self.top(0)?);
        if !is_tuple(arguments) {
            return Err(error(&format!(
                "NEWOBJ args argument must be a tuple, not {}",
                arguments.type_name()
            )));
        }
        if class.as_type().is_none() {
            return Err(error(&format!(
                "NEWOBJ class argument must be a type, not {}",
                class.type_name()
            )));
        }
        let mut given = vec![class];
        given.extend(arguments.sequence().unwrap_or_default());
        let new = class.attribute(c"__new__")?;
        let result = new.call(&to_arguments(&given))?;
        self.replace(self.stack.len().saturating_sub(2), result);
        Ok(())
    }

    fn load_new_object_with_names(&self) -> PyResult<()> {
        let (class, positional, named) = (self.top(2)?, self.top(1)?, self.top(0)?);
        for (is_right, message, value) in [
            (
                named.is(ffi::py_PredefinedType_tp_dict),
                "kwargs argument must be a dict",
                named,
            ),
            (
                is_tuple(positional),
                "args argument must be a tuple",
                positional,
            ),
            (
                class.as_type().is_some(),
                "class argument must be a type",
                class,
            ),
        ] {
            if !is_right {
                return Err(error(&format!(
                    "NEWOBJ_EX {message}, not {}",
                    value.type_name()
                )));
            }
        }
        let new = import(c"copyreg")?.attribute(c"__newobj_ex__")?;
        let result = new.call(&[class.to_py(), positional.to_py(), named.to_py()])?;
        self.replace(self.stack.len().saturating_sub(3), result);
        Ok(())
    }

    /// Give a new object its state.
    fn build(&self) -> PyResult<()> {
        let (target, state) = (self.top(1)?, self.top(0)?);
        if let Some(hook) = target.lookup(c"__setstate__")? {
            hook.call(&[state.to_py()])?;
            self.drop_top(1);
            return Ok(());
        }
        let parts = match state.sequence() {
            Some(parts) if is_tuple(state) && parts.len() == 2 => parts,
            _ => vec![state],
        };
        if let Some(attributes) = parts.first().filter(|part| !part.is_none()) {
            if !attributes.is(ffi::py_PredefinedType_tp_dict) {
                if target.has_dict() || target.lookup(c"__next__")?.is_none() {
                    return Err(error("state is not a dictionary"));
                }
                // An iterator in C has a number that says where it is.
                let steps = attributes.value().integer().filter(|_| parts.len() == 1);
                let is_forward = !target.type_name().contains("reverse");
                let Some(steps) = steps.filter(|_| is_forward) else {
                    return Err(error(&format!(
                        "cannot set the position of a '{}' object",
                        target.type_name()
                    )));
                };
                for _ in 0..steps {
                    if target.next()?.is_none() {
                        break;
                    }
                }
                self.drop_top(1);
                return Ok(());
            }
            reduce::update_attributes(target, *attributes)?;
        }
        if let Some(slots) = parts.get(1).filter(|part| !part.is_none()) {
            if !slots.is(ffi::py_PredefinedType_tp_dict) {
                return Err(error("slot state is not a dictionary"));
            }
            reduce::set_slots(target, *slots)?;
        }
        self.drop_top(1);
        Ok(())
    }
}

fn to_arguments(values: &[Obj]) -> Vec<Py> {
    values.iter().map(|value| value.to_py()).collect()
}

/// Call a class as the oldest protocols do.
fn instantiate(class: Obj, arguments: &[Obj]) -> PyResult<Obj> {
    if arguments.is_empty()
        && class.as_type().is_some()
        && class.lookup(c"__getinitargs__")?.is_none()
    {
        return class.call_method(c"__new__", &[class.to_py()]);
    }
    class.call(&to_arguments(arguments))
}

/// `Unpickler.find_class()`.
pub fn find_global(module: &str, name: &str, protocol: u8, fix_imports: bool) -> PyResult<Obj> {
    let (mut module, mut name) = (module.to_owned(), name.to_owned());
    if fix_imports && protocol < 3 {
        (module, name) = to_python_3(&module, &name);
    }
    if module == "_codecs" && name == "encode" {
        // The engine has no such module, and data with bytes needs it.
        return import(c"copyreg")?.attribute(c"_encode");
    }
    (module, name) = to_this_runtime(&module, &name);
    let path = CString::new(module.as_str())
        .map_err(|_| error("the data has a name with a null character"))?;
    let mut found = Kept::new(reduce::import_module(&path)?);
    let path: Vec<&str> = if protocol >= 4 {
        name.split('.').collect()
    } else {
        vec![name.as_str()]
    };
    if let Some(other) = other_module(&module)
        && let Some(Ok(first)) = path.first().map(|first| CString::new(*first))
        && found.get().lookup(&first)?.is_none()
    {
        let other = CString::new(other).unwrap_or_default();
        found = Kept::new(reduce::import_module(&other)?);
    }
    let mut value = found.get();
    for part in path {
        let next = match CString::new(part) {
            Ok(part) if !part.is_empty() && part.as_c_str() != c"<locals>" => {
                value.lookup(&part)?
            }
            _ => None,
        };
        let Some(next) = next else {
            let quoted = Kept::new(new_text(name.clone().into_bytes())?);
            let message = format!(
                "Can't get attribute {} on {}",
                repr(quoted.get())?,
                repr(value)?
            );
            return Err(raise_named(c"AttributeError", &[Py::from(message)]));
        };
        value = next;
    }
    Ok(value)
}

fn parse_integer(text: &str) -> PyResult<i64> {
    // The message of an error shows the line with its end.
    let text = Kept::build(&Py::from(format!("{text}\n")))?;
    let class = type_object(predefined_type(ffi::py_PredefinedType_tp_int));
    class.call(&[text.get().to_py()])?.index()
}

fn parse_float(text: &str) -> PyResult<f64> {
    let has_gap = text.contains(|letter: char| letter.is_whitespace() || letter == '_');
    text.parse()
        .ok()
        .filter(|_| !has_gap)
        .ok_or_else(|| value_error(&format!("could not convert string to float: '{text}\n'")))
}

/// An integer from its two's complement form, low byte first.
fn integer_from(bytes: &[u8]) -> PyResult<i64> {
    let is_negative = bytes.last().is_some_and(|last| *last >= 0x80);
    let filler = if is_negative { 0xff } else { 0 };
    let mut wide = [filler; 8];
    let too_large = bytes.iter().skip(8).any(|byte| *byte != filler);
    for (target, byte) in wide.iter_mut().zip(bytes) {
        *target = *byte;
    }
    let value = i64::from_le_bytes(wide);
    if too_large || (value < 0) != is_negative {
        return Err(raise(
            Error::Overflow,
            "the data holds an integer that needs more than 64 bits",
        ));
    }
    Ok(value)
}

/// Text from UTF-8, where surrogates are fine.
fn checked_text(bytes: Vec<u8>) -> PyResult<Obj> {
    if std::str::from_utf8(&bytes).is_ok() {
        return new_text(bytes);
    }
    let bytes = Kept::build(&Py::Bytes(bytes))?;
    let options = [Py::from("utf-8"), Py::from("surrogatepass")];
    bytes.get().call_method(c"decode", &options)
}

fn hexadecimal(digits: &[u8]) -> Option<u32> {
    let text = std::str::from_utf8(digits).ok()?;
    if !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u32::from_str_radix(text, 16).ok()
}

/// Undo the `raw-unicode-escape` form.
fn unescape(line: &[u8]) -> PyResult<Vec<u8>> {
    let mut text = Vec::with_capacity(line.len());
    let mut index = 0_usize;
    while let Some(byte) = line.get(index).copied() {
        index = index.saturating_add(1);
        let width = match (byte, line.get(index)) {
            (b'\\', Some(b'u')) => 4_usize,
            (b'\\', Some(b'U')) => 8,
            (b'\\', Some(b'\\')) => {
                // Two backslashes stay, and the second one escapes nothing.
                text.extend(b"\\\\");
                index = index.saturating_add(1);
                continue;
            }
            _ => {
                push_code_point(&mut text, u32::from(byte));
                continue;
            }
        };
        let start = index.saturating_add(1);
        let end = start.saturating_add(width);
        let point = line
            .get(start..end)
            .and_then(hexadecimal)
            .filter(|point| *point <= 0x10_ffff)
            .ok_or_else(|| {
                let kind = if width == 4 { "\\uXXXX" } else { "\\UXXXXXXXX" };
                let place = |index: usize| Py::Int(i64::try_from(index).unwrap_or(i64::MAX));
                raise_named(
                    c"UnicodeDecodeError",
                    &[
                        Py::from("rawunicodeescape"),
                        Py::Bytes(line.to_vec()),
                        place(index.saturating_sub(1)),
                        place(end.min(line.len())),
                        Py::from(format!("truncated {kind} escape")),
                    ],
                )
            })?;
        push_code_point(&mut text, point);
        index = end;
    }
    Ok(text)
}

/// Append a code point as UTF-8, surrogates included.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "Each part has at most eight bits."
)]
fn push_code_point(text: &mut Vec<u8>, point: u32) {
    let tail = |shift: u32| 0x80 | ((point >> shift) & 0x3f) as u8;
    match point {
        0..=0x7f => text.push(point as u8),
        0x80..=0x7ff => text.extend([0xc0 | (point >> 6) as u8, tail(0)]),
        0x800..=0xffff => text.extend([0xe0 | (point >> 12) as u8, tail(6), tail(0)]),
        _ => text.extend([0xf0 | (point >> 18) as u8, tail(12), tail(6), tail(0)]),
    }
}

/// Undo the escapes of a string literal.
fn unescape_bytes(line: &[u8]) -> PyResult<Vec<u8>> {
    let mut bytes = Vec::with_capacity(line.len());
    let mut index = 0_usize;
    while let Some(byte) = line.get(index).copied() {
        index = index.saturating_add(1);
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        let Some(letter) = line.get(index).copied() else {
            return Err(value_error("Trailing \\ in string"));
        };
        index = index.saturating_add(1);
        match letter {
            b'\n' => {}
            b'\\' | b'\'' | b'"' => bytes.push(letter),
            b'b' => bytes.push(8),
            b'f' => bytes.push(12),
            b't' => bytes.push(b'\t'),
            b'n' => bytes.push(b'\n'),
            b'r' => bytes.push(b'\r'),
            b'v' => bytes.push(11),
            b'a' => bytes.push(7),
            b'0'..=b'7' => {
                let mut value = u32::from(letter.saturating_sub(b'0'));
                for _ in 0..2 {
                    let Some(digit @ b'0'..=b'7') = line.get(index).copied() else {
                        break;
                    };
                    value = (value << 3) | u32::from(digit.saturating_sub(b'0'));
                    index = index.saturating_add(1);
                }
                bytes.push(u8::try_from(value & 0xff).unwrap_or(0));
            }
            b'x' => {
                let end = index.saturating_add(2);
                let value = line.get(index..end).and_then(hexadecimal).ok_or_else(|| {
                    value_error(&format!(
                        "invalid \\x escape at position {}",
                        index.saturating_sub(2)
                    ))
                })?;
                bytes.push(u8::try_from(value).unwrap_or(0));
                index = end;
            }
            _ => bytes.extend([b'\\', letter]),
        }
    }
    Ok(bytes)
}
