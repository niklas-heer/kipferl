use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const COMPATIBILITY_SOURCE: &str = r#"
from random import _kipferl_secure_word


class UUID:
    def __init__(self, hex):
        if not isinstance(hex, str):
            raise TypeError("UUID() argument must be a string")
        compact = hex.replace("urn:", "").replace("uuid:", "").strip("{}").replace("-", "")
        if len(compact) != 32:
            raise ValueError("badly formed hexadecimal UUID string")
        for digit in compact:
            if digit not in "0123456789abcdefABCDEF":
                raise ValueError(f"invalid literal for int() with base 16: {compact!r}")
        self._hex = compact.lower()
        self._bytes = bytes([int(compact[index:index + 2], 16) for index in range(0, 32, 2)])

    def __str__(self):
        value = self._hex
        return value[:8] + "-" + value[8:12] + "-" + value[12:16] + "-" + value[16:20] + "-" + value[20:]

    def __repr__(self):
        return "UUID('" + str(self) + "')"

    def __eq__(self, other):
        return isinstance(other, UUID) and self._hex == other._hex

    def __ne__(self, other):
        return not self == other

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
        return self._bytes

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
