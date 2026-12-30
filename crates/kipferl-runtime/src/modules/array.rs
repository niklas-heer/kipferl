use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const COMPATIBILITY_SOURCE: &str = r#"
_ITEM_SIZES = {
    "b": 1, "B": 1, "u": 4,
    "h": 2, "H": 2,
    "i": 4, "I": 4,
    "l": 8, "L": 8,
    "q": 8, "Q": 8,
    "f": 4, "d": 8,
}

_LIMITS = {
    "b": (-128, 127, "signed char"),
    "B": (0, 255, "unsigned byte integer"),
    "h": (-32768, 32767, "signed short integer"),
    "H": (0, 65535, "unsigned short"),
    "i": (-2147483648, 2147483647, "signed integer"),
    "I": (0, 4294967295, "unsigned int"),
    "L": (0, 9223372036854775807, "int"),
    "Q": (0, 9223372036854775807, "int"),
}

# CPython reads these items through a wider type and names it when that overflows.
_WIDER = {"b": "h", "H": "i"}


def _integer(typecode, value):
    if not isinstance(value, int):
        index = _kipferl_special(value, "__index__")
        if index is None:
            raise TypeError(f"'{type(value).__name__}' object cannot be interpreted as an integer")
        value = index()
    if typecode not in _LIMITS:
        return int(value)
    low, high, name = _LIMITS[typecode]
    if low <= value <= high:
        return int(value)
    if value < 0 and typecode in "IL":
        raise OverflowError("can't convert negative value to unsigned int")
    if value < 0 and typecode == "Q":
        raise OverflowError("can't convert negative int to unsigned")
    if typecode in _WIDER:
        wide = _LIMITS[_WIDER[typecode]]
        if not wide[0] <= value <= wide[1]:
            name = wide[2]
    if value < low:
        raise OverflowError(f"{name} is less than minimum")
    raise OverflowError(f"{name} is greater than maximum")


def _single(value):
    # Round to 32 bits, as a C float does.
    import struct
    try:
        return struct.unpack("<f", struct.pack("<f", value))[0]
    except (ValueError, OverflowError):
        return float("inf") if value > 0 else float("-inf")


class array:
    def __init__(self, typecode, initializer=None):
        if typecode not in _ITEM_SIZES:
            raise ValueError("bad typecode (must be b, B, u, h, H, i, I, l, L, q, Q, f or d)")
        self.typecode = typecode
        self.itemsize = _ITEM_SIZES[typecode]
        self._kipferl_items = []
        if initializer is None:
            return
        if typecode != "u":
            if isinstance(initializer, str):
                raise TypeError(f"cannot use a str to initialize an array with typecode '{typecode}'")
            if isinstance(initializer, array) and initializer.typecode == "u":
                raise TypeError(f"cannot use a unicode array to initialize an array with typecode '{typecode}'")
        if isinstance(initializer, (bytes, bytearray)):
            self.frombytes(initializer)
            return
        for value in initializer:
            self.append(value)

    def __repr__(self):
        name = type(self).__name__
        if not self._kipferl_items:
            return f"{name}('{self.typecode}')"
        content = self.tounicode() if self.typecode == "u" else self._kipferl_items
        return f"{name}('{self.typecode}', {content!r})"

    def __len__(self):
        return len(self._kipferl_items)

    def __iter__(self):
        return iter(self._kipferl_items)

    def __getitem__(self, key):
        if isinstance(key, slice):
            return array(self.typecode, self._kipferl_items[key])
        return self._kipferl_items[key]

    def __setitem__(self, key, value):
        self._kipferl_items[key] = self._coerce(value)

    def __contains__(self, value):
        return value in self._kipferl_items

    def __add__(self, other):
        self._require_same_type(other)
        return array(self.typecode, self._kipferl_items + other._kipferl_items)

    def __iadd__(self, other):
        self.extend(other)
        return self

    def __mul__(self, count):
        return array(self.typecode, self._kipferl_items * count)

    def __rmul__(self, count):
        return self * count

    def __imul__(self, count):
        self._kipferl_items = self._kipferl_items * count
        return self

    def __eq__(self, other):
        return isinstance(other, array) and self.typecode == other.typecode and self._kipferl_items == other._kipferl_items

    def __ne__(self, other):
        return not self == other

    def _require_same_type(self, other):
        if not isinstance(other, array) or self.typecode != other.typecode:
            raise TypeError("bad argument type for built-in operation")

    def _coerce(self, value):
        if self.typecode == "u":
            if not isinstance(value, str) or len(value) != 1:
                raise TypeError("array item must be unicode character")
            return value
        if self.typecode in ("f", "d"):
            if not isinstance(value, (int, float)):
                convert = _kipferl_special(value, "__float__")
                if convert is None:
                    raise TypeError(f"must be real number, not {type(value).__name__}")
                value = convert()
            return float(value) if self.typecode == "d" else _single(float(value))
        return _integer(self.typecode, value)

    def append(self, value):
        self._kipferl_items.append(self._coerce(value))

    def extend(self, values):
        if isinstance(values, array) and self.typecode != values.typecode:
            raise TypeError("can only extend with array of same kind")
        for value in values:
            self.append(value)

    def pop(self, index=-1):
        return self._kipferl_items.pop(index)

    def insert(self, index, value):
        self._kipferl_items.insert(index, self._coerce(value))

    def remove(self, value, /):
        if value not in self._kipferl_items:
            raise ValueError("array.remove(x): x not in array")
        self._kipferl_items.remove(value)

    def index(self, value, start=0, stop=0x7fffffffffffffff, /):
        try:
            return self._kipferl_items.index(value, start, stop)
        except ValueError:
            raise ValueError("array.index(x): x not in array") from None

    def count(self, value, /):
        return self._kipferl_items.count(value)

    def reverse(self):
        self._kipferl_items.reverse()

    def tolist(self):
        return self._kipferl_items.copy()

    def tounicode(self):
        if self.typecode != "u":
            raise ValueError("tounicode() may only be called on unicode type arrays")
        return "".join(self._kipferl_items)

    def fromunicode(self, text):
        if self.typecode != "u":
            raise ValueError("fromunicode() may only be called on unicode type arrays")
        if not isinstance(text, str):
            raise TypeError(f"fromunicode() argument must be str, not {type(text).__name__}")
        self.extend(text)

    def _struct_code(self):
        # "=" makes "l" and "L" four bytes wide.
        return {"u": "I", "l": "q", "L": "Q"}.get(self.typecode, self.typecode)

    def tobytes(self):
        import struct
        if len(self._kipferl_items) == 0:
            return b""
        values = self._kipferl_items
        if self.typecode == "u":
            values = [ord(value) for value in values]
        return struct.pack(f"={len(values)}{self._struct_code()}", *values)

    def frombytes(self, data):
        import struct
        if isinstance(data, array):
            if data.itemsize != 1:
                raise TypeError("a bytes-like object is required")
            data = data.tobytes()
        elif not isinstance(data, (bytes, bytearray)):
            raise TypeError(f"a bytes-like object is required, not '{type(data).__name__}'")
        if not isinstance(data, bytes):
            # bytes() and iter() of the engine do not take a bytearray.
            data = bytes([data[index] for index in range(len(data))])
        if len(data) % self.itemsize != 0:
            raise ValueError("bytes length not a multiple of item size")
        count = len(data) // self.itemsize
        if count == 0:
            return
        values = struct.unpack(f"={count}{self._struct_code()}", data)
        if self.typecode == "u":
            values = [chr(value) for value in values]
        self._kipferl_items.extend(values)


typecodes = "bBuhHiIlLqQfd"
ArrayType = array
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"array",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

#[expect(
    clippy::panic,
    reason = "Initialization runs before user code; failure to compile the checked-in compatibility source is a fatal runtime build defect."
)]
fn initialize(module: Value) {
    if !execute_inline_module!(
        module,
        "inline/array.rs#COMPATIBILITY_SOURCE",
        COMPATIBILITY_SOURCE
    ) {
        // SAFETY: module initialization failed with an active PocketPy
        // exception; print it before aborting startup so embedded-source
        // regressions remain diagnosable.
        unsafe { kipferl_pocketpy_sys::py_printexc() };
        panic!("embedded array compatibility layer failed");
    }
}
