use std::ffi::{CStr, c_char, c_int};
use std::ptr;
use std::sync::atomic::{AtomicI16, Ordering};

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    Args, Kept, Obj, Py, PyResult, Raised, callback, type_error as type_failure,
    value_error as value_failure,
};
use crate::native::{
    Arguments, Callback, NativeModule, NativeModuleKind, NativeSignature, RootFrame, Value,
    bind_type_method, bind_type_signature, clear_exception, create_type, global_integer,
    return_value, stop_iteration, type_error, value_error,
};

unsafe extern "C" {
    fn py_iter(value: ffi::py_Ref) -> bool;
    fn py_next(value: ffi::py_Ref) -> c_int;
    fn py_bindstaticmethod(
        value_type: ffi::py_Type,
        name: *const c_char,
        callback: ffi::py_CFunction,
    );
}

static COUNT_TYPE: AtomicI16 = AtomicI16::new(0);
static CHAIN_TYPE: AtomicI16 = AtomicI16::new(0);
static REPEAT_TYPE: AtomicI16 = AtomicI16::new(0);

#[derive(Clone, Copy)]
#[repr(C)]
struct CountState {
    current: i64,
    step: i64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct RepeatState {
    times: i64,
}

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"count(start=0, step=1)",
        callback: count,
    },
    NativeSignature {
        signature: c"repeat(object, times=None)",
        callback: repeat,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"itertools",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    let count_type = create_type(module, c"count");
    COUNT_TYPE.store(count_type, Ordering::Release);
    bind_type_signature(count_type, c"__new__(cls, start=0, step=1)", count_new);
    bind_type_method(count_type, c"__iter__", iterator_self);
    bind_type_method(count_type, c"__next__", count_next);

    let repeat_type = create_type(module, c"repeat");
    REPEAT_TYPE.store(repeat_type, Ordering::Release);
    bind_type_method(repeat_type, c"__iter__", iterator_self);
    bind_type_method(repeat_type, c"__next__", repeat_next);

    let chain_type = iterator_type(module, c"chain", chain_new, chain_next);
    CHAIN_TYPE.store(chain_type, Ordering::Release);
    // SAFETY: the type is live, the name has static storage, and the callback
    // uses PocketPy's C ABI.
    unsafe {
        py_bindstaticmethod(
            chain_type,
            c"from_iterable".as_ptr(),
            Some(chain_from_iterable),
        );
    };
    iterator_type(module, c"islice", islice_new, islice_next);
    iterator_type(module, c"cycle", cycle_new, cycle_next);
    iterator_type(module, c"takewhile", takewhile_new, takewhile_next);
    iterator_type(module, c"dropwhile", dropwhile_new, dropwhile_next);
}

fn iterator_type(
    module: Value,
    name: &'static CStr,
    new: Callback,
    next: Callback,
) -> ffi::py_Type {
    let value_type = create_type(module, name);
    bind_type_method(value_type, c"__new__", new);
    bind_type_method(value_type, c"__iter__", iterator_self);
    bind_type_method(value_type, c"__next__", next);
    value_type
}

unsafe extern "C" fn count_new(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 3) {
        return false;
    }
    let Some((start, step)) = count_arguments(&arguments, 1) else {
        return false;
    };
    new_count(start, step)
}

unsafe extern "C" fn count(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(0, 2) {
        return false;
    }
    let Some((start, step)) = count_arguments(&arguments, 0) else {
        return false;
    };
    new_count(start, step)
}

fn count_arguments(arguments: &Arguments, offset: usize) -> Option<(i64, i64)> {
    let start = match arguments.get(offset) {
        Some(value) => value.integer().or_else(|| {
            type_error(c"count() arguments must be integers");
            None
        })?,
        None => 0,
    };
    let step = match arguments.get(offset.checked_add(1)?) {
        Some(value) => value.integer().or_else(|| {
            type_error(c"count() arguments must be integers");
            None
        })?,
        None => 1,
    };
    Some((start, step))
}

fn new_count(current: i64, step: i64) -> bool {
    let mut roots = RootFrame::new();
    let Some(instance) =
        roots.object_with_userdata(load_type(&COUNT_TYPE), -1, CountState { current, step })
    else {
        return value_error(c"count state is too large");
    };
    return_value(instance)
}

unsafe extern "C" fn iterator_self(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(value) = arguments.get(0) else {
        return type_error(c"missing iterator");
    };
    return_value(value)
}

unsafe extern "C" fn count_next(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(instance) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    // SAFETY: this method is bound only to objects created with `CountState`.
    let state = unsafe { &mut *instance.userdata::<CountState>() };
    let current = state.current;
    state.current = state.current.wrapping_add(state.step);
    return_value(global_integer(6, current))
}

unsafe extern "C" fn repeat(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 2) {
        return false;
    }
    let Some(value) = arguments.get(0) else {
        return type_error(c"missing repeat value");
    };
    let value = value.snapshot();
    let times = if let Some(candidate) = arguments.get(1)
        && !candidate.is_none()
    {
        let Ok(candidate) = candidate.cast_integer() else {
            return false;
        };
        candidate.max(0)
    } else {
        -1
    };

    let mut roots = RootFrame::new();
    let Some(instance) =
        roots.object_with_userdata(load_type(&REPEAT_TYPE), 1, RepeatState { times })
    else {
        return value_error(c"repeat state is too large");
    };
    instance.set_slot_snapshot(0, value);
    return_value(instance)
}

unsafe extern "C" fn repeat_next(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(instance) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return false;
    };
    // SAFETY: this method is bound only to objects created with `RepeatState`.
    let state = unsafe { &mut *instance.userdata::<RepeatState>() };
    if state.times == 0 {
        return stop_iteration();
    }
    if state.times > 0 {
        state.times = state.times.saturating_sub(1);
    }
    return_value(instance.slot(0))
}

fn load_type(value: &AtomicI16) -> ffi::py_Type {
    let value = value.load(Ordering::Acquire);
    assert_ne!(value, 0, "itertools type used before module initialization");
    value
}

// The iterators below read from another iterator. They keep it in their first
// slot, and `None` there once it is used up, so that it can be freed.

const SOURCE: c_int = 0;
/// A predicate, the inner iterator of `chain`, or the items `cycle` repeats.
const COMPANION: c_int = 1;

#[derive(Clone, Copy)]
#[repr(C)]
struct SliceState {
    /// How many items the source has given so far.
    taken: i64,
    /// The position of the next item to return.
    next: i64,
    /// The position to stop at, or `None` to read the source to its end.
    stop: Option<i64>,
    step: i64,
}

/// Create an iterator with two slots and `state` as its userdata.
fn new_iterator<T: Copy>(
    value_type: ffi::py_Type,
    source: Obj,
    companion: Obj,
    state: T,
) -> PyResult<Py> {
    const { assert!(align_of::<T>() <= 8, "PocketPy aligns userdata to 8 bytes") };
    let size = c_int::try_from(size_of::<T>())
        .map_err(|_| type_failure("the iterator state is too large"))?;
    // SAFETY: the return register is writable. PocketPy reserves two slots and
    // `size` bytes of userdata, and all of them are initialized here. Nothing
    // can collect the arguments before this function returns.
    unsafe {
        let userdata = ffi::py_newobject(ffi::py_retval(), value_type, 2, size);
        ptr::write(userdata.cast::<T>(), state);
        let created = Obj::read(ffi::py_retval());
        ffi::py_setslot(created.raw(), SOURCE, source.raw());
        ffi::py_setslot(created.raw(), COMPANION, companion.raw());
        Ok(created.to_py())
    }
}

fn slot(iterator: Obj, index: c_int) -> Obj {
    // SAFETY: the methods below are bound only to objects of `new_iterator`,
    // which have both slots.
    unsafe { Obj::read(ffi::py_getslot(iterator.raw(), index)) }
}

fn set_slot(iterator: Obj, index: c_int, value: Obj) {
    // SAFETY: as in `slot`; both values are initialized.
    unsafe { ffi::py_setslot(iterator.raw(), index, value.raw()) };
}

fn none() -> Obj {
    let mut value = std::mem::MaybeUninit::<ffi::py_TValue>::uninit();
    // SAFETY: `py_newnone` initializes the storage it is given.
    unsafe {
        ffi::py_newnone(value.as_mut_ptr());
        Obj::read(value.as_mut_ptr())
    }
}

fn iterate(value: Obj) -> PyResult<Obj> {
    let value = Kept::new(value);
    // SAFETY: the value is rooted while its `__iter__` runs, and success
    // initializes the return register.
    unsafe {
        if py_iter(value.get().raw()) {
            Ok(Obj::read(ffi::py_retval()))
        } else {
            Err(Raised)
        }
    }
}

/// The next item of the iterator in slot `index`, or `None` at its end. The
/// slot is `None` from then on.
fn advance(iterator: Obj, index: c_int) -> PyResult<Option<Obj>> {
    let source = Kept::new(slot(iterator, index));
    if source.get().is_none() {
        return Ok(None);
    }
    let current = source.get();
    // SAFETY: the source is rooted while its `__next__` runs.
    match unsafe { py_next(current.raw()) } {
        // SAFETY: success initializes the return register.
        1 => Ok(Some(unsafe { Obj::read(ffi::py_retval()) })),
        0 => {
            set_slot(iterator, index, none());
            Ok(None)
        }
        _ => Err(Raised),
    }
}

fn item_or_stop(item: Option<Obj>) -> PyResult<Py> {
    item.map_or_else(
        || {
            stop_iteration();
            Err(Raised)
        },
        |item| Ok(item.to_py()),
    )
}

/// The class to create and the number of arguments after it.
fn class_and_count(arguments: &Args) -> PyResult<(ffi::py_Type, usize)> {
    let class = arguments
        .get(0)?
        .as_type()
        .ok_or_else(|| type_failure("__new__() needs a class"))?;
    Ok((class, arguments.len().saturating_sub(1)))
}

fn wrong_count(name: &str, bound: &str, expected: usize, given: usize) -> Raised {
    let plural = if expected == 1 { "" } else { "s" };
    type_failure(&format!(
        "{name} expected {bound}{expected} argument{plural}, got {given}"
    ))
}

callback!(chain_new, |arguments| {
    let (class, count) = class_and_count(arguments)?;
    let sources = (1..=count)
        .map(|index| arguments.get(index).map(Obj::to_py))
        .collect::<PyResult<Vec<_>>>()?;
    let sources = Kept::build(&Py::Tuple(sources))?;
    let source = Kept::new(iterate(sources.get())?);
    new_iterator(class, source.get(), none(), ())
});

callback!(chain_from_iterable, |arguments| {
    if arguments.len() != 1 {
        return Err(type_failure(&format!(
            "chain.from_iterable() takes exactly one argument ({} given)",
            arguments.len()
        )));
    }
    let source = Kept::new(iterate(arguments.get(0)?)?);
    new_iterator(load_type(&CHAIN_TYPE), source.get(), none(), ())
});

callback!(chain_next, |arguments| {
    let chain = arguments.get(0)?;
    loop {
        if let Some(item) = advance(chain, COMPANION)? {
            return Ok(item.to_py());
        }
        let Some(iterable) = advance(chain, SOURCE)? else {
            return item_or_stop(None);
        };
        match iterate(iterable) {
            Ok(inner) => set_slot(chain, COMPANION, inner),
            Err(raised) => {
                set_slot(chain, SOURCE, none());
                return Err(raised);
            }
        }
    }
});

/// One of the numbers of `islice`; `None` for Python's `None`.
fn slice_index(value: Obj, minimum: i64, message: &str) -> PyResult<Option<i64>> {
    if value.is_none() {
        return Ok(None);
    }
    match value.index() {
        Ok(index) if index >= minimum => Ok(Some(index)),
        Ok(_) => Err(value_failure(message)),
        Err(Raised) => {
            clear_exception();
            Err(value_failure(message))
        }
    }
}

/// `CPython` tells -1, which is also its error value, from other negatives.
fn slice_stop(value: Obj) -> PyResult<Option<i64>> {
    match slice_index(value, i64::MIN, STOP_MESSAGE)? {
        Some(-1) => Err(value_failure(STOP_MESSAGE)),
        Some(stop) if stop < 0 => Err(value_failure(INDEX_MESSAGE)),
        stop => Ok(stop),
    }
}

const STOP_MESSAGE: &str =
    "Stop argument for islice() must be None or an integer: 0 <= x <= sys.maxsize.";
const INDEX_MESSAGE: &str =
    "Indices for islice() must be None or an integer: 0 <= x <= sys.maxsize.";
const STEP_MESSAGE: &str = "Step for islice() must be a positive integer or None.";

callback!(islice_new, |arguments| {
    let (class, count) = class_and_count(arguments)?;
    if count < 2 {
        return Err(wrong_count("islice", "at least ", 2, count));
    }
    if count > 4 {
        return Err(wrong_count("islice", "at most ", 4, count));
    }
    let state = if count == 2 {
        SliceState {
            taken: 0,
            next: 0,
            stop: slice_stop(arguments.get(2)?)?,
            step: 1,
        }
    } else {
        SliceState {
            taken: 0,
            stop: slice_stop(arguments.get(3)?)?,
            next: slice_index(arguments.get(2)?, 0, INDEX_MESSAGE)?.unwrap_or(0),
            step: arguments
                .optional(4)
                .map_or(Ok(None), |step| slice_index(step, 1, STEP_MESSAGE))?
                .unwrap_or(1),
        }
    };
    let source = Kept::new(iterate(arguments.get(1)?)?);
    new_iterator(class, source.get(), none(), state)
});

callback!(islice_next, |arguments| {
    let slice = arguments.get(0)?;
    // SAFETY: this method is bound only to objects created with `SliceState`.
    // The reads and writes below happen between calls, never during one.
    let state = unsafe { slice.value().userdata::<SliceState>() };
    loop {
        // SAFETY: see above; the state is copied out before the source runs.
        let SliceState {
            taken,
            next,
            stop,
            step,
        } = unsafe { *state };
        let wanted = taken >= next;
        if wanted && stop.is_some_and(|stop| taken >= stop) {
            set_slot(slice, SOURCE, none());
            return item_or_stop(None);
        }
        let Some(item) = advance(slice, SOURCE)? else {
            return item_or_stop(None);
        };
        let following = next.saturating_add(step);
        // SAFETY: see above; the source has returned.
        unsafe {
            (*state).taken = taken.saturating_add(1);
            if wanted {
                (*state).next = stop.map_or(following, |stop| following.min(stop));
            }
        }
        if wanted {
            return Ok(item.to_py());
        }
    }
});

callback!(cycle_new, |arguments| {
    let (class, count) = class_and_count(arguments)?;
    if count != 1 {
        return Err(wrong_count("cycle", "", 1, count));
    }
    let source = Kept::new(iterate(arguments.get(1)?)?);
    let items = Kept::build(&Py::List(Vec::new()))?;
    let index: c_int = 0;
    new_iterator(class, source.get(), items.get(), index)
});

callback!(cycle_next, |arguments| {
    let cycle = arguments.get(0)?;
    let items = slot(cycle, COMPANION);
    if let Some(item) = advance(cycle, SOURCE)? {
        items.value().list_append(item.value());
        return Ok(item.to_py());
    }
    // SAFETY: this method is bound only to objects created with an index, and
    // no Python code runs while it is borrowed.
    let index = unsafe { &mut *cycle.value().userdata::<c_int>() };
    let length = items.value().list_len().unwrap_or(0);
    if length == 0 {
        return item_or_stop(None);
    }
    if usize::try_from(*index).is_ok_and(|index| index >= length) {
        *index = 0;
    }
    // SAFETY: the private list has an item at `index`, which was checked.
    let item = unsafe { Obj::read(ffi::py_list_getitem(items.raw(), *index)) };
    *index = index.saturating_add(1);
    Ok(item.to_py())
});

fn new_filter(arguments: &Args, name: &str) -> PyResult<Py> {
    let (class, count) = class_and_count(arguments)?;
    if count != 2 {
        return Err(wrong_count(name, "", 2, count));
    }
    let source = Kept::new(iterate(arguments.get(2)?)?);
    new_iterator(class, source.get(), arguments.get(1)?, ())
}

/// Whether the predicate of `iterator` accepts the rooted `item`.
fn accepts(iterator: Obj, item: &Kept) -> PyResult<bool> {
    slot(iterator, COMPANION)
        .call(&[item.get().to_py()])?
        .truthy()
}

callback!(takewhile_new, |arguments| new_filter(
    arguments,
    "takewhile"
));

callback!(takewhile_next, |arguments| {
    let taking = arguments.get(0)?;
    let Some(item) = advance(taking, SOURCE)? else {
        return item_or_stop(None);
    };
    let item = Kept::new(item);
    if accepts(taking, &item)? {
        return Ok(item.get().to_py());
    }
    set_slot(taking, SOURCE, none());
    item_or_stop(None)
});

callback!(dropwhile_new, |arguments| new_filter(
    arguments,
    "dropwhile"
));

callback!(dropwhile_next, |arguments| {
    let dropping = arguments.get(0)?;
    loop {
        let Some(item) = advance(dropping, SOURCE)? else {
            return item_or_stop(None);
        };
        // The predicate is `None` after the first item that it rejects.
        if slot(dropping, COMPANION).is_none() {
            return Ok(item.to_py());
        }
        let item = Kept::new(item);
        if !accepts(dropping, &item)? {
            set_slot(dropping, COMPANION, none());
            return Ok(item.get().to_py());
        }
    }
});
