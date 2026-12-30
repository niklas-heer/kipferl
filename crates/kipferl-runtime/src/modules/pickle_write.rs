//! The writer of `pickle`: the data format of `CPython`, protocols 0 to 5.
//!
//! It keeps its own stack of tasks instead of calling itself, so deep data
//! cannot overflow the stack of the process.

use std::collections::HashMap;
use std::ffi::{CString, c_int};

use kipferl_pocketpy_sys as ffi;

use super::pickle_names::{to_python_2, to_this_runtime};
use super::py_api::{
    self, Kept, Obj, Py, PyResult, Raised, attempt, builtin, import, module, raise_named,
    raise_object, type_error, type_object,
};
use super::py_containers::{Names, Roots, address, append, entries, new_text};
use super::{bytearray, reduce};
use crate::native::predefined_type;

unsafe extern "C" {
    fn py_callable(value: ffi::py_Ref) -> bool;
}

const HIGHEST_PROTOCOL: i64 = 5;
/// How many items one instruction adds to a container at most.
const BATCH: usize = 1000;
/// A frame is closed once it has this many bytes.
const FRAME_TARGET: usize = 64 * 1024;
const FRAME_MINIMUM: usize = 4;
const FRAME_HEADER: usize = 9;
/// The depth at which `CPython` gives up.
const MAXIMUM_DEPTH: usize = 10_000;

/// What identifies a value in the memo. The engine stores short strings in the
/// value itself, so those have no address.
#[derive(PartialEq, Eq, Hash)]
enum Identity {
    Address(usize),
    Text(Vec<u8>),
    Bytes(Vec<u8>),
    /// The names of the object at this address.
    Names(usize),
    /// Native code without a signature.
    Function(i64),
    /// Both parts of a complex number, bit by bit.
    Complex([std::ffi::c_char; 16]),
    /// A value of which there is only one, by its type.
    Only(ffi::py_Type),
    /// The function that writes bytes before protocol 3.
    Encode,
}

/// The values that were written, which a `Pickler` keeps between calls.
#[derive(Default)]
pub struct Memo {
    positions: HashMap<Identity, usize>,
}

/// One step that remains. Each belongs to a value in `Writer::pending`.
#[derive(Clone, Copy)]
enum Task {
    Save,
    /// Save a persistent id, which has no persistent id itself.
    SaveId,
    /// Write one instruction. The value has no meaning.
    Write(u8),
    /// End a tuple, or replace it if its items wrote it already.
    EndTuple(usize),
    EndFrozenSet,
    /// Items of a list from an index on, and how many of them the open batch has.
    List(usize, usize),
    /// The rest of a dictionary, as an iterator, and how many of its items the
    /// open batch has.
    Pairs(usize),
    /// The same for the names of an object from an index on. The value is a list
    /// with the names of the object and then each name.
    Names(usize, usize),
    Members(usize, usize),
    /// Items of an iterator.
    Items(usize),
    /// Keys and values of an iterator.
    PairItems(usize),
    /// Remember the new object, or replace it if its arguments wrote it already
    /// and skip the given number of tasks.
    Remember(usize),
    Leave(usize),
}

/// Methods of a `Pickler` that change how it writes.
#[derive(Default, Clone, Copy)]
struct Hooks {
    persistent_id: Option<Obj>,
    reducer_override: Option<Obj>,
    dispatch_table: Option<Obj>,
}

pub struct Writer<'a> {
    protocol: i64,
    fix_imports: bool,
    output: Vec<u8>,
    is_framing: bool,
    frame_start: Option<usize>,
    memo: &'a mut Memo,
    /// Keeps the values of the memo alive, so that no other takes their address.
    kept: Obj,
    /// `Pickler.fast`: write no memo.
    is_fast: bool,
    hooks: Hooks,
    tasks: Vec<Task>,
    pending: Roots,
    depth: usize,
}

fn error(message: &str) -> Raised {
    let class = module(c"pickle").and_then(|pickle| pickle.dict_attribute(c"PicklingError"));
    match class.map(|class| class.call(&[Py::from(message)])) {
        Some(Ok(error)) => raise_object(error),
        Some(Err(raised)) => raised,
        None => type_error(message),
    }
}

fn repr(value: Obj) -> PyResult<String> {
    Ok(value.repr()?.string().unwrap_or_default())
}

fn is_callable(value: Obj) -> bool {
    // SAFETY: the value is initialized.
    unsafe { py_callable(value.raw()) }
}

fn is_iterator(value: Obj) -> bool {
    type_object(value.type_id())
        .lookup(c"__next__")
        .is_ok_and(|found| found.is_some())
}

/// Write `object`. `kept` is a list that lives as long as `memo`.
pub fn write(
    object: Obj,
    protocol: i64,
    fix_imports: bool,
    pickler: Option<Obj>,
    memo: &mut Memo,
    kept: Obj,
) -> PyResult<Vec<u8>> {
    debug_assert!((0..=HIGHEST_PROTOCOL).contains(&protocol));
    let find = |name| pickler.map_or(Ok(None), |pickler| pickler.lookup(name));
    let persistent_id = find(c"persistent_id")?;
    let held_id = Kept::build(&persistent_id.map_or(Py::None, Obj::to_py))?;
    let reducer_override = find(c"reducer_override")?;
    let held_reducer = Kept::build(&reducer_override.map_or(Py::None, Obj::to_py))?;
    let dispatch_table = find(c"dispatch_table")?;
    let held_table = Kept::build(&dispatch_table.map_or(Py::None, Obj::to_py))?;
    let is_fast = match find(c"fast")? {
        Some(fast) => fast.truthy()?,
        None => false,
    };
    let mut writer = Writer {
        protocol,
        fix_imports,
        output: Vec::new(),
        is_framing: false,
        frame_start: None,
        memo,
        kept,
        is_fast,
        hooks: Hooks {
            persistent_id: persistent_id.map(|_| held_id.get()),
            reducer_override: reducer_override.map(|_| held_reducer.get()),
            dispatch_table: dispatch_table.map(|_| held_table.get()),
        },
        tasks: Vec::new(),
        pending: Roots::new(),
        depth: 0,
    };
    writer.run(object)
}

impl Writer<'_> {
    fn run(&mut self, object: Obj) -> PyResult<Vec<u8>> {
        if self.protocol >= 2 {
            let version = u8::try_from(self.protocol).unwrap_or(0);
            self.output.extend([0x80, version]);
            self.is_framing = self.protocol >= 4;
        }
        self.schedule(Task::Save, object);
        while let Some(task) = self.tasks.pop() {
            let position = self.pending.len().saturating_sub(1);
            let Some(value) = self.pending.get(position) else {
                break;
            };
            let value = Kept::new(value);
            self.pending.truncate(position);
            self.step(task, value.get())?;
        }
        self.put(b".");
        self.close_frame();
        Ok(std::mem::take(&mut self.output))
    }

    fn schedule(&mut self, task: Task, value: Obj) {
        self.pending.push(&value);
        self.tasks.push(task);
    }

    fn step(&mut self, task: Task, value: Obj) -> PyResult<()> {
        match task {
            Task::Save => self.save(value, true),
            Task::SaveId => self.save(value, false),
            Task::Write(code) => {
                self.put(&[code]);
                Ok(())
            }
            Task::EndTuple(length) => {
                self.end_tuple(value, length);
                Ok(())
            }
            Task::EndFrozenSet => {
                if let Some(position) = self.position(value) {
                    self.put(b"1");
                    self.put_get(position);
                } else {
                    self.put(b"\x91");
                    self.remember(value);
                }
                Ok(())
            }
            Task::List(next, open) => self.save_list_items(value, next, open),
            Task::Pairs(open) => self.save_pairs(value, open),
            Task::Names(next, open) => self.save_names(value, next, open),
            Task::Members(next, open) => self.save_members(value, next, open),
            Task::Items(open) => self.save_items(value, open),
            Task::PairItems(open) => self.save_pair_items(value, open),
            Task::Remember(skipped) => {
                if let Some(position) = self.position(value) {
                    self.put(b"0");
                    self.put_get(position);
                    let left = self.tasks.len().saturating_sub(skipped);
                    self.tasks.truncate(left);
                    self.pending.truncate(c_int::try_from(left).unwrap_or(0));
                } else {
                    self.remember(value);
                }
                Ok(())
            }
            Task::Leave(levels) => {
                self.depth = self.depth.saturating_sub(levels);
                Ok(())
            }
        }
    }

    // Output

    fn put(&mut self, bytes: &[u8]) {
        if self.is_framing && self.frame_start.is_none() {
            self.frame_start = Some(self.output.len());
            self.output.extend([0; FRAME_HEADER]);
        }
        self.output.extend_from_slice(bytes);
    }

    fn close_frame(&mut self) {
        let Some(start) = self.frame_start.take() else {
            return;
        };
        let content = start.saturating_add(FRAME_HEADER);
        let length = self.output.len().saturating_sub(content);
        if length < FRAME_MINIMUM {
            self.output.drain(start..content);
            return;
        }
        let mut header = [0x95; FRAME_HEADER];
        let size = u64::try_from(length).unwrap_or(u64::MAX).to_le_bytes();
        for (target, byte) in header.iter_mut().skip(1).zip(size) {
            *target = byte;
        }
        if let Some(target) = self.output.get_mut(start..content) {
            target.copy_from_slice(&header);
        }
    }

    /// End a frame that is long enough.
    fn boundary(&mut self) {
        if self.frame_start.is_some_and(|start| {
            self.output.len().saturating_sub(start) >= FRAME_TARGET.saturating_add(FRAME_HEADER)
        }) {
            self.close_frame();
        }
    }

    /// Write data with its instruction. Large data stays outside of frames.
    fn put_payload(&mut self, header: &[u8], payload: &[u8]) {
        let is_framing = self.is_framing;
        if payload.len() >= FRAME_TARGET {
            self.close_frame();
            self.is_framing = false;
        }
        self.put(header);
        self.put(payload);
        self.is_framing = is_framing;
    }

    // Memo

    fn identity(value: Obj) -> Identity {
        if let Some(names) = Names::read(value) {
            // Each `vars(x)` is a new value here and the same dict in CPython.
            return Identity::Names(address(&names.owner()));
        }
        match address(&value) {
            0 if value.is_str() => Identity::Text(value.str_bytes().unwrap_or_default()),
            0 if value.is_bytes() => Identity::Bytes(value.bytes().unwrap_or_default()),
            0 if value.is(ffi::py_PredefinedType_tp_nativefunc) => {
                // SAFETY: a native function holds the address of its code, which
                // fills these bytes.
                Identity::Function(unsafe { (*value.raw()).__bindgen_anon_1._i64 })
            }
            0 if reduce::is_complex(value) => {
                // SAFETY: a complex number holds its two parts in these bytes.
                Identity::Complex(unsafe { (*value.raw()).__bindgen_anon_1._chars })
            }
            0 => Identity::Only(value.type_id()),
            address => Identity::Address(address),
        }
    }

    fn position(&self, value: Obj) -> Option<usize> {
        self.memo.positions.get(&Self::identity(value)).copied()
    }

    fn remember(&mut self, value: Obj) {
        if !self.is_fast {
            append(&self.kept, &value);
            self.remember_identity(Self::identity(value));
        }
    }

    fn remember_identity(&mut self, identity: Identity) {
        if self.is_fast {
            return;
        }
        let position = self.memo.positions.len();
        self.memo.positions.insert(identity, position);
        if self.protocol >= 4 {
            self.put(b"\x94");
        } else {
            self.put_position(position, b"p", b'q', b'r');
        }
    }

    fn put_get(&mut self, position: usize) {
        self.put_position(position, b"g", b'h', b'j');
    }

    fn put_position(&mut self, position: usize, text: &[u8], short: u8, long: u8) {
        if self.protocol == 0 {
            self.put(text);
            self.put(format!("{position}\n").as_bytes());
        } else if let Ok(position) = u8::try_from(position) {
            self.put(&[short, position]);
        } else {
            self.put(&[long]);
            self.put(&length_4(position));
        }
    }

    // Values

    /// Write a value without items of its own.
    fn save_scalar(&mut self, value: Obj) -> PyResult<bool> {
        if value.is_none() {
            self.put(b"N");
        } else if let Some(value) = value.value().boolean() {
            self.put(match (self.protocol >= 2, value) {
                (true, true) => b"\x88",
                (true, false) => b"\x89",
                (false, true) => b"I01\n",
                (false, false) => b"I00\n",
            });
        } else if let Some(value) = value.value().integer() {
            self.save_integer(value);
        } else if value.is(ffi::py_PredefinedType_tp_float) {
            let number = value.float()?;
            if self.protocol > 0 {
                self.put(b"G");
                self.put(&number.to_be_bytes());
            } else {
                let text = repr(value)?;
                self.put(format!("F{text}\n").as_bytes());
            }
        } else if value.is_str() {
            if let Some(position) = self.position(value) {
                self.put_get(position);
            } else {
                self.save_text(value);
            }
        } else if value.is_bytes() && self.protocol >= 3 {
            if let Some(position) = self.position(value) {
                self.put_get(position);
            } else {
                self.save_bytes(value);
            }
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn save_integer(&mut self, value: i64) {
        let bytes = value.to_le_bytes();
        let [first, second, third, fourth, ..] = bytes;
        if i32::try_from(value).is_ok() {
            if self.protocol == 0 {
                self.put(format!("I{value}\n").as_bytes());
            } else if u8::try_from(value).is_ok() {
                self.put(&[b'K', first]);
            } else if u16::try_from(value).is_ok() {
                self.put(&[b'M', first, second]);
            } else {
                self.put(&[b'J', first, second, third, fourth]);
            }
        } else if self.protocol >= 2 {
            let digits = integer_bytes(value);
            self.put(&[0x8a, u8::try_from(digits.len()).unwrap_or(8)]);
            self.put(&digits);
        } else {
            self.put(format!("L{value}L\n").as_bytes());
        }
    }

    fn save_text(&mut self, value: Obj) {
        let text = value.str_bytes().unwrap_or_default();
        if self.protocol == 0 {
            self.put(b"V");
            let escaped = escape(&text);
            self.put(&escaped);
            self.put(b"\n");
        } else if let (true, Ok(length)) = (self.protocol >= 4, u8::try_from(text.len())) {
            self.put_payload(&[0x8c, length], &text);
        } else {
            let mut header = vec![b'X'];
            header.extend(length_4(text.len()));
            self.put_payload(&header, &text);
        }
        self.remember(value);
    }

    fn save_bytes(&mut self, value: Obj) {
        let bytes = value.bytes().unwrap_or_default();
        if let Ok(length) = u8::try_from(bytes.len()) {
            self.put_payload(&[b'C', length], &bytes);
        } else {
            let mut header = vec![b'B'];
            header.extend(length_4(bytes.len()));
            self.put_payload(&header, &bytes);
        }
        self.remember(value);
    }

    /// Protocols before 3 have no bytes, so a call encodes them from text.
    fn save_encoded_bytes(&mut self, value: Obj) -> PyResult<()> {
        let bytes = value.bytes().unwrap_or_default();
        if bytes.is_empty() {
            let class = type_object(predefined_type(ffi::py_PredefinedType_tp_bytes));
            let result = Kept::build(&Py::Tuple(vec![class.to_py(), Py::Tuple(Vec::new())]))?;
            return self.save_reduced(result.get(), Some(value));
        }
        if let Some(position) = self.memo.positions.get(&Identity::Encode).copied() {
            self.put_get(position);
        } else {
            self.put(b"c_codecs\nencode\n");
            self.remember_identity(Identity::Encode);
        }
        let text: String = bytes.into_iter().map(char::from).collect();
        let arguments = Kept::build(&Py::Tuple(vec![Py::from(text), Py::from("latin1")]))?;
        self.schedule(Task::Remember(0), value);
        self.schedule(Task::Write(b'R'), value);
        self.schedule(Task::Save, arguments.get());
        Ok(())
    }

    fn enter(&mut self, levels: usize, value: Obj) -> PyResult<()> {
        self.depth = self.depth.saturating_add(levels);
        if self.depth > MAXIMUM_DEPTH {
            return Err(raise_named(
                c"RecursionError",
                &[Py::from(
                    "maximum recursion depth exceeded while pickling an object",
                )],
            ));
        }
        self.schedule(Task::Leave(levels), value);
        Ok(())
    }

    /// Whether an item can be written at once, which most items can.
    fn save_item(&mut self, value: Obj) -> PyResult<bool> {
        if self.hooks.persistent_id.is_some() {
            return Ok(false);
        }
        self.boundary();
        self.save_scalar(value)
    }

    fn save(&mut self, value: Obj, has_id: bool) -> PyResult<()> {
        self.boundary();
        if let (true, Some(hook)) = (has_id, self.hooks.persistent_id) {
            let id = hook.call(&[value.to_py()])?;
            if !id.is_none() {
                return self.save_persistent_id(id);
            }
        }
        if self.save_scalar(value)? {
            return Ok(());
        }
        if let Some(position) = self.position(value) {
            self.put_get(position);
            return Ok(());
        }
        if value.is_bytes() {
            return self.save_encoded_bytes(value);
        }
        if value.is(ffi::py_PredefinedType_tp_tuple) {
            self.enter(1, value)?;
            return self.save_tuple(value);
        }
        if value.is(ffi::py_PredefinedType_tp_list) {
            self.enter(2, value)?;
            self.put(if self.protocol > 0 { b"]" } else { b"(l" });
            self.remember(value);
            if self.protocol == 0 {
                return self.save_iterator(value, Task::Items(0));
            }
            self.schedule(Task::List(0, 0), value);
            return Ok(());
        }
        if value.is(ffi::py_PredefinedType_tp_dict) || value.is(ffi::py_PredefinedType_tp_namedict)
        {
            self.enter(2, value)?;
            return self.save_dict(value);
        }
        if is_exactly(value, c"set") || is_exactly(value, c"frozenset") {
            self.enter(1, value)?;
            return self.save_set(value);
        }
        if bytearray::is_bytearray(value.value()) && is_exactly(value, c"bytearray") {
            return self.save_bytearray(value);
        }
        self.enter(1, value)?;
        self.save_object(value)
    }

    fn save_persistent_id(&mut self, id: Obj) -> PyResult<()> {
        if self.protocol > 0 {
            self.schedule(Task::Write(b'Q'), id);
            self.schedule(Task::SaveId, id);
            return Ok(());
        }
        let text = id.str()?.str_bytes().unwrap_or_default();
        if !text.is_ascii() {
            return Err(error("persistent IDs in protocol 0 must be ASCII strings"));
        }
        self.put(b"P");
        self.put(&text);
        self.put(b"\n");
        Ok(())
    }

    // Containers

    fn save_tuple(&mut self, value: Obj) -> PyResult<()> {
        let items = value.sequence().unwrap_or_default();
        if items.is_empty() {
            self.put(if self.protocol > 0 { b")" } else { b"(t" });
            return Ok(());
        }
        if self.protocol < 2 || items.len() > 3 {
            self.put(b"(");
        }
        self.schedule(Task::EndTuple(items.len()), value);
        // Items at the start that need no task keep the stack of tasks short.
        let mut start = 0_usize;
        for item in &items {
            if !self.save_item(*item)? {
                break;
            }
            start = start.saturating_add(1);
        }
        for item in items.iter().skip(start).rev() {
            self.schedule(Task::Save, *item);
        }
        Ok(())
    }

    fn end_tuple(&mut self, value: Obj, length: usize) {
        let is_short = self.protocol >= 2 && length <= 3;
        if let Some(position) = self.position(value) {
            // The tuple contains itself, and its items wrote it already.
            if is_short {
                self.put(&vec![b'0'; length]);
            } else if self.protocol > 0 {
                self.put(b"1");
            } else {
                self.put(&vec![b'0'; length.saturating_add(1)]);
            }
            self.put_get(position);
            return;
        }
        self.put(match (is_short, length) {
            (true, 1) => b"\x85",
            (true, 2) => b"\x86",
            (true, _) => b"\x87",
            _ => b"t",
        });
        self.remember(value);
    }

    /// Start or end a batch. Whether there is another item to write.
    fn batch(&mut self, length: usize, next: usize, open: &mut usize, end: u8) -> bool {
        if *open == BATCH || (*open > 0 && next >= length) {
            self.put(&[end]);
            *open = 0;
        }
        if next >= length {
            return false;
        }
        if *open == 0 {
            self.put(b"(");
        }
        *open = open.saturating_add(1);
        true
    }

    fn save_list_items(&mut self, list: Obj, mut next: usize, mut open: usize) -> PyResult<()> {
        if next == 0
            && list.item(1).is_none()
            && let Some(item) = list.item(0)
        {
            self.schedule(Task::Write(b'a'), item);
            self.schedule(Task::Save, item);
            return Ok(());
        }
        loop {
            let length = if list.item(next).is_some() {
                next.saturating_add(1)
            } else {
                next
            };
            if !self.batch(length, next, &mut open, b'e') {
                return Ok(());
            }
            let Some(item) = list.item(next) else {
                return Ok(());
            };
            next = next.saturating_add(1);
            if !self.save_item(item)? {
                self.schedule(Task::List(next, open), list);
                self.schedule(Task::Save, item);
                return Ok(());
            }
        }
    }

    fn save_dict(&mut self, value: Obj) -> PyResult<()> {
        self.put(if self.protocol > 0 { b"}" } else { b"(d" });
        self.remember(value);
        let names = Names::read(value);
        if self.protocol == 0 && names.is_none() {
            let items = Kept::new(value.call_method(c"items", &[])?);
            return self.save_iterator(items.get(), Task::PairItems(0));
        }
        let pairs = names.map_or_else(|| entries(&value), |names| Ok(names.entries()))?;
        if self.protocol > 0
            && let [(key, item)] = pairs.as_slice()
        {
            self.schedule(Task::Write(b's'), *item);
            self.schedule(Task::Save, *item);
            self.schedule(Task::Save, *key);
            return Ok(());
        }
        // No program runs until the first item that needs a task.
        let mut open = 0;
        for (index, (key, item)) in pairs.iter().enumerate() {
            self.open_pair(&mut open);
            let has_key = self.save_item(*key)?;
            if has_key && self.save_item(*item)? {
                self.close_pair();
                continue;
            }
            let next = index.saturating_add(1);
            if names.is_some() {
                let rest = Roots::new();
                rest.push(&value);
                for (name, _) in &pairs {
                    rest.push(name);
                }
                self.schedule(Task::Names(next, open), rest.list());
            } else {
                let item = Kept::new(*item);
                let items = Kept::new(value.call_method(c"items", &[])?);
                self.save_iterator(items.get(), Task::Pairs(open))?;
                let last = self.pending.len().saturating_sub(1);
                if let Some(rest) = self.pending.get(last) {
                    for _ in 0..next {
                        rest.next()?;
                    }
                }
                drop(item);
            }
            self.schedule_rest_of_pair(*key, *item, has_key);
            return Ok(());
        }
        self.end_pairs(open);
        Ok(())
    }

    /// Start an item of a dictionary, in a new batch if the last one is full.
    fn open_pair(&mut self, open: &mut usize) {
        if self.protocol == 0 {
            return;
        }
        if *open == BATCH {
            self.put(b"u");
            *open = 0;
        }
        if *open == 0 {
            self.put(b"(");
        }
        *open = open.saturating_add(1);
    }

    /// End an item: protocol 0 has no batches.
    fn close_pair(&mut self) {
        if self.protocol == 0 {
            self.put(b"s");
        }
    }

    fn end_pairs(&mut self, open: usize) {
        if open == BATCH {
            // CPython notices the end only after it started another batch.
            self.put(b"u(");
        }
        if open > 0 {
            self.put(b"u");
        }
    }

    fn schedule_rest_of_pair(&mut self, key: Obj, item: Obj, has_key: bool) {
        if self.protocol == 0 {
            self.schedule(Task::Write(b's'), item);
        }
        self.schedule(Task::Save, item);
        if !has_key {
            self.schedule(Task::Save, key);
        }
    }

    fn save_pairs(&mut self, iterator: Obj, mut open: usize) -> PyResult<()> {
        while let Some(pair) = Self::next_pair(iterator)? {
            let pair = Kept::new(pair);
            let (Some(key), Some(item)) = (pair.get().item(0), pair.get().item(1)) else {
                break;
            };
            self.open_pair(&mut open);
            let has_key = self.save_item(key)?;
            if has_key && self.save_item(item)? {
                continue;
            }
            self.schedule(Task::Pairs(open), iterator);
            self.schedule_rest_of_pair(key, item, has_key);
            return Ok(());
        }
        self.end_pairs(open);
        Ok(())
    }

    fn save_names(&mut self, rest: Obj, mut next: usize, mut open: usize) -> PyResult<()> {
        let length = rest.sequence().unwrap_or_default().len().saturating_sub(1);
        let Some(names) = rest.item(0).and_then(Names::read) else {
            return Ok(());
        };
        loop {
            next = next.saturating_add(1);
            let Some(name) = rest.item(next) else {
                names.check_length(length)?;
                self.end_pairs(open);
                return Ok(());
            };
            let value = Kept::new(names.value(name)?);
            self.open_pair(&mut open);
            let has_name = self.save_item(name)?;
            if has_name && self.save_item(value.get())? {
                self.close_pair();
                continue;
            }
            self.schedule(Task::Names(next, open), rest);
            self.schedule_rest_of_pair(name, value.get(), has_name);
            return Ok(());
        }
    }

    fn save_set(&mut self, value: Obj) -> PyResult<()> {
        let list = type_object(predefined_type(ffi::py_PredefinedType_tp_list));
        let members = Kept::new(list.call(&[value.to_py()])?);
        if self.protocol < 4 {
            let class = type_object(value.type_id());
            let parts = vec![class.to_py(), Py::Tuple(vec![members.get().to_py()])];
            let result = Kept::build(&Py::Tuple(parts))?;
            return self.save_reduced(result.get(), Some(value));
        }
        if is_exactly(value, c"set") {
            self.put(b"\x8f");
            self.remember(value);
            self.schedule(Task::Members(0, 0), members.get());
            return Ok(());
        }
        self.put(b"(");
        self.schedule(Task::EndFrozenSet, value);
        for member in members.get().sequence().unwrap_or_default().iter().rev() {
            self.schedule(Task::Save, *member);
        }
        Ok(())
    }

    fn save_members(&mut self, members: Obj, mut next: usize, mut open: usize) -> PyResult<()> {
        loop {
            let length = if members.item(next).is_some() {
                next.saturating_add(1)
            } else {
                next
            };
            // The last batch may be empty, but never the only one.
            if !self.batch(length, next, &mut open, 0x90) {
                if next > 0 && next.is_multiple_of(BATCH) {
                    self.put(b"(\x90");
                }
                return Ok(());
            }
            let Some(item) = members.item(next) else {
                return Ok(());
            };
            next = next.saturating_add(1);
            if !self.save_item(item)? {
                self.schedule(Task::Members(next, open), members);
                self.schedule(Task::Save, item);
                return Ok(());
            }
        }
    }

    fn save_bytearray(&mut self, value: Obj) -> PyResult<()> {
        let bytes = value.bytes_like()?;
        if self.protocol >= 5 {
            let mut header = vec![0x96];
            header.extend(u64::try_from(bytes.len()).unwrap_or(0).to_le_bytes());
            self.put_payload(&header, &bytes);
            self.remember(value);
            return Ok(());
        }
        let arguments = if bytes.is_empty() {
            Vec::new()
        } else {
            vec![Py::Bytes(bytes)]
        };
        let class = type_object(value.type_id());
        let result = Kept::build(&Py::Tuple(vec![class.to_py(), Py::Tuple(arguments)]))?;
        self.enter(1, value)?;
        self.save_reduced(result.get(), Some(value))
    }

    fn save_iterator(&mut self, iterable: Obj, task: Task) -> PyResult<()> {
        let iterator = builtin(c"iter").ok_or_else(|| type_error("iter() is missing"))?;
        let iterator = iterator.call(&[iterable.to_py()])?;
        self.schedule(task, iterator);
        Ok(())
    }

    /// Items of an iterator, for a new object that is a kind of list.
    fn save_items(&mut self, iterator: Obj, open: usize) -> PyResult<()> {
        if open == BATCH {
            self.put(b"e");
            self.schedule(Task::Items(0), iterator);
            return Ok(());
        }
        let Some(item) = iterator.next()? else {
            if open > 0 {
                self.put(b"e");
            }
            return Ok(());
        };
        let item = Kept::new(item);
        if self.protocol == 0 {
            self.schedule(Task::Items(0), iterator);
            self.schedule(Task::Write(b'a'), item.get());
            self.schedule(Task::Save, item.get());
            return Ok(());
        }
        if open > 0 {
            self.schedule(Task::Items(open.saturating_add(1)), iterator);
            self.schedule(Task::Save, item.get());
            return Ok(());
        }
        if let Some(second) = iterator.next()? {
            self.put(b"(");
            self.schedule(Task::Items(2), iterator);
            self.schedule(Task::Save, second);
        } else {
            self.schedule(Task::Write(b'a'), item.get());
        }
        self.schedule(Task::Save, item.get());
        Ok(())
    }

    fn next_pair(iterator: Obj) -> PyResult<Option<Obj>> {
        let Some(pair) = iterator.next()? else {
            return Ok(None);
        };
        if pair.is(ffi::py_PredefinedType_tp_tuple)
            && pair.item(1).is_some()
            && pair.item(2).is_none()
        {
            return Ok(Some(pair));
        }
        Err(type_error("dict items iterator must return 2-tuples"))
    }

    fn schedule_pair(&mut self, pair: Obj) {
        if let (Some(key), Some(item)) = (pair.item(0), pair.item(1)) {
            self.schedule(Task::Save, item);
            self.schedule(Task::Save, key);
        }
    }

    /// The same as `save_items` for a kind of dictionary.
    fn save_pair_items(&mut self, iterator: Obj, open: usize) -> PyResult<()> {
        if open == BATCH {
            self.put(b"u");
            self.schedule(Task::PairItems(0), iterator);
            return Ok(());
        }
        let Some(pair) = Self::next_pair(iterator)? else {
            if open > 0 {
                self.put(b"u");
            }
            return Ok(());
        };
        let pair = Kept::new(pair);
        if self.protocol == 0 {
            self.schedule(Task::PairItems(0), iterator);
            self.schedule(Task::Write(b's'), pair.get());
        } else if open > 0 {
            self.schedule(Task::PairItems(open.saturating_add(1)), iterator);
        } else if let Some(second) = Self::next_pair(iterator)? {
            self.put(b"(");
            self.schedule(Task::PairItems(2), iterator);
            self.schedule_pair(second);
        } else {
            self.schedule(Task::Write(b's'), pair.get());
        }
        self.schedule_pair(pair.get());
        Ok(())
    }

    // Objects

    fn save_object(&mut self, value: Obj) -> PyResult<()> {
        if let Some(hook) = self.hooks.reducer_override {
            let result = Kept::new(hook.call(&[value.to_py()])?);
            let is_missing = result
                .get()
                .value()
                .is_type(ffi::py_PredefinedType_tp_NotImplementedType);
            if !is_missing {
                return self.save_result(result.get(), value);
            }
        }
        if value.as_type().is_some() {
            return self.save_type(value);
        }
        if value.is(ffi::py_PredefinedType_tp_function) {
            return self.save_global(value, None);
        }
        if value.type_name() == "_WideInteger" {
            return self.save_wide_integer(value);
        }
        let reducer = match self.hooks.dispatch_table {
            Some(table) => reduce::look_up(table, value)?,
            None => reduce::registered(value)?,
        };
        let result = match reducer {
            Some(reducer) => reducer.call(&[value.to_py()])?,
            None => reduce::reduce(value, self.protocol)?,
        };
        let result = Kept::new(result);
        self.save_result(result.get(), value)
    }

    fn save_result(&mut self, result: Obj, value: Obj) -> PyResult<()> {
        if result.is_str() {
            return self.save_global(value, Some(result));
        }
        if !result.is(ffi::py_PredefinedType_tp_tuple) {
            return Err(error("__reduce__ must return a string or tuple"));
        }
        self.save_reduced(result, Some(value))
    }

    /// Write a number of more than 64 bits, which has its digits in base 16.
    fn save_wide_integer(&mut self, value: Obj) -> PyResult<()> {
        let digits = value.attribute(c"digits")?.string().unwrap_or_default();
        let number = u128::from_str_radix(&digits, 16)
            .map_err(|_| error("a number of up to 128 bits is required"))?;
        if self.protocol < 2 {
            self.put(format!("L{number}L\n").as_bytes());
            return Ok(());
        }
        let mut bytes = number.to_le_bytes().to_vec();
        while bytes.last() == Some(&0) {
            bytes.pop();
        }
        if bytes.last().is_some_and(|last| *last >= 0x80) {
            // A higher bit would be the sign.
            bytes.push(0);
        }
        self.put(&[0x8a, u8::try_from(bytes.len()).unwrap_or(0)]);
        self.put(&bytes);
        Ok(())
    }

    fn save_type(&mut self, class: Obj) -> PyResult<()> {
        let value = match class
            .as_type()
            .map(py_api::type_name)
            .unwrap_or_default()
            .as_str()
        {
            "NoneType" => Py::None,
            "ellipsis" => builtin(c"Ellipsis").map_or(Py::None, Obj::to_py),
            "NotImplementedType" => builtin(c"NotImplemented").map_or(Py::None, Obj::to_py),
            _ => return self.save_global(class, None),
        };
        let maker = type_object(predefined_type(ffi::py_PredefinedType_tp_type));
        let result = Kept::build(&Py::Tuple(vec![maker.to_py(), Py::Tuple(vec![value])]))?;
        self.save_reduced(result.get(), Some(class))
    }

    /// Write a class or function as the module and name to find it.
    fn save_global(&mut self, value: Obj, name: Option<Obj>) -> PyResult<()> {
        let native = if is_native(value)? {
            place_of_native(value)?
        } else {
            None
        };
        let native = match native {
            Some((module_name, name)) => {
                Kept::build(&Py::Tuple(vec![module_name.to_py(), name.to_py()]))?
            }
            None => Kept::build(&Py::None)?,
        };
        let name = match native.get().item(1).or(name) {
            Some(name) => name,
            None => match value.lookup(c"__qualname__")? {
                Some(name) => name,
                None => value.attribute(c"__name__")?,
            },
        };
        let name = Kept::new(name);
        let path = name.get().string().unwrap_or_default();
        if path.split('.').any(|part| part == "<locals>") {
            let message = format!("Can't get local object {}", repr(name.get())?);
            return Err(raise_named(c"AttributeError", &[Py::from(message)]));
        }
        let module_name = Kept::new(match native.get().item(0) {
            Some(module_name) => module_name,
            None => module_of(value, &path)?,
        });
        let module_text = module_name.get().str()?.string().unwrap_or_default();
        let missing = predefined_type(ffi::py_PredefinedType_tp_ImportError);
        let (place, own_path) = to_this_runtime(&module_text, &path);
        let found = CString::new(place).ok().map_or(Ok(None), |name| {
            attempt(missing, || reduce::import_module(&name))
        })?;
        let Some(found) = found else {
            return Err(error(&format!(
                "Can't pickle {}: import of module {} failed",
                repr(value)?,
                repr(module_name.get())?
            )));
        };
        let found = Kept::new(found);
        let Some(target) = follow(found.get(), &own_path)? else {
            return Err(error(&format!(
                "Can't pickle {}: attribute lookup {path} on {module_text} failed",
                repr(value)?
            )));
        };
        if !is_same(target, value) {
            return Err(error(&format!(
                "Can't pickle {}: it's not the same object as {module_text}.{path}",
                repr(value)?
            )));
        }
        if self.protocol >= 2 && self.save_extension(module_name.get(), name.get())? {
            return Ok(());
        }
        if self.protocol >= 4 {
            self.schedule(Task::Remember(0), value);
            self.schedule(Task::Write(0x93), value);
            self.schedule(Task::Save, name.get());
            self.schedule(Task::Save, module_name.get());
            return Ok(());
        }
        let mut names = path.split('.');
        let first = names.next().unwrap_or_default().to_owned();
        let inner: Vec<&str> = names.collect();
        if inner.is_empty() {
            self.put_global(&module_text, &first)?;
            self.remember(value);
            return Ok(());
        }
        // These protocols have no names with dots, so `getattr()` follows them.
        let getattr = builtin(c"getattr").ok_or_else(|| type_error("getattr() is missing"))?;
        for _ in &inner {
            self.save_function(getattr, "getattr")?;
            if self.protocol < 2 {
                self.put(b"(");
            }
        }
        self.put_global(&module_text, &first)?;
        self.schedule(Task::Remember(0), value);
        for name in inner.iter().rev() {
            let name = Kept::new(new_text(name.as_bytes().to_vec())?);
            self.schedule(Task::Write(b'R'), value);
            let end = if self.protocol < 2 { b't' } else { 0x86 };
            self.schedule(Task::Write(end), value);
            self.schedule(Task::Save, name.get());
        }
        Ok(())
    }

    /// Write a function of `builtins`.
    fn save_function(&mut self, function: Obj, name: &str) -> PyResult<()> {
        if let Some(position) = self.position(function) {
            self.put_get(position);
        } else {
            self.put_global("builtins", name)?;
            self.remember(function);
        }
        Ok(())
    }

    fn put_global(&mut self, module_text: &str, path: &str) -> PyResult<()> {
        let (mut module_text, mut path) = (module_text.to_owned(), path.to_owned());
        if self.fix_imports && self.protocol < 3 {
            (module_text, path) = to_python_2(&module_text, &path);
        }
        if self.protocol < 3 && !(module_text.is_ascii() && path.is_ascii()) {
            return Err(error(&format!(
                "can't pickle global identifier '{module_text}.{path}' using pickle protocol {}",
                self.protocol
            )));
        }
        self.put(format!("c{module_text}\n{path}\n").as_bytes());
        Ok(())
    }

    /// Write the number that `copyreg.add_extension()` gave to a name.
    fn save_extension(&mut self, module_name: Obj, name: Obj) -> PyResult<bool> {
        let Some(registry) =
            module(c"copyreg").and_then(|copyreg| copyreg.dict_attribute(c"_extension_registry"))
        else {
            return Ok(false);
        };
        let key = Py::Tuple(vec![module_name.to_py(), name.to_py()]);
        let code = registry.call_method(c"get", &[key])?;
        if code.is_none() {
            return Ok(false);
        }
        let code = code.index()?;
        if let Ok(code) = u8::try_from(code) {
            self.put(&[0x82, code]);
        } else if let Ok(code) = u16::try_from(code) {
            self.put(b"\x83");
            self.put(&code.to_le_bytes());
        } else {
            self.put(b"\x84");
            self.put(&i32::try_from(code).unwrap_or(0).to_le_bytes());
        }
        Ok(true)
    }

    /// Write the tuple from `__reduce__`. `value` is the object it stands for.
    fn save_reduced(&mut self, result: Obj, value: Option<Obj>) -> PyResult<()> {
        let parts = result.sequence().unwrap_or_default();
        if !(2..=6).contains(&parts.len()) {
            return Err(error(
                "tuple returned by __reduce__ must contain 2 through 6 elements",
            ));
        }
        // The tasks below hold only parts of the tuple.
        append(&self.kept, &result);
        let part = |index: usize| parts.get(index).copied().filter(|part| !part.is_none());
        let (Some(function), Some(arguments)) = (parts.first().copied(), parts.get(1).copied())
        else {
            return Ok(());
        };
        if !is_callable(function) {
            return Err(error(
                "first item of the tuple returned by __reduce__ must be callable",
            ));
        }
        if !arguments.is(ffi::py_PredefinedType_tp_tuple) {
            return Err(error(
                "second item of the tuple returned by __reduce__ must be a tuple",
            ));
        }
        let (state, items, pairs, setter) = (part(2), part(3), part(4), part(5));
        for (iterator, place) in [(items, "fourth"), (pairs, "fifth")] {
            if let Some(iterator) = iterator.filter(|iterator| !is_iterator(*iterator)) {
                return Err(error(&format!(
                    "{place} element of the tuple returned by __reduce__ must be an iterator, not {}",
                    iterator.type_name()
                )));
            }
        }
        if let Some(setter) = setter.filter(|setter| !is_callable(*setter)) {
            return Err(error(&format!(
                "sixth element of the tuple returned by __reduce__ must be a function, not {}",
                setter.type_name()
            )));
        }

        let before = self.tasks.len();
        if let Some(state) = state {
            if let (Some(setter), Some(value)) = (setter, value) {
                for code in [b'0', b'R', 0x86] {
                    self.schedule(Task::Write(code), value);
                }
                self.schedule(Task::Save, state);
                self.schedule(Task::Save, value);
                self.schedule(Task::Save, setter);
            } else {
                self.schedule(Task::Write(b'b'), state);
                self.schedule(Task::Save, state);
            }
        }
        if let Some(pairs) = pairs {
            self.schedule(Task::PairItems(0), pairs);
        }
        if let Some(items) = items {
            self.schedule(Task::Items(0), items);
        }
        if let Some(value) = value {
            let skipped = self.tasks.len().saturating_sub(before);
            self.schedule(Task::Remember(skipped), value);
        }
        self.save_call(function, arguments, value)
    }

    fn save_call(&mut self, function: Obj, arguments: Obj, value: Option<Obj>) -> PyResult<()> {
        let name = if self.protocol >= 2 {
            function.lookup(c"__name__")?.and_then(|name| name.string())
        } else {
            None
        };
        let parts = arguments.sequence().unwrap_or_default();
        match name.as_deref() {
            Some("__newobj_ex__") => self.save_new_object_with_names(&parts),
            Some("__newobj__") => {
                let Some((class, rest)) = parts.split_first() else {
                    return Err(error("__newobj__ arglist is empty"));
                };
                if class.as_type().is_none() {
                    return Err(error("args[0] from __newobj__ args is not a type"));
                }
                if let Some(value) = value
                    && !is_same(value.attribute(c"__class__")?, *class)
                {
                    return Err(error("args[0] from __newobj__ args has the wrong class"));
                }
                let rest = Kept::build(&Py::Tuple(rest.iter().map(|item| item.to_py()).collect()))?;
                self.schedule(Task::Write(0x81), *class);
                self.schedule(Task::Save, rest.get());
                self.schedule(Task::Save, *class);
                Ok(())
            }
            _ => {
                self.schedule(Task::Write(b'R'), function);
                self.schedule(Task::Save, arguments);
                self.schedule(Task::Save, function);
                Ok(())
            }
        }
    }

    fn save_new_object_with_names(&mut self, parts: &[Obj]) -> PyResult<()> {
        let [class, positional, named] = parts else {
            return Err(error(&format!(
                "length of the NEWOBJ_EX argument tuple must be exactly 3, not {}",
                parts.len()
            )));
        };
        for (is_right, place, kind, part) in [
            (class.as_type().is_some(), "first", "class", class),
            (
                positional.is(ffi::py_PredefinedType_tp_tuple),
                "second",
                "tuple",
                positional,
            ),
            (reduce::is_dict(*named), "third", "dict", named),
        ] {
            if !is_right {
                return Err(error(&format!(
                    "{place} item from NEWOBJ_EX argument tuple must be a {kind}, not {}",
                    part.type_name()
                )));
            }
        }
        if self.protocol >= 4 {
            self.schedule(Task::Write(0x92), *class);
            for part in [named, positional, class] {
                self.schedule(Task::Save, *part);
            }
            return Ok(());
        }
        // Older protocols have no such instruction: a call without arguments does it.
        let partial = import(c"copyreg")?.attribute(c"_new_with_names")?;
        let partial = partial.call(&[class.to_py(), positional.to_py(), named.to_py()])?;
        let partial = Kept::new(partial);
        let empty = Kept::build(&Py::Tuple(Vec::new()))?;
        self.schedule(Task::Write(b'R'), *class);
        self.schedule(Task::Save, empty.get());
        self.schedule(Task::Save, partial.get());
        Ok(())
    }
}

fn is_exactly(value: Obj, name: &'static std::ffi::CStr) -> bool {
    builtin(name).and_then(|class| class.as_type()) == Some(value.type_id())
}

/// Whether both are one object. Methods are made anew at each access.
fn is_same(left: Obj, right: Obj) -> bool {
    left.value().is_identical(right.value())
}

/// Follow a path of names.
fn follow(start: Obj, path: &str) -> PyResult<Option<Obj>> {
    let mut value = start;
    for part in path.split('.') {
        let Ok(name) = CString::new(part) else {
            return Ok(None);
        };
        let Some(found) = value.lookup(&name)? else {
            return Ok(None);
        };
        value = found;
    }
    Ok(Some(value))
}

/// The loaded modules and their names.
fn modules() -> PyResult<Obj> {
    let modules = Kept::new(import(c"sys")?.attribute(c"modules")?);
    let dict = type_object(predefined_type(ffi::py_PredefinedType_tp_dict));
    dict.call(&[modules.get().to_py()])
}

/// Whether a function is native code, also if it has a signature.
fn is_native(value: Obj) -> PyResult<bool> {
    if value.as_type().is_some() {
        return Ok(false);
    }
    let maker = type_object(predefined_type(ffi::py_PredefinedType_tp_type));
    let class = maker.call(&[value.to_py()])?;
    Ok(class
        .value()
        .is_type_object(ffi::py_PredefinedType_tp_nativefunc))
}

/// The module and the name of a function in native code. The engine only
/// guesses both, so this looks for the module or the built-in class that has
/// the function. A variable of the program that holds it does not count.
fn place_of_native(value: Obj) -> PyResult<Option<(Obj, Obj)>> {
    let builtins = Kept::build(&Py::from("builtins"))?;
    let Some(module) = module(c"builtins") else {
        return Ok(None);
    };
    if let Some(name) = public_name_of(value, module)? {
        return Ok(Some((builtins.get(), name)));
    }
    let classes = entries_of(module)?;
    for (class_name, class) in classes {
        let (Some(class_name), true) = (class_name.string(), class.as_type().is_some()) else {
            continue;
        };
        for (name, found) in entries_of(class)? {
            // A class can hold a method in a wrapper.
            if (is_same(found, value) || is_wrapped(found, value))
                && let Some(name) = name.string()
            {
                let path = new_text(format!("{class_name}.{name}").into_bytes())?;
                return Ok(Some((builtins.get(), path)));
            }
        }
    }
    let modules = Kept::new(modules()?);
    for (module_name, candidate) in entries(&modules.get())? {
        let is_public = module_name
            .string()
            .is_some_and(|name| name != "__main__" && !name.starts_with('_'));
        if !is_public || candidate.is_none() || candidate.lookup(c"__file__")?.is_some() {
            continue;
        }
        if let Some(name) = public_name_of(value, candidate)? {
            return Ok(Some((module_name, name)));
        }
    }
    Ok(None)
}

fn entries_of(owner: Obj) -> PyResult<Vec<(Obj, Obj)>> {
    let names = owner.lookup(c"__dict__")?.and_then(Names::read);
    Ok(names.map(Names::entries).unwrap_or_default())
}

/// Whether `found` is a static method around `value`.
fn is_wrapped(found: Obj, value: Obj) -> bool {
    // SAFETY: a static method has its function in the first slot.
    found.is(ffi::py_PredefinedType_tp_staticmethod)
        && is_same(unsafe { Obj::read(ffi::py_getslot(found.raw(), 0)) }, value)
}

fn public_name_of(value: Obj, owner: Obj) -> PyResult<Option<Obj>> {
    let found = entries_of(owner)?.into_iter().find(|(name, found)| {
        is_same(*found, value) && name.string().is_some_and(|name| !name.starts_with('_'))
    });
    Ok(found.map(|(name, _)| name))
}

/// The module of a class or function, or one that has it under `path`.
fn module_of(value: Obj, path: &str) -> PyResult<Obj> {
    if let Some(name) = value.lookup(c"__module__")?
        && !name.is_none()
    {
        return Ok(name);
    }
    let modules = Kept::new(modules()?);
    for (name, candidate) in entries(&modules.get())? {
        if name.string().is_some_and(|name| name == "__main__") || candidate.is_none() {
            continue;
        }
        if let Some(found) = follow(candidate, path)?
            && is_same(found, value)
        {
            return Ok(name);
        }
    }
    new_text(b"__main__".to_vec())
}

fn length_4(length: usize) -> [u8; 4] {
    // The engine has no value of more than 2 GiB.
    u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes()
}

/// The shortest two's complement form, low byte first.
fn integer_bytes(value: i64) -> Vec<u8> {
    let mut bytes = value.to_le_bytes().to_vec();
    while let [.., before, last] = bytes.as_slice() {
        let is_negative = *before >= 0x80;
        if (*last == 0 && !is_negative) || (*last == 0xff && is_negative) {
            bytes.pop();
        } else {
            break;
        }
    }
    bytes
}

/// The `raw-unicode-escape` form that keeps a string on one line.
fn escape(text: &[u8]) -> Vec<u8> {
    let mut escaped = Vec::with_capacity(text.len());
    for point in code_points(text) {
        match point {
            0 | 0x0a | 0x0d | 0x1a | 0x5c => {
                escaped.extend(format!("\\u{point:04x}").into_bytes());
            }
            0x100..=0xffff => escaped.extend(format!("\\u{point:04x}").into_bytes()),
            0x1_0000.. => escaped.extend(format!("\\U{point:08x}").into_bytes()),
            _ => escaped.push(u8::try_from(point).unwrap_or(b'?')),
        }
    }
    escaped
}

/// The code points of UTF-8 text, surrogates included.
fn code_points(text: &[u8]) -> Vec<u32> {
    let mut points: Vec<u32> = Vec::with_capacity(text.len());
    for byte in text {
        let byte = u32::from(*byte);
        match byte {
            0x80..=0xbf => {
                if let Some(last) = points.last_mut() {
                    *last = (*last << 6) | (byte & 0x3f);
                }
            }
            0xc0..=0xdf => points.push(byte & 0x1f),
            0xe0..=0xef => points.push(byte & 0x0f),
            0xf0.. => points.push(byte & 0x07),
            _ => points.push(byte),
        }
    }
    points
}

/// The error for a `Pickler` that cannot write now.
pub fn not_ready(message: &str) -> Raised {
    error(message)
}
