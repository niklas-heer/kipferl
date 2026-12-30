use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const COMPATIBILITY_SOURCE: &str = r#"
from random import _kipferl_secure_word
from enum import Enum


class SafeUUID(Enum):
    safe = 0
    unsafe = -1
    unknown = None


_bytes = bytes
_int = int
_WIDTHS = (("a 32", 8), ("a 16", 4), ("a 16", 4), ("an 8", 2), ("an 8", 2), ("a 48", 12))


class UUID:
    # The parameters hide `bytes` and `int` in this method.
    def __init__(self, hex=None, bytes=None, bytes_le=None, fields=None, int=None,
                 version=None, *, is_safe=SafeUUID.unknown):
        if [hex, bytes, bytes_le, fields, int].count(None) != 4:
            raise TypeError("one of the hex, bytes, bytes_le, fields, "
                            "or int arguments must be given")
        if hex is not None:
            hex = hex.replace("urn:", "").replace("uuid:", "").strip("{}").replace("-", "")
            if len(hex) != 32:
                raise ValueError("badly formed hexadecimal UUID string")
            for digit in hex:
                if digit not in "0123456789abcdefABCDEF":
                    raise ValueError(f"invalid literal for int() with base 16: {hex!r}")
            hex = hex.lower()
        if bytes_le is not None:
            if len(bytes_le) != 16:
                raise ValueError("bytes_le is not a 16-char string")
            bytes = (bytes_le[3::-1] + bytes_le[5:3:-1] + bytes_le[7:5:-1] + bytes_le[8:])
        if bytes is not None:
            if len(bytes) != 16:
                raise ValueError("bytes is not a 16-char string")
            assert isinstance(bytes, _bytes), repr(bytes)
            hex = bytes.hex()
        if fields is not None:
            if len(fields) != 6:
                raise ValueError("fields is not a 6-tuple")
            hex = ""
            for number, (value, (bits, digits)) in enumerate(zip(fields, _WIDTHS)):
                if not 0 <= value < 1 << 4 * digits:
                    raise ValueError(f"field {number + 1} out of range (need {bits}-bit value)")
                hex += f"{value:0{digits}x}"
        if int is not None:
            # A Kipferl integer has 64 bits, so it is never too large.
            if not 0 <= int:
                raise ValueError("int is out of range (need a 128-bit value)")
            hex = f"{int:032x}"
        if version is not None:
            if not 1 <= version <= 5:
                raise ValueError("illegal version number")
            variant = "89ab"[_int(hex[16], 16) & 3]
            hex = f"{hex[:12]}{version:x}{hex[13:16]}{variant}{hex[17:]}"
        self._hex = hex
        self.is_safe = is_safe

    # The state is that of CPython. Most values need more than 64 bits.
    def __getstate__(self):
        digits = self._hex.lstrip("0") or "0"
        if len(digits) > 16 or len(digits) == 16 and digits[0] > "7":
            from copyreg import _WideInteger
            state = {"int": _WideInteger(digits)}
        else:
            state = {"int": _int(digits, 16)}
        if self.is_safe is not SafeUUID.unknown:
            state["is_safe"] = self.is_safe.value
        return state

    def __setstate__(self, state):
        value = state["int"]
        digits = f"{value:x}" if isinstance(value, _int) else value.digits
        self._hex = "0" * (32 - len(digits)) + digits
        self.is_safe = SafeUUID(state["is_safe"]) if "is_safe" in state else SafeUUID.unknown

    def __str__(self):
        value = self._hex
        return value[:8] + "-" + value[8:12] + "-" + value[12:16] + "-" + value[16:20] + "-" + value[20:]

    def __repr__(self):
        return "UUID('" + str(self) + "')"

    def __eq__(self, other):
        return isinstance(other, UUID) and self._hex == other._hex

    def __ne__(self, other):
        return not self == other

    def __hash__(self):
        return hash(self._hex)

    # The digits have a fixed length, so they sort like the numbers.
    def __lt__(self, other):
        return self._hex < other._hex if isinstance(other, UUID) else NotImplemented

    def __le__(self, other):
        return self._hex <= other._hex if isinstance(other, UUID) else NotImplemented

    def __gt__(self, other):
        return self._hex > other._hex if isinstance(other, UUID) else NotImplemented

    def __ge__(self, other):
        return self._hex >= other._hex if isinstance(other, UUID) else NotImplemented

    @property
    def version(self):
        # Only the variant of RFC 4122 has a version.
        if self._hex[16] in "89ab":
            return int(self._hex[12], 16)
        return None

    @property
    def hex(self):
        return self._hex

    @property
    def bytes(self):
        return _bytes.fromhex(self._hex)

    @property
    def int(self):
        # Most values need more than 64 bits, for which int() raises OverflowError.
        return int(self._hex, 16)


def uuid4():
    values = []
    for _ in range(16):
        values.append(_kipferl_secure_word() & 255)
    values[6] = (values[6] & 15) | 64
    values[8] = (values[8] & 63) | 128
    digits = "0123456789abcdef"
    encoded = ""
    for value in values:
        encoded += digits[value >> 4] + digits[value & 15]
    return UUID(encoded)
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"uuid",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_inline_module!(
            module,
            "inline/uuid.rs#COMPATIBILITY_SOURCE",
            COMPATIBILITY_SOURCE
        ),
        "embedded uuid compatibility layer failed"
    );
}
