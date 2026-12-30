use crate::native::{NativeModule, NativeModuleKind, Value, execute_module};

const COMPATIBILITY_SOURCE: &str = r#"
_ITEM_SIZES = {
    "b": 1, "B": 1, "u": 4,
    "h": 2, "H": 2,
    "i": 4, "I": 4,
    "l": 8, "L": 8,
    "q": 8, "Q": 8,
    "f": 4, "d": 8,
}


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
        self._values = []
        if initializer is None:
            return
        if typecode != "u":
            if isinstance(initializer, str):
                raise TypeError(f"cannot use a str to initialize an array with typecode '{typecode}'")
            if isinstance(initializer, array) and initializer.typecode == "u":
                raise TypeError(f"cannot use a unicode array to initialize an array with typecode '{typecode}'")
        for value in initializer:
            self.append(value)

    def __repr__(self):
        name = type(self).__name__
        if not self._values:
            return f"{name}('{self.typecode}')"
        content = self.tounicode() if self.typecode == "u" else self._values
        return f"{name}('{self.typecode}', {content!r})"

    def __len__(self):
        return len(self._values)

    def __iter__(self):
        return iter(self._values)

    def __getitem__(self, key):
        if isinstance(key, slice):
            return array(self.typecode, self._values[key])
        return self._values[key]

    def __setitem__(self, key, value):
        self._values[key] = self._coerce(value)

    def __contains__(self, value):
        return value in self._values

    def __add__(self, other):
        self._require_same_type(other)
        return array(self.typecode, self._values + other._values)

    def __iadd__(self, other):
        self.extend(other)
        return self

    def __mul__(self, count):
        return array(self.typecode, self._values * count)

    def __rmul__(self, count):
        return self * count

    def __imul__(self, count):
        self._values = self._values * count
        return self

    def __eq__(self, other):
        return isinstance(other, array) and self.typecode == other.typecode and self._values == other._values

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
                raise TypeError("must be real number")
            return float(value) if self.typecode == "d" else _single(float(value))
        if not isinstance(value, int):
            raise TypeError("an integer is required")
        return value

    def append(self, value):
        self._values.append(self._coerce(value))

    def extend(self, values):
        if isinstance(values, array) and self.typecode != values.typecode:
            raise TypeError("can only extend with array of same kind")
        for value in values:
            self.append(value)

    def pop(self, index=-1):
        return self._values.pop(index)

    def insert(self, index, value):
        self._values.insert(index, self._coerce(value))

    def remove(self, value):
        self._values.remove(value)

    def index(self, value):
        return self._values.index(value)

    def count(self, value):
        return self._values.count(value)

    def reverse(self):
        self._values.reverse()

    def tolist(self):
        return self._values.copy()

    def tounicode(self):
        if self.typecode != "u":
            raise ValueError("tounicode() may only be called on unicode type arrays")
        return "".join(self._values)

    def fromunicode(self, text):
        if self.typecode != "u":
            raise ValueError("fromunicode() may only be called on unicode type arrays")
        if not isinstance(text, str):
            raise TypeError(f"fromunicode() argument must be str, not {type(text).__name__}")
        self.extend(text)

    def tobytes(self):
        import struct
        if len(self._values) == 0:
            return b""
        if self.typecode == "u":
            return struct.pack(f"<{len(self._values)}I", *[ord(value) for value in self._values])
        return struct.pack("<" + str(len(self._values)) + self.typecode, *self._values)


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
    if !execute_module(module, COMPATIBILITY_SOURCE) {
        // SAFETY: module initialization failed with an active PocketPy
        // exception; print it before aborting startup so embedded-source
        // regressions remain diagnosable.
        unsafe { kipferl_pocketpy_sys::py_printexc() };
        panic!("embedded array compatibility layer failed");
    }
}
