//! `itertools`, following `Modules/itertoolsmodule.c` of `CPython` 3.12.
//!
//! Every iterator is an engine object with the same few slots for Python values,
//! which the collector can see, and a `State` of numbers beside them. A slot is
//! `None` once its iterator is used up, so that the source can be freed.

use std::cell::Cell;
use std::ffi::{CStr, c_int};
use std::ptr;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{
    self, Args, Error, Kept, Obj, Py, PyResult, Raised, bind, callback, method, raise, type_error,
    value_error,
};
use crate::native::{
    Callback, NativeModule, NativeModuleKind, Value, clear_exception, predefined_type,
    stop_iteration,
};

unsafe extern "C" {
    fn py_iter(value: ffi::py_Ref) -> bool;
    fn py_next(value: ffi::py_Ref) -> c_int;
    fn py_binaryadd(left: ffi::py_Ref, right: ffi::py_Ref) -> bool;
    fn py_bindstaticmethod(
        value_type: ffi::py_Type,
        name: *const std::ffi::c_char,
        callback: ffi::py_CFunction,
    );
}

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"itertools",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

#[derive(Clone, Copy, Default)]
struct Types {
    chain: ffi::py_Type,
    grouper: ffi::py_Type,
    tee: ffi::py_Type,
}

thread_local! {
    static TYPES: Cell<Types> = const { Cell::new(Types { chain: 0, grouper: 0, tee: 0 }) };
}

fn initialize(_module: Value) {
    let Some(module) = py_api::module(c"itertools") else {
        return;
    };
    let create = |name: &'static CStr, new: Callback, next: Callback| {
        let created = py_api::new_type(module, name, py_api::object_type(), None);
        bind(
            py_api::type_object(created),
            c"__new__(cls, *args, **kwargs)",
            new,
        );
        method(created, c"__iter__", iterator_self);
        method(created, c"__next__", next);
        created
    };
    let count = create(c"count", count_new, count_next);
    method(count, c"__repr__", count_repr);
    let repeat = create(c"repeat", repeat_new, repeat_next);
    method(repeat, c"__repr__", repeat_repr);
    method(repeat, c"__length_hint__", repeat_length);
    let chain = create(c"chain", chain_new, chain_next);
    // SAFETY: the type is live, the name has static storage, and the callback
    // uses PocketPy's C ABI.
    unsafe {
        py_bindstaticmethod(chain, c"from_iterable".as_ptr(), Some(chain_from_iterable));
    }
    create(c"accumulate", accumulate_new, accumulate_next);
    create(c"batched", batched_new, batched_next);
    create(c"compress", compress_new, compress_next);
    create(c"cycle", cycle_new, cycle_next);
    create(c"dropwhile", dropwhile_new, dropwhile_next);
    create(c"filterfalse", filterfalse_new, filterfalse_next);
    create(c"groupby", groupby_new, groupby_next);
    create(c"islice", islice_new, islice_next);
    create(c"pairwise", pairwise_new, pairwise_next);
    create(c"starmap", starmap_new, starmap_next);
    create(c"takewhile", takewhile_new, takewhile_next);
    create(c"zip_longest", zip_longest_new, zip_longest_next);
    create(c"product", product_new, arrangement_next);
    create(c"permutations", permutations_new, arrangement_next);
    create(c"combinations", combinations_new, arrangement_next);
    create(
        c"combinations_with_replacement",
        combinations_with_replacement_new,
        arrangement_next,
    );
    let grouper = create(c"_grouper", grouper_new, grouper_next);
    let tee = create(c"_tee", tee_new, tee_next);
    method(tee, c"__copy__", tee_copy);
    bind(module, c"tee(*args, **kwargs)", tee_split);
    TYPES.set(Types {
        chain,
        grouper,
        tee,
    });
}

// Objects

const SLOTS: c_int = 5;
const SOURCE: c_int = 0;
/// A predicate, a function, or a second source.
const COMPANION: c_int = 1;
/// The value that the next step needs.
const VALUE: c_int = 2;
const KEY: c_int = 3;
const TARGET_KEY: c_int = 4;

/// The numbers of an iterator. Each one says which of them it uses, and how.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct State {
    index: i64,
    next: i64,
    stop: i64,
    step: i64,
}

fn new_iterator(
    value_type: ffi::py_Type,
    source: Obj,
    companion: Obj,
    state: State,
) -> PyResult<Obj> {
    let size = c_int::try_from(size_of::<State>()).map_err(|_| type_error("size"))?;
    // SAFETY: the return register is writable. PocketPy reserves the slots and
    // `size` bytes of userdata aligned to 8 bytes, and all of them are
    // initialized here. Nothing can collect the arguments before this function
    // returns.
    unsafe {
        let userdata = ffi::py_newobject(ffi::py_retval(), value_type, SLOTS, size);
        ptr::write(userdata.cast::<State>(), state);
        let created = Obj::read(ffi::py_retval());
        for index in 0..SLOTS {
            ffi::py_newnone(ffi::py_getslot(created.raw(), index));
        }
        ffi::py_setslot(created.raw(), SOURCE, source.raw());
        ffi::py_setslot(created.raw(), COMPANION, companion.raw());
        Ok(created)
    }
}

fn slot(iterator: Obj, index: c_int) -> Obj {
    // SAFETY: the methods below are bound only to objects of `new_iterator`,
    // which have all slots.
    unsafe { Obj::read(ffi::py_getslot(iterator.raw(), index)) }
}

fn set_slot(iterator: Obj, index: c_int, value: Obj) {
    // SAFETY: as in `slot`; both values are initialized.
    unsafe { ffi::py_setslot(iterator.raw(), index, value.raw()) };
}

fn state(iterator: Obj) -> State {
    // SAFETY: the methods below are bound only to objects of `new_iterator`.
    // The state is copied, so no reference lives while Python code runs.
    unsafe { *iterator.value().userdata::<State>() }
}

fn set_state(iterator: Obj, state: State) {
    // SAFETY: as in `state`.
    unsafe { *iterator.value().userdata::<State>() = state };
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

fn next_of(source: Obj) -> PyResult<Option<Obj>> {
    let source = Kept::new(source);
    let current = source.get();
    // SAFETY: the source is rooted while its `__next__` runs.
    match unsafe { py_next(current.raw()) } {
        // SAFETY: success initializes the return register.
        1 => Ok(Some(unsafe { Obj::read(ffi::py_retval()) })),
        0 => Ok(None),
        _ => Err(Raised),
    }
}

/// The next item of the iterator in slot `index`, or `None` at its end. The
/// slot is `None` from then on.
fn advance(iterator: Obj, index: c_int) -> PyResult<Option<Obj>> {
    let source = slot(iterator, index);
    if source.is_none() {
        return Ok(None);
    }
    let item = next_of(source)?;
    if item.is_none() {
        set_slot(iterator, index, none());
    }
    Ok(item)
}

fn stop() -> PyResult<Py> {
    stop_iteration();
    Err(Raised)
}

fn add(left: Obj, right: Obj) -> PyResult<Obj> {
    // SAFETY: both values are rooted by the caller, and success initializes the
    // return register.
    unsafe {
        if py_binaryadd(left.raw(), right.raw()) {
            Ok(Obj::read(ffi::py_retval()))
        } else {
            Err(Raised)
        }
    }
}

fn equal(left: Obj, right: Obj) -> PyResult<bool> {
    if left.value().is_identical(right.value()) {
        return Ok(true);
    }
    left.value().equals(right.value()).map_err(|()| Raised)
}

fn count_of(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

callback!(iterator_self, |arguments| Ok(arguments.get(0)?.to_py()));

// Arguments

const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// The arguments of `__new__(cls, *args, **kwargs)`.
struct Call {
    class: ffi::py_Type,
    positional: Vec<Obj>,
    keywords: Obj,
}

impl Call {
    fn new(arguments: &Args) -> PyResult<Self> {
        let class = arguments
            .get(0)?
            .as_type()
            .ok_or_else(|| type_error("__new__() needs a class"))?;
        Self::with_class(class, arguments, 1)
    }

    fn with_class(class: ffi::py_Type, arguments: &Args, first: usize) -> PyResult<Self> {
        Ok(Self {
            class,
            positional: arguments.get(first)?.sequence().unwrap_or_default(),
            keywords: arguments.get(first.saturating_add(1))?,
        })
    }

    fn item(&self, index: usize) -> PyResult<Obj> {
        self.positional
            .get(index)
            .copied()
            .ok_or_else(|| type_error("too few arguments"))
    }

    fn no_keywords(&self, name: &str) -> PyResult<()> {
        if self.keywords.truthy()? {
            return Err(type_error(&format!("{name}() takes no keyword arguments")));
        }
        Ok(())
    }

    /// Accept only `minimum` to `maximum` arguments without names.
    fn only_positional(&self, name: &str, minimum: usize, maximum: usize) -> PyResult<()> {
        self.no_keywords(name)?;
        let given = self.positional.len();
        let (bound, expected) = if given < minimum {
            ("at least ", minimum)
        } else if given > maximum {
            ("at most ", maximum)
        } else {
            return Ok(());
        };
        let bound = if minimum == maximum { "" } else { bound };
        Err(type_error(&format!(
            "{name} expected {bound}{expected} argument{}, got {given}",
            plural(expected)
        )))
    }

    /// Match the arguments with `names`. The first `required` ones must be
    /// there, and those from `keyword_only` on need their name.
    fn named<const N: usize>(
        &self,
        name: &str,
        names: [&str; N],
        required: usize,
        keyword_only: usize,
    ) -> PyResult<[Option<Obj>; N]> {
        let positional = self.positional.len();
        let mut values = [None; N];
        let mut keywords = Vec::new();
        self.keywords.for_each(|key| {
            keywords.push(key.string().unwrap_or_default());
            Ok(())
        })?;
        let given = positional.saturating_add(keywords.len());
        if given > N {
            let kind = if positional == 0 { "keyword " } else { "" };
            return Err(type_error(&format!(
                "{name}() takes at most {N} {kind}argument{} ({given} given)",
                plural(N)
            )));
        }
        if positional > keyword_only {
            let bound = if required == keyword_only {
                "exactly"
            } else {
                "at most"
            };
            return Err(type_error(&format!(
                "{name}() takes {bound} {keyword_only} positional argument{} ({positional} given)",
                plural(keyword_only)
            )));
        }
        for (value, item) in values.iter_mut().zip(&self.positional) {
            *value = Some(*item);
        }
        for keyword in &keywords {
            let Some(index) = names.iter().position(|known| known == keyword) else {
                return Err(type_error(&format!(
                    "'{keyword}' is an invalid keyword argument for {name}()"
                )));
            };
            if index < positional {
                return Err(type_error(&format!(
                    "argument for {name}() given by name ('{keyword}') and position ({})",
                    index.saturating_add(1)
                )));
            }
            if let Some(value) = values.get_mut(index) {
                let found = self
                    .keywords
                    .call_method(c"get", &[Py::from(keyword.as_str())])?;
                *value = Some(found);
            }
        }
        for (index, wanted) in names.iter().enumerate().take(required) {
            if values.get(index).is_none_or(Option::is_none) {
                return Err(type_error(&format!(
                    "{name}() missing required argument '{wanted}' (pos {})",
                    index.saturating_add(1)
                )));
            }
        }
        Ok(values)
    }
}

/// Make an iterator over `source` that calls `companion`.
fn over(class: ffi::py_Type, source: Obj, companion: Obj, state: State) -> PyResult<Py> {
    let source = Kept::new(iterate(source)?);
    new_iterator(class, source.get(), companion, state).map(Obj::to_py)
}

// count and repeat

/// `step` is 1 while both numbers are integers: `index` is the next one and
/// `next` the distance. Otherwise they are in the slots.
fn new_count(call: &Call) -> PyResult<Py> {
    let [start, step] = call.named("count", ["start", "step"], 0, 2)?;
    for value in [start, step].into_iter().flatten() {
        let number = value.value().integer().is_some()
            || value.value().boolean().is_some()
            || value.value().number().is_some()
            || value.lookup(c"__index__")?.is_some()
            || value.lookup(c"__float__")?.is_some();
        if !number {
            return Err(type_error("a number is required"));
        }
    }
    let integer = |value: Option<Obj>, default| {
        value.map_or(Some(default), |value: Obj| {
            value
                .value()
                .integer()
                .or_else(|| value.value().boolean().map(i64::from))
        })
    };
    let state = match (integer(start, 0), integer(step, 1)) {
        (Some(index), Some(next)) => State {
            index,
            next,
            step: 1,
            stop: 0,
        },
        _ => State::default(),
    };
    let number = |value: Option<Obj>, default| {
        value.map_or_else(|| Kept::build(&Py::Int(default)), |v| Ok(Kept::new(v)))
    };
    let start = number(start, 0)?;
    let step = number(step, 1)?;
    new_iterator(call.class, start.get(), step.get(), state).map(Obj::to_py)
}

callback!(count_new, |arguments| new_count(&Call::new(arguments)?));

callback!(count_next, |arguments| {
    let count = arguments.get(0)?;
    let mut numbers = state(count);
    if numbers.step == 0 {
        let current = slot(count, SOURCE);
        let kept = Kept::new(current);
        let following = add(current, slot(count, COMPANION))?;
        set_slot(count, SOURCE, following);
        return Ok(kept.get().to_py());
    }
    let current = numbers.index;
    // `stop` is set when the next number no longer fits.
    if numbers.stop == 1 {
        return Err(raise(
            Error::Overflow,
            "integer overflow: the result does not fit in a 64-bit int",
        ));
    }
    match current.checked_add(numbers.next) {
        Some(following) => numbers.index = following,
        None => numbers.stop = 1,
    }
    set_state(count, numbers);
    Ok(Py::Int(current))
});

fn text(value: Obj) -> PyResult<String> {
    Ok(value.repr()?.string().unwrap_or_default())
}

callback!(count_repr, |arguments| {
    let count = arguments.get(0)?;
    let numbers = state(count);
    let name = count.type_name();
    let current = if numbers.step == 1 {
        numbers.index.to_string()
    } else {
        text(slot(count, SOURCE))?
    };
    let step = slot(count, COMPANION);
    if step.value().integer() == Some(1) {
        return Ok(Py::from(format!("{name}({current})")));
    }
    Ok(Py::from(format!("{name}({current}, {})", text(step)?)))
});

callback!(repeat_new, |arguments| {
    let call = Call::new(arguments)?;
    let [object, times] = call.named("repeat", ["object", "times"], 1, 2)?;
    let object = object.unwrap_or_else(none);
    // `stop` is 1 when the number of repetitions is limited.
    let numbers = match times {
        Some(times) => State {
            index: times.index()?.max(0),
            stop: 1,
            ..State::default()
        },
        None => State::default(),
    };
    new_iterator(call.class, object, none(), numbers).map(Obj::to_py)
});

callback!(repeat_next, |arguments| {
    let repeat = arguments.get(0)?;
    let mut numbers = state(repeat);
    if numbers.stop == 1 {
        if numbers.index == 0 {
            return stop();
        }
        numbers.index = numbers.index.saturating_sub(1);
        set_state(repeat, numbers);
    }
    Ok(slot(repeat, SOURCE).to_py())
});

callback!(repeat_repr, |arguments| {
    let repeat = arguments.get(0)?;
    let numbers = state(repeat);
    let name = repeat.type_name();
    let object = text(slot(repeat, SOURCE))?;
    Ok(Py::from(if numbers.stop == 1 {
        format!("{name}({object}, {})", numbers.index)
    } else {
        format!("{name}({object})")
    }))
});

callback!(repeat_length, |arguments| {
    let numbers = state(arguments.get(0)?);
    if numbers.stop == 0 {
        return Err(type_error("len() of unsized object"));
    }
    Ok(Py::Int(numbers.index))
});

// Iterators over one source

callback!(chain_new, |arguments| {
    let call = Call::new(arguments)?;
    call.no_keywords("chain")?;
    over(call.class, arguments.get(1)?, none(), State::default())
});

callback!(chain_from_iterable, |arguments| {
    if arguments.len() != 1 {
        return Err(type_error(&format!(
            "chain.from_iterable() takes exactly one argument ({} given)",
            arguments.len()
        )));
    }
    over(
        TYPES.get().chain,
        arguments.get(0)?,
        none(),
        State::default(),
    )
});

callback!(chain_next, |arguments| {
    let chain = arguments.get(0)?;
    loop {
        if let Some(item) = advance(chain, COMPANION)? {
            return Ok(item.to_py());
        }
        let Some(iterable) = advance(chain, SOURCE)? else {
            return stop();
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
        Ok(_) => Err(value_error(message)),
        Err(Raised) => {
            clear_exception();
            Err(value_error(message))
        }
    }
}

/// `CPython` tells -1, which is also its error value, from other negatives.
fn slice_stop(value: Obj) -> PyResult<i64> {
    match slice_index(value, i64::MIN, STOP_MESSAGE)? {
        Some(-1) => Err(value_error(STOP_MESSAGE)),
        Some(stop) if stop < 0 => Err(value_error(INDEX_MESSAGE)),
        stop => Ok(stop.unwrap_or(-1)),
    }
}

const STOP_MESSAGE: &str =
    "Stop argument for islice() must be None or an integer: 0 <= x <= sys.maxsize.";
const INDEX_MESSAGE: &str =
    "Indices for islice() must be None or an integer: 0 <= x <= sys.maxsize.";
const STEP_MESSAGE: &str = "Step for islice() must be a positive integer or None.";

// `index` counts the items that the source has given, `next` is the position of
// the next item to return, and a negative `stop` reads the source to its end.
callback!(islice_new, |arguments| {
    let call = Call::new(arguments)?;
    call.only_positional("islice", 2, 4)?;
    let mut numbers = State {
        step: 1,
        ..State::default()
    };
    if call.positional.len() == 2 {
        numbers.stop = slice_stop(call.item(1)?)?;
    } else {
        numbers.stop = slice_stop(call.item(2)?)?;
        numbers.next = slice_index(call.item(1)?, 0, INDEX_MESSAGE)?.unwrap_or(0);
        if let Some(step) = call.positional.get(3) {
            numbers.step = slice_index(*step, 1, STEP_MESSAGE)?.unwrap_or(1);
        }
    }
    over(call.class, call.item(0)?, none(), numbers)
});

callback!(islice_next, |arguments| {
    let slice = arguments.get(0)?;
    loop {
        let mut numbers = state(slice);
        let wanted = numbers.index >= numbers.next;
        if wanted && numbers.stop >= 0 && numbers.index >= numbers.stop {
            set_slot(slice, SOURCE, none());
            return stop();
        }
        let Some(item) = advance(slice, SOURCE)? else {
            return stop();
        };
        numbers.index = numbers.index.saturating_add(1);
        if wanted {
            let following = numbers.next.saturating_add(numbers.step);
            numbers.next = if numbers.stop < 0 {
                following
            } else {
                following.min(numbers.stop)
            };
        }
        set_state(slice, numbers);
        if wanted {
            return Ok(item.to_py());
        }
    }
});

callback!(cycle_new, |arguments| {
    let call = Call::new(arguments)?;
    call.only_positional("cycle", 1, 1)?;
    let source = Kept::new(iterate(call.item(0)?)?);
    let items = Kept::build(&Py::List(Vec::new()))?;
    new_iterator(call.class, source.get(), items.get(), State::default()).map(Obj::to_py)
});

callback!(cycle_next, |arguments| {
    let cycle = arguments.get(0)?;
    let items = slot(cycle, COMPANION);
    if let Some(item) = advance(cycle, SOURCE)? {
        items.value().list_append(item.value());
        return Ok(item.to_py());
    }
    let mut numbers = state(cycle);
    let index = usize::try_from(numbers.index).unwrap_or(0);
    let (index, item) = match items.item(index) {
        Some(item) => (index, item),
        None => match items.item(0) {
            Some(item) => (0, item),
            None => return stop(),
        },
    };
    numbers.index = count_of(index.saturating_add(1));
    set_state(cycle, numbers);
    Ok(item.to_py())
});

fn new_filter(arguments: &Args, name: &str) -> PyResult<Py> {
    let call = Call::new(arguments)?;
    call.only_positional(name, 2, 2)?;
    over(call.class, call.item(1)?, call.item(0)?, State::default())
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
        return stop();
    };
    let item = Kept::new(item);
    if accepts(taking, &item)? {
        return Ok(item.get().to_py());
    }
    set_slot(taking, SOURCE, none());
    stop()
});

callback!(dropwhile_new, |arguments| new_filter(
    arguments,
    "dropwhile"
));

// `index` is 1 after the first item that the predicate rejects.
callback!(dropwhile_next, |arguments| {
    let dropping = arguments.get(0)?;
    loop {
        let Some(item) = advance(dropping, SOURCE)? else {
            return stop();
        };
        if state(dropping).index == 1 {
            return Ok(item.to_py());
        }
        let item = Kept::new(item);
        if !accepts(dropping, &item)? {
            set_state(
                dropping,
                State {
                    index: 1,
                    ..State::default()
                },
            );
            return Ok(item.get().to_py());
        }
    }
});

callback!(filterfalse_new, |arguments| new_filter(
    arguments,
    "filterfalse"
));

callback!(filterfalse_next, |arguments| {
    let filter = arguments.get(0)?;
    while let Some(item) = advance(filter, SOURCE)? {
        let item = Kept::new(item);
        let accepted = if slot(filter, COMPANION).is_none() {
            item.get().truthy()?
        } else {
            accepts(filter, &item)?
        };
        if !accepted {
            return Ok(item.get().to_py());
        }
    }
    stop()
});

callback!(starmap_new, |arguments| new_filter(arguments, "starmap"));

callback!(starmap_next, |arguments| {
    let map = arguments.get(0)?;
    let Some(item) = advance(map, SOURCE)? else {
        return stop();
    };
    let item = Kept::new(item);
    let items = if item.get().is(ffi::py_PredefinedType_tp_tuple) {
        Kept::new(item.get())
    } else {
        let items = Kept::build(&Py::List(Vec::new()))?;
        item.get().for_each(|value| {
            items.get().value().list_append(value.value());
            Ok(())
        })?;
        items
    };
    let values: Vec<Py> = items
        .get()
        .sequence()
        .unwrap_or_default()
        .into_iter()
        .map(Obj::to_py)
        .collect();
    slot(map, COMPANION).call(&values).map(Obj::to_py)
});

callback!(compress_new, |arguments| {
    let call = Call::new(arguments)?;
    let [data, selectors] = call.named("compress", ["data", "selectors"], 2, 2)?;
    let data = Kept::new(iterate(data.unwrap_or_else(none))?);
    let selectors = Kept::new(iterate(selectors.unwrap_or_else(none))?);
    new_iterator(call.class, data.get(), selectors.get(), State::default()).map(Obj::to_py)
});

callback!(compress_next, |arguments| {
    let compress = arguments.get(0)?;
    loop {
        let Some(item) = next_of(slot(compress, SOURCE))? else {
            return stop();
        };
        let item = Kept::new(item);
        let Some(selector) = next_of(slot(compress, COMPANION))? else {
            return stop();
        };
        let selector = Kept::new(selector);
        if selector.get().truthy()? {
            return Ok(item.get().to_py());
        }
    }
});

// `index` is 0 before the first item, 1 after it, and 2 while an initial value
// waits to be returned.
callback!(accumulate_new, |arguments| {
    let call = Call::new(arguments)?;
    let [iterable, function, initial] =
        call.named("accumulate", ["iterable", "func", "initial"], 1, 2)?;
    let source = Kept::new(iterate(iterable.unwrap_or_else(none))?);
    let initial = initial.filter(|value| !value.is_none());
    let created = new_iterator(
        call.class,
        source.get(),
        function.unwrap_or_else(none),
        State {
            index: if initial.is_some() { 2 } else { 0 },
            ..State::default()
        },
    )?;
    set_slot(created, VALUE, initial.unwrap_or_else(none));
    Ok(created.to_py())
});

callback!(accumulate_next, |arguments| {
    let accumulate = arguments.get(0)?;
    let mut numbers = state(accumulate);
    let phase = std::mem::replace(&mut numbers.index, 1);
    if phase == 2 {
        set_state(accumulate, numbers);
        return Ok(slot(accumulate, VALUE).to_py());
    }
    let Some(item) = next_of(slot(accumulate, SOURCE))? else {
        return stop();
    };
    let total = if phase == 0 {
        set_state(accumulate, numbers);
        item
    } else {
        let item = Kept::new(item);
        let total = slot(accumulate, VALUE);
        let function = slot(accumulate, COMPANION);
        if function.is_none() {
            add(total, item.get())?
        } else {
            function.call(&[total.to_py(), item.get().to_py()])?
        }
    };
    set_slot(accumulate, VALUE, total);
    Ok(total.to_py())
});

callback!(pairwise_new, |arguments| {
    let call = Call::new(arguments)?;
    call.only_positional("pairwise", 1, 1)?;
    over(call.class, call.item(0)?, none(), State::default())
});

// `index` is 1 once the first item has been read.
callback!(pairwise_next, |arguments| {
    let pairs = arguments.get(0)?;
    if state(pairs).index == 0 {
        let Some(first) = advance(pairs, SOURCE)? else {
            return stop();
        };
        set_slot(pairs, VALUE, first);
        set_state(
            pairs,
            State {
                index: 1,
                ..State::default()
            },
        );
    }
    let old = Kept::new(slot(pairs, VALUE));
    let Some(new) = advance(pairs, SOURCE)? else {
        set_slot(pairs, VALUE, none());
        return stop();
    };
    set_slot(pairs, VALUE, new);
    Ok(Py::Tuple(vec![old.get().to_py(), new.to_py()]))
});

callback!(batched_new, |arguments| {
    let call = Call::new(arguments)?;
    let [iterable, size] = call.named("batched", ["iterable", "n"], 2, 2)?;
    let size = size.unwrap_or_else(none).index()?;
    if size < 1 {
        return Err(value_error("n must be at least one"));
    }
    over(
        call.class,
        iterable.unwrap_or_else(none),
        none(),
        State {
            stop: size,
            ..State::default()
        },
    )
});

callback!(batched_next, |arguments| {
    let batched = arguments.get(0)?;
    let size = state(batched).stop;
    let items = Kept::build(&Py::List(Vec::new()))?;
    let mut count = 0;
    while count < size
        && let Some(item) = advance(batched, SOURCE)?
    {
        items.get().value().list_append(item.value());
        count = count.saturating_add(1);
    }
    if count == 0 {
        return stop();
    }
    Ok(tuple_of(items.get()))
});

fn tuple_of(items: Obj) -> Py {
    Py::Tuple(
        items
            .sequence()
            .unwrap_or_default()
            .into_iter()
            .map(Obj::to_py)
            .collect(),
    )
}

// groupby

// `index` numbers the current group, so that older groups know that they are
// over. `next` is 1 while a value waits, `stop` once there is a current key, and
// `step` once there is a target key.
callback!(groupby_new, |arguments| {
    let call = Call::new(arguments)?;
    let [iterable, key] = call.named("groupby", ["iterable", "key"], 1, 2)?;
    over(
        call.class,
        iterable.unwrap_or_else(none),
        key.unwrap_or_else(none),
        State::default(),
    )
});

/// Read the next item and its key. False at the end of the source.
fn groupby_step(groupby: Obj) -> PyResult<bool> {
    let Some(item) = next_of(slot(groupby, SOURCE))? else {
        return Ok(false);
    };
    let item = Kept::new(item);
    let function = slot(groupby, COMPANION);
    let key = if function.is_none() {
        item.get()
    } else {
        function.call(&[item.get().to_py()])?
    };
    set_slot(groupby, VALUE, item.get());
    set_slot(groupby, KEY, key);
    let mut numbers = state(groupby);
    numbers.next = 1;
    numbers.stop = 1;
    set_state(groupby, numbers);
    Ok(true)
}

callback!(groupby_next, |arguments| {
    let groupby = arguments.get(0)?;
    let mut numbers = state(groupby);
    numbers.index = numbers.index.saturating_add(1);
    set_state(groupby, numbers);
    loop {
        numbers = state(groupby);
        if numbers.stop == 1
            && (numbers.step == 0 || !equal(slot(groupby, TARGET_KEY), slot(groupby, KEY))?)
        {
            break;
        }
        if !groupby_step(groupby)? {
            return stop();
        }
    }
    let key = slot(groupby, KEY);
    set_slot(groupby, TARGET_KEY, key);
    numbers = state(groupby);
    numbers.step = 1;
    set_state(groupby, numbers);
    let group = new_iterator(TYPES.get().grouper, groupby, key, numbers)?;
    Ok(Py::Tuple(vec![key.to_py(), group.to_py()]))
});

callback!(grouper_new, |_arguments| Err(type_error(
    "cannot create 'itertools._grouper' instances"
)));

callback!(grouper_next, |arguments| {
    let group = arguments.get(0)?;
    let groupby = slot(group, SOURCE);
    if state(groupby).index != state(group).index {
        return stop();
    }
    if state(groupby).next == 0 && !groupby_step(groupby)? {
        return stop();
    }
    if !equal(slot(group, COMPANION), slot(groupby, KEY))? {
        return stop();
    }
    let mut numbers = state(groupby);
    numbers.next = 0;
    set_state(groupby, numbers);
    let value = slot(groupby, VALUE);
    set_slot(groupby, VALUE, none());
    Ok(value.to_py())
});

// tee

// The iterators of one `tee()` walk along a chain of `[value, next]` lists. The
// last list is `[None, None]`, and whoever reaches it first reads the source.
fn new_link() -> PyResult<Kept> {
    Kept::build(&Py::List(vec![Py::None, Py::None]))
}

fn new_tee(value: Obj) -> PyResult<Obj> {
    let source = Kept::new(iterate(value)?);
    if source.get().type_id() == TYPES.get().tee {
        return copied_tee(source.get());
    }
    let link = new_link()?;
    new_iterator(
        TYPES.get().tee,
        source.get(),
        link.get(),
        State::default(),
    )
}

callback!(tee_new, |arguments| {
    let call = Call::new(arguments)?;
    call.only_positional("_tee", 1, 1)?;
    new_tee(call.item(0)?).map(Obj::to_py)
});

fn copied_tee(tee: Obj) -> PyResult<Obj> {
    new_iterator(
        TYPES.get().tee,
        slot(tee, SOURCE),
        slot(tee, COMPANION),
        State::default(),
    )
}

callback!(tee_copy, |arguments| {
    copied_tee(arguments.get(0)?).map(Obj::to_py)
});

callback!(tee_split, |arguments| {
    let call = Call::with_class(TYPES.get().tee, arguments, 0)?;
    call.no_keywords("itertools.tee")?;
    call.only_positional("tee", 1, 2)?;
    let count = call.positional.get(1).map_or(Ok(2), Obj::index)?;
    let count = usize::try_from(count).map_err(|_| value_error("n must be >= 0"))?;
    if count == 0 {
        return Ok(Py::Tuple(Vec::new()));
    }
    let first = Kept::new(new_tee(call.item(0)?)?);
    let copies = Kept::build(&Py::List(vec![first.get().to_py()]))?;
    for _ in 1..count {
        let copy = copied_tee(first.get())?;
        copies.get().value().list_append(copy.value());
    }
    Ok(tuple_of(copies.get()))
});

callback!(tee_next, |arguments| {
    let tee = arguments.get(0)?;
    // Reading the source can move this iterator too, which then drops the link.
    let kept = Kept::new(slot(tee, COMPANION));
    let link = kept.get();
    if link.item(1).is_none_or(|next| next.is_none()) {
        let Some(item) = next_of(slot(tee, SOURCE))? else {
            return stop();
        };
        let item = Kept::new(item);
        // The source may have moved another iterator of this group.
        let next = new_link()?;
        link.value().list_set(0, item.get().value());
        link.value().list_set(1, next.get().value());
    }
    let value = link.item(0).unwrap_or_else(none);
    set_slot(tee, COMPANION, link.item(1).unwrap_or_else(none));
    Ok(value.to_py())
});

// zip_longest

// `index` counts the sources that still have items.
callback!(zip_longest_new, |arguments| {
    let call = Call::new(arguments)?;
    let mut fill = none();
    call.keywords.for_each(|key| {
        if key.string().as_deref() != Some("fillvalue") {
            return Err(type_error(
                "zip_longest() got an unexpected keyword argument",
            ));
        }
        fill = call.keywords.call_method(c"get", &[key.to_py()])?;
        Ok(())
    })?;
    let sources = Kept::build(&Py::List(Vec::new()))?;
    for value in &call.positional {
        let source = iterate(*value)?;
        sources.get().value().list_append(source.value());
    }
    new_iterator(
        call.class,
        sources.get(),
        fill,
        State {
            index: count_of(call.positional.len()),
            ..State::default()
        },
    )
    .map(Obj::to_py)
});

callback!(zip_longest_next, |arguments| {
    let zip = arguments.get(0)?;
    let sources = slot(zip, SOURCE);
    let row = Kept::build(&Py::List(Vec::new()))?;
    let mut position = 0_usize;
    if state(zip).index == 0 {
        return stop();
    }
    while let Some(source) = sources.item(position) {
        let item = if source.is_none() {
            None
        } else {
            next_of(source).inspect_err(|_| set_state(zip, State::default()))?
        };
        if item.is_none() && !source.is_none() {
            let mut numbers = state(zip);
            numbers.index = numbers.index.saturating_sub(1);
            set_state(zip, numbers);
            sources.value().list_set(position, none().value());
            if numbers.index <= 0 {
                return stop();
            }
        }
        let item = item.unwrap_or_else(|| slot(zip, COMPANION));
        row.get().value().list_append(item.value());
        position = position.saturating_add(1);
    }
    Ok(tuple_of(row.get()))
});

// Arrangements

const PRODUCT: i64 = 0;
const PERMUTATIONS: i64 = 1;
const COMBINATIONS: i64 = 2;
const REPLACEMENT: i64 = 3;

/// `step` is the kind, `stop` the length of a result, and `index` is 0 before
/// the first result, 1 after it and 2 at the end. The first slot has the pool,
/// or the pools of a product. The second one lists the positions in it, and
/// `VALUE` the cycles of permutations.
fn new_arrangement(class: ffi::py_Type, pool: &Kept, length: usize, kind: i64) -> PyResult<Py> {
    let pool = pool.get();
    let size = pool.value().tuple_len().unwrap_or(0);
    let zeros = |count| (0..count).map(|_| Py::Int(0)).collect::<Vec<_>>();
    let count = |values: std::ops::Range<usize>| values.map(|v| Py::Int(count_of(v)));
    let too_long = size < length && (kind == PERMUTATIONS || kind == COMBINATIONS);
    let indices = Kept::build(&Py::List(match kind {
        _ if too_long => Vec::new(),
        PERMUTATIONS => count(0..size).collect(),
        COMBINATIONS => count(0..length).collect(),
        _ => zeros(length),
    }))?;
    let cycles = Kept::build(&Py::List(if kind == PERMUTATIONS && !too_long {
        count(size.saturating_sub(length).saturating_add(1)..size.saturating_add(1))
            .rev()
            .collect()
    } else {
        Vec::new()
    }))?;
    let empty = match kind {
        PRODUCT => pool
            .sequence()
            .unwrap_or_default()
            .iter()
            .any(|pool| pool.value().tuple_len() == Some(0)),
        REPLACEMENT => size == 0 && length > 0,
        _ => too_long,
    };
    let created = new_iterator(
        class,
        pool,
        indices.get(),
        State {
            index: if empty { 2 } else { 0 },
            stop: count_of(length),
            step: kind,
            next: count_of(size),
        },
    )?;
    set_slot(created, VALUE, cycles.get());
    Ok(created.to_py())
}

fn pool_of(iterable: Obj) -> PyResult<Kept> {
    let tuple = py_api::type_object(predefined_type(ffi::py_PredefinedType_tp_tuple));
    Ok(Kept::new(tuple.call(&[iterable.to_py()])?))
}

callback!(product_new, |arguments| {
    let call = Call::new(arguments)?;
    let mut repeat = 1;
    call.keywords.for_each(|key| {
        let name = key.string().unwrap_or_default();
        if name != "repeat" {
            return Err(type_error(&format!(
                "'{name}' is an invalid keyword argument for product()"
            )));
        }
        repeat = call.keywords.call_method(c"get", &[key.to_py()])?.index()?;
        Ok(())
    })?;
    let repeat =
        usize::try_from(repeat).map_err(|_| value_error("repeat argument cannot be negative"))?;
    let pools = Kept::build(&Py::List(Vec::new()))?;
    if repeat > 0 {
        for value in &call.positional {
            let pool = pool_of(*value)?.get();
            pools.get().value().list_append(pool.value());
        }
    }
    let once: Vec<Obj> = pools.get().sequence().unwrap_or_default();
    let length = once
        .len()
        .checked_mul(repeat)
        .filter(|length| i32::try_from(*length).is_ok())
        .ok_or_else(|| raise(Error::Overflow, "repeat argument too large"))?;
    let all = once.iter().cycle().take(length).copied().map(Obj::to_py);
    let pools = Kept::build(&Py::Tuple(all.collect()))?;
    new_arrangement(call.class, &pools, length, PRODUCT)
});

fn length_of(value: Obj) -> PyResult<usize> {
    usize::try_from(value.index()?).map_err(|_| value_error("r must be non-negative"))
}

callback!(permutations_new, |arguments| {
    let call = Call::new(arguments)?;
    let [iterable, length] = call.named("permutations", ["iterable", "r"], 1, 2)?;
    let pool = pool_of(iterable.unwrap_or_else(none))?;
    let length = match length.filter(|value| !value.is_none()) {
        None => pool.get().value().tuple_len().unwrap_or(0),
        Some(length) if length.value().integer().is_none() => {
            return Err(type_error("Expected int as r"));
        }
        Some(length) => length_of(length)?,
    };
    new_arrangement(call.class, &pool, length, PERMUTATIONS)
});

fn new_combinations(arguments: &Args, name: &str, kind: i64) -> PyResult<Py> {
    let call = Call::new(arguments)?;
    let [iterable, length] = call.named(name, ["iterable", "r"], 2, 2)?;
    let length = length.unwrap_or_else(none);
    length.index()?;
    let pool = pool_of(iterable.unwrap_or_else(none))?;
    new_arrangement(call.class, &pool, length_of(length)?, kind)
}

callback!(combinations_new, |arguments| new_combinations(
    arguments,
    "combinations",
    COMBINATIONS
));

callback!(combinations_with_replacement_new, |arguments| {
    new_combinations(arguments, "combinations_with_replacement", REPLACEMENT)
});

/// A private list of integers.
#[derive(Clone, Copy)]
struct Numbers(Obj);

impl Numbers {
    fn get(self, index: i64) -> i64 {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.0.item(index)?.value().integer())
            .unwrap_or(0)
    }

    fn set(self, index: i64, value: i64) {
        if let (Ok(index), Some(length)) = (c_int::try_from(index), self.0.value().list_len())
            && usize::try_from(index).is_ok_and(|index| index < length)
        {
            // SAFETY: the index is inside the list, whose items are writable.
            unsafe { ffi::py_newint(ffi::py_list_getitem(self.0.raw(), index), value) };
        }
    }
}

/// Move to the next arrangement. False after the last one.
fn step(arrangement: Obj, numbers: State) -> bool {
    let State {
        stop: length,
        step: kind,
        next: size,
        ..
    } = numbers;
    let indices = Numbers(slot(arrangement, COMPANION));
    let cycles = Numbers(slot(arrangement, VALUE));
    for i in (0..length).rev() {
        let index = indices.get(i);
        let following = index.saturating_add(1);
        match kind {
            PRODUCT => {
                let pool = usize::try_from(i)
                    .ok()
                    .and_then(|i| slot(arrangement, SOURCE).item(i)?.value().tuple_len())
                    .unwrap_or(0);
                if following < count_of(pool) {
                    indices.set(i, following);
                    return true;
                }
                indices.set(i, 0);
            }
            PERMUTATIONS => {
                let cycle = cycles.get(i).saturating_sub(1);
                if cycle > 0 {
                    cycles.set(i, cycle);
                    let other = size.saturating_sub(cycle);
                    indices.set(i, indices.get(other));
                    indices.set(other, index);
                    return true;
                }
                let last = size.saturating_sub(1);
                for j in i..last {
                    indices.set(j, indices.get(j.saturating_add(1)));
                }
                indices.set(last, index);
                cycles.set(i, size.saturating_sub(i));
            }
            COMBINATIONS => {
                if index < size.saturating_sub(length).saturating_add(i) {
                    for (j, value) in (i..length).zip(following..) {
                        indices.set(j, value);
                    }
                    return true;
                }
            }
            _ => {
                if following < size {
                    for j in i..length {
                        indices.set(j, following);
                    }
                    return true;
                }
            }
        }
    }
    false
}

callback!(arrangement_next, |arguments| {
    let arrangement = arguments.get(0)?;
    let mut numbers = state(arrangement);
    if numbers.index == 1 && !step(arrangement, numbers) {
        numbers.index = 2;
        set_state(arrangement, numbers);
    }
    if numbers.index == 2 {
        return stop();
    }
    if numbers.index == 0 {
        numbers.index = 1;
        set_state(arrangement, numbers);
    }
    let pool = slot(arrangement, SOURCE);
    let indices = Numbers(slot(arrangement, COMPANION));
    let length = usize::try_from(numbers.stop).unwrap_or(0);
    let items = (0..length).filter_map(|position| {
        let index = usize::try_from(indices.get(count_of(position))).ok()?;
        let pool = if numbers.step == PRODUCT {
            pool.item(position)?
        } else {
            pool
        };
        pool.item(index).map(Obj::to_py)
    });
    Ok(Py::Tuple(items.collect()))
});
