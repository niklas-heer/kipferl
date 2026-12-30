use std::ffi::{CStr, c_int, c_void};
use std::sync::atomic::{AtomicU16, Ordering};

use kipferl_pocketpy_sys as ffi;

use super::bytearray::buffer;
use super::py_api::{
    Args, Obj, Py, callback, type_error as raise_type_error, value_error as raise_value_error,
};
use super::random_core::{Twister, float_hash, text_key};
use crate::native::{
    Arguments, Callback, NativeFunction, NativeModule, NativeModuleKind, RootFrame, Value,
    bind_type_method, create_type, execute_inline_module, return_number, return_value,
    runtime_error, type_error, value_error,
};

unsafe extern "C" {
    pub(super) fn getentropy(buffer: *mut c_void, length: usize) -> c_int;
}

static GENERATOR_TYPE: AtomicU16 = AtomicU16::new(0);

const FUNCTIONS: &[NativeFunction] = &[NativeFunction {
    name: c"_kipferl_secure_word",
    callback: secure_word,
}];

const METHODS: &[(&CStr, Callback)] = &[
    (c"__new__", new_generator),
    (c"seed", seed),
    (c"getstate", get_state),
    (c"setstate", set_state),
    (c"up_to", up_to),
    (c"equip", equip),
    (c"shuffle", shuffle),
];

/// The methods of `CPython` 3.12, so that a seed gives the same values.
#[cfg(not(kipferl_precompiled_stdlib))]
const COMPATIBILITY_SOURCE: &str = r#"
import math as _math


def _check_integer(value):
    if not isinstance(value, int):
        raise TypeError(f"'{type(value).__name__}' object cannot be interpreted as an integer")


def _items(sequence):
    # A range cannot be indexed.
    return list(sequence) if isinstance(sequence, range) else sequence


class Random:
    def __new__(cls, *args, **kwargs):
        # A subclass can leave out the call of __init__, and pickle does too.
        self = object.__new__(cls)
        self._kipferl_generator = _Generator()
        return self

    # Whether the methods can take their numbers straight from the generator.
    _kipferl_plain = True

    def __init_subclass__(cls, **kwargs):
        super().__init_subclass__(**kwargs)
        for known in cls.__mro__:
            if known is Random:
                return
            names = known.__dict__
            for name in ("randrange", "random", "getrandbits", "_randbelow"):
                if name in names:
                    cls._kipferl_plain = False
            if "_randbelow" in names:
                return
            if "getrandbits" in names:
                cls._randbelow = Random._randbelow_with_getrandbits
                return
            if "random" in names:
                cls._randbelow = Random._randbelow_without_getrandbits
                return

    def _randbelow(self, n):
        return self._kipferl_generator.up_to(n - 1)

    def _randbelow_with_getrandbits(self, n):
        k = n.bit_length()
        r = self.getrandbits(k)
        while r >= n:
            r = self.getrandbits(k)
        return r

    def _randbelow_without_getrandbits(self, n, maxsize=1 << 53):
        if n >= maxsize:
            import warnings
            warnings.warn("Underlying random() generator does not supply \n"
                          "enough bits to choose from a population range this large.\n"
                          "To remove the range limitation, add a getrandbits() method.")
            return _math.floor(self.random() * n)
        limit = (maxsize - maxsize % n) / maxsize
        r = self.random()
        while r >= limit:
            r = self.random()
        return _math.floor(r * maxsize) % n

    def __init__(self, x=None):
        self.seed(x)

    def seed(self, a=None, version=2):
        if version != 2:
            raise ValueError("Kipferl supports only version 2 of random.seed()")
        self._kipferl_generator.seed(a)
        self.gauss_next = None

    def getstate(self):
        return 3, self._kipferl_generator.getstate(), self.gauss_next

    def setstate(self, state):
        version, words, gauss_next = state
        if version != 3:
            raise ValueError("state with version %s passed to Random.setstate() of version 3" % version)
        self._kipferl_generator.setstate(words)
        self.gauss_next = gauss_next

    def __getstate__(self):
        return self.getstate()

    def __setstate__(self, state):
        self.setstate(state)

    def __reduce__(self):
        return self.__class__, (), self.getstate()

    def randrange(self, start, stop=None, step=1):
        _check_integer(start)
        _check_integer(step)
        if stop is None:
            if step != 1:
                raise TypeError("Missing a non-None stop argument")
            if start <= 0:
                raise ValueError("empty range for randrange()")
            return self._randbelow(start)
        _check_integer(stop)
        if step == 0:
            raise ValueError("zero step for randrange()")
        if start >= stop if step > 0 else start <= stop:
            steps = "" if step == 1 else f", {step}"
            raise ValueError(f"empty range in randrange({start}, {stop}{steps})")
        last = (stop - start - 1) // step if step > 0 else (start - stop - 1) // -step
        if self._kipferl_plain:
            return start + step * self._kipferl_generator.up_to(last)
        return start + step * self._randbelow(last + 1)

    def randint(self, a, b):
        _check_integer(a)
        _check_integer(b)
        if a > b:
            raise ValueError(f"empty range in randrange({a}, {b + 1})")
        if self._kipferl_plain:
            return a + self._kipferl_generator.up_to(b - a)
        return self.randrange(a, b + 1)

    def choice(self, seq):
        seq = _items(seq)
        if len(seq) == 0:
            raise IndexError("Cannot choose from an empty sequence")
        return seq[self._randbelow(len(seq))]

    def shuffle(self, x):
        if self._kipferl_plain:
            self._kipferl_generator.shuffle(x)
            return
        for i in range(len(x) - 1, 0, -1):
            j = self._randbelow(i + 1)
            x[i], x[j] = x[j], x[i]

    def sample(self, population, k, *, counts=None):
        population = _items(population)
        if isinstance(population, (dict, set)) or not hasattr(population, "__len__"):
            raise TypeError("Population must be a sequence.  For dicts or sets, use sorted(d).")
        n = len(population)
        if counts is not None:
            from bisect import bisect
            from itertools import accumulate
            totals = list(accumulate(counts))
            if len(totals) != n:
                raise ValueError("The number of counts does not match the population")
            total = totals.pop() if totals else 0
            if not isinstance(total, int):
                raise TypeError("Counts must be integers")
            if total < 0:
                raise ValueError("Counts must be non-negative")
            return [population[bisect(totals, s)] for s in self.sample(range(total), k=k)]
        if k < 0 or k > n:
            raise ValueError("Sample larger than population or is negative")
        below = self._randbelow
        result = []
        set_size = 21
        if k > 5:
            table = 4
            while table < k * 3:
                table *= 4
            set_size += table
        if n <= set_size:
            pool = list(population)
            for i in range(k):
                j = below(n - i)
                result.append(pool[j])
                pool[j] = pool[n - i - 1]
        else:
            selected = set()
            for i in range(k):
                j = below(n)
                while j in selected:
                    j = below(n)
                selected.add(j)
                result.append(population[j])
        return result

    def choices(self, population, weights=None, *, cum_weights=None, k=1):
        population = _items(population)
        n = len(population)
        random = self.random
        if weights is not None:
            if cum_weights is not None:
                raise TypeError("Cannot specify both weights and cumulative weights")
            if isinstance(weights, int):
                raise TypeError(f"The number of choices must be a keyword argument: k={weights}")
            cum_weights = []
            total = 0
            for weight in weights:
                total += weight
                cum_weights.append(total)
        if cum_weights is None:
            return [population[int(random() * n)] for _ in range(k)]
        if len(cum_weights) != n:
            raise ValueError("The number of weights does not match the population")
        total = float(cum_weights[-1])
        if total <= 0.0:
            raise ValueError("Total of weights must be greater than zero")
        if total - total != 0.0:
            raise ValueError("Total of weights must be finite")
        result = []
        for _ in range(k):
            point = random() * total
            low = 0
            high = n - 1
            while low < high:
                middle = (low + high) // 2
                if point < cum_weights[middle]:
                    high = middle
                else:
                    low = middle + 1
            result.append(population[low])
        return result

    def uniform(self, a, b):
        return a + (b - a) * self.random()

    def gauss(self, mu=0.0, sigma=1.0):
        # Two values come from two random numbers; the second one waits.
        z = self.gauss_next
        self.gauss_next = None
        if z is None:
            angle = self.random() * _math.tau
            radius = _math.sqrt(-2.0 * _math.log(1.0 - self.random()))
            z = _math.cos(angle) * radius
            self.gauss_next = _math.sin(angle) * radius
        return mu + z * sigma


_Generator().equip(Random)

_inst = Random()
seed = _inst.seed
random = _inst.random
getrandbits = _inst.getrandbits
randrange = _inst.randrange
randint = _inst.randint
choice = _inst.choice
shuffle = _inst.shuffle
sample = _inst.sample
choices = _inst.choices
uniform = _inst.uniform
gauss = _inst.gauss
getstate = _inst.getstate
setstate = _inst.setstate
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"random",
    kind: NativeModuleKind::ImportAndExtend,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    let generator = create_type(module, c"_Generator");
    GENERATOR_TYPE.store(generator, Ordering::Release);
    for (name, callback) in METHODS {
        bind_type_method(generator, name, *callback);
    }
    assert!(
        execute_inline_module!(
            module,
            "inline/random.rs#COMPATIBILITY_SOURCE",
            COMPATIBILITY_SOURCE
        ),
        "embedded random compatibility layer failed"
    );
}

unsafe extern "C" fn new_generator(_argc: c_int, _stack: ffi::py_StackRef) -> bool {
    let mut roots = RootFrame::new();
    let state = Twister::UNSEEDED;
    roots
        .object_with_userdata(GENERATOR_TYPE.load(Ordering::Acquire), 0, state)
        .map_or_else(
            || runtime_error(c"random generator does not fit the VM"),
            return_value,
        )
}

/// The state of the receiver and the argument of a method, or a raised error.
fn receiver(
    argc: c_int,
    stack: ffi::py_StackRef,
    count: usize,
) -> Option<(&'static mut Twister, Option<Value>)> {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(count, count) {
        return None;
    }
    let is_generator = |value: &Obj| value.is_instance(GENERATOR_TYPE.load(Ordering::Acquire));
    // SAFETY: the check above says that the stack has an argument.
    let owner = unsafe { Obj::read(stack) };
    // `random()` and `getrandbits()` are methods of `Random`.
    let generator = if is_generator(&owner) {
        Some(owner)
    } else {
        owner
            .dict_attribute(c"_kipferl_generator")
            .filter(is_generator)
    };
    let Some(generator) = generator else {
        type_error(c"expected a random generator");
        return None;
    };
    // SAFETY: the type check establishes Twister userdata. The stack keeps the
    // object alive, and no callback here runs Python code while it uses this.
    let state = unsafe { &mut *generator.value().userdata::<Twister>() };
    Some((state, arguments.get(1)))
}

fn integer_key(number: u64) -> Vec<u32> {
    let low = u32::try_from(number & 0xffff_ffff).unwrap_or(u32::MAX);
    match u32::try_from(number >> 32) {
        Ok(high) if high > 0 => vec![low, high],
        _ => vec![low],
    }
}

unsafe extern "C" fn seed(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some((state, Some(value))) = receiver(argc, stack, 2) else {
        return false;
    };
    let key = if value.is_none() {
        let Some(bytes) = secure_bytes(624 * 4) else {
            return runtime_error(c"OS random source failed");
        };
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect()
    } else if let Some(number) = value.integer().or_else(|| value.boolean().map(i64::from)) {
        integer_key(number.unsigned_abs())
    } else if value.is_type(ffi::py_PredefinedType_tp_float) {
        integer_key(value.number().map_or(0, float_hash))
    } else if let Some(text) = value
        .string()
        .map(String::into_bytes)
        .or_else(|| buffer(value))
    {
        text_key(text)
    } else {
        return type_error(
            c"The only supported seed types are: None,\nint, float, str, bytes, and bytearray.",
        );
    };
    *state = Twister::from_key(&key);
    let mut roots = RootFrame::new();
    let none = roots.none();
    return_value(none)
}

/// The generator that a method was called on.
fn twister(arguments: &Args) -> Result<*mut Twister, super::py_api::Raised> {
    let generator = arguments.get(0)?;
    if !generator.is_instance(GENERATOR_TYPE.load(Ordering::Acquire)) {
        return Err(raise_type_error("expected a random generator"));
    }
    // SAFETY: the type check establishes Twister userdata.
    Ok(unsafe { generator.value().userdata::<Twister>() })
}

callback!(get_state, |arguments| {
    // SAFETY: the object is alive, and nothing here changes its state.
    let state = unsafe { &*twister(arguments)? };
    Ok(Py::Tuple(
        state.state().map(|word| Py::Int(i64::from(word))).collect(),
    ))
});

callback!(set_state, |arguments| {
    let words = arguments
        .get(1)?
        .sequence()
        .ok_or_else(|| raise_type_error("state vector must be a tuple"))?;
    let words = words
        .iter()
        .map(|word| {
            word.value()
                .integer()
                .and_then(|word| u32::try_from(word).ok())
        })
        .collect::<Option<Vec<_>>>();
    let state = words
        .and_then(|words| Twister::from_state(&words))
        .ok_or_else(|| raise_value_error("state vector is the wrong size"))?;
    // SAFETY: the object is alive, and nothing else uses its state now.
    unsafe { *twister(arguments)? = state };
    Ok(Py::None)
});

unsafe extern "C" fn random(argc: c_int, stack: ffi::py_StackRef) -> bool {
    receiver(argc, stack, 1).is_some_and(|(state, _)| return_number(state.random()))
}

callback!(equip, |arguments| {
    // `Random` has these two in native code, and a subclass can replace them.
    let class = arguments.get(1)?.as_type();
    let class = class.ok_or_else(|| raise_type_error("expected a class"))?;
    bind_type_method(class, c"random", random);
    bind_type_method(class, c"getrandbits", getrandbits);
    Ok(Py::None)
});

fn return_integer(value: u64) -> bool {
    let mut roots = RootFrame::new();
    let value = roots.integer(value.cast_signed());
    return_value(value)
}

unsafe extern "C" fn getrandbits(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some((state, count)) = receiver(argc, stack, 2) else {
        return false;
    };
    let Some(count) = count.and_then(Value::integer) else {
        return type_error(c"the number of bits must be an integer");
    };
    match u32::try_from(count) {
        Err(_) if count < 0 => value_error(c"number of bits must be non-negative"),
        Ok(count) if count <= 63 => return_integer(state.bits(count)),
        _ => value_error(c"Kipferl integers have 64 bits, so getrandbits() supports at most 63"),
    }
}

/// A number from 0 to the argument, including both.
unsafe extern "C" fn up_to(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some((state, limit)) = receiver(argc, stack, 2) else {
        return false;
    };
    match limit.and_then(Value::integer).map(u64::try_from) {
        Some(Ok(limit)) => return_integer(state.up_to(limit)),
        _ => value_error(c"the limit must be a non-negative integer"),
    }
}

unsafe extern "C" fn shuffle(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some((state, Some(items))) = receiver(argc, stack, 2) else {
        return false;
    };
    let Some(length) = items.list_len() else {
        return type_error(c"Kipferl can shuffle only a list");
    };
    for last in (1..length).rev() {
        let limit = u64::try_from(last).unwrap_or(u64::MAX);
        let other = usize::try_from(state.up_to(limit)).unwrap_or(last);
        items.list_swap(last, other);
    }
    let mut roots = RootFrame::new();
    let none = roots.none();
    return_value(none)
}

#[expect(
    clippy::expect_used,
    reason = "secure_bytes(8) returns exactly eight bytes; the high bits are masked so the result fits i64."
)]
unsafe extern "C" fn secure_word(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(0, 0) {
        return false;
    }

    let Some(bytes) = secure_bytes(8) else {
        return runtime_error(c"OS random source failed");
    };

    let value =
        u64::from_le_bytes(bytes.try_into().expect("requested eight bytes")) & ((1_u64 << 62) - 1);
    let mut roots = RootFrame::new();
    let value = roots.integer(value.cast_signed());
    return_value(value)
}

pub(super) fn secure_bytes(length: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0_u8; length];
    for chunk in bytes.chunks_mut(256) {
        // SAFETY: every chunk is a distinct writable region no larger than
        // getentropy's 256-byte request limit. All supported macOS and Linux
        // release targets provide the function.
        if unsafe { getentropy(chunk.as_mut_ptr().cast(), chunk.len()) } != 0 {
            return None;
        }
    }
    Some(bytes)
}
