// The operators of int, float and bool, and the conversions from text and to text. A bool counts
// as the int 0 or 1 in every operator, as in CPython. An int has 64 bits: a result that does not
// fit raises OverflowError. Included by vendor/pocketpy.c.

#include <ctype.h>
#include <errno.h>
#include <math.h>

// NaN
//
// A float is a value here, not an object. That is no difference for a program but for a NaN, which
// is equal to nothing: a list or dict finds only the same object. So each new NaN gets a number in
// `extra`, which its copies keep. The bits of the NaN stay as they are.

static int k_nan_number(void) { return (int)++pk_current_vm->nan_count; }

static py_i64 k_nan_hash(int number) { return (py_i64)((uint64_t)(uint32_t)number * 0x9E3779B97F4A7C15u >> 1); }

// Operands

typedef enum { K_NO_NUMBERS, K_INTS, K_FLOATS } k_operand_kind;

typedef struct {
    py_i64 a, b;  // the values of ints and bools
    double x, y;  // the values as floats; not set for K_INTS
    bool mixed;   // one is a float and the other is not
} k_operands;

static bool k_is_int(py_Ref value, py_i64* out) {
    if(value->type == tp_int) *out = value->_i64;
    else if(value->type == tp_bool) *out = value->_bool;
    else return false;
    return true;
}

static k_operand_kind k_read_operands(py_Ref argv, k_operands* in) {
    bool a_is_int = k_is_int(&argv[0], &in->a);
    bool b_is_int = k_is_int(&argv[1], &in->b);
    if(a_is_int && b_is_int) return K_INTS;
    if(!a_is_int && argv[0].type != tp_float) return K_NO_NUMBERS;
    if(!b_is_int && argv[1].type != tp_float) return K_NO_NUMBERS;
    in->x = a_is_int ? (double)in->a : argv[0]._f64;
    in->y = b_is_int ? (double)in->b : argv[1]._f64;
    in->mixed = a_is_int || b_is_int;
    return K_FLOATS;
}

// An operator on numbers: `ints` and `floats` are statements that set the return value
#define K_NUMBER_OPERATOR(name, ints, floats)                                                      \
    static bool number##name(int argc, py_Ref argv) {                                              \
        PY_CHECK_ARGC(2);                                                                          \
        k_operands in;                                                                             \
        switch(k_read_operands(argv, &in)) {                                                       \
            case K_INTS: ints; return true;                                                        \
            case K_FLOATS: floats; return true;                                                    \
            case K_NO_NUMBERS: py_newnotimplemented(py_retval()); return true;                     \
        }                                                                                          \
        c11__unreachable();                                                                        \
    }

// Arithmetic

#define K_CHECKED(function)                                                                        \
    {                                                                                              \
        py_i64 out;                                                                                \
        if(function(in.a, in.b, &out)) return pk_int_overflow();                                   \
        py_newint(py_retval(), out);                                                               \
    }

K_NUMBER_OPERATOR(__add__, K_CHECKED(__builtin_add_overflow), py_newfloat(py_retval(), in.x + in.y))
K_NUMBER_OPERATOR(__sub__, K_CHECKED(__builtin_sub_overflow), py_newfloat(py_retval(), in.x - in.y))
K_NUMBER_OPERATOR(__mul__, K_CHECKED(__builtin_mul_overflow), py_newfloat(py_retval(), in.x * in.y))

static int k_bit_length(uint64_t value) { return value ? 64 - __builtin_clzll(value) : 0; }

// The quotient of two ints, rounded once. Ints above 2**53 are not exact as floats, so dividing
// the floats would round three times.
static double k_divide_ints(py_i64 a, py_i64 b) {
    const py_i64 exact = (py_i64)1 << 53;
    if(a >= -exact && a <= exact && b >= -exact && b <= exact) return (double)a / (double)b;
    uint64_t numerator = u64_abs(a), denominator = u64_abs(b);
    if(numerator == 0) return copysign(0.0, (double)b);
    // Enough bits for a quotient of at least 55 bits. The last bit then says if there is a rest.
    int shift = 56 + k_bit_length(denominator) - k_bit_length(numerator);
    if(shift < 0) shift = 0;
    unsigned __int128 wide = (unsigned __int128)numerator << shift;
    uint64_t quotient = (uint64_t)(wide / denominator);
    if(wide % denominator != 0) quotient |= 1;
    double result = ldexp((double)quotient, -shift);
    return (a < 0) == (b < 0) ? result : -result;
}

K_NUMBER_OPERATOR(
    __truediv__,
    {
        if(in.b == 0) return ZeroDivisionError("division by zero");
        py_newfloat(py_retval(), k_divide_ints(in.a, in.b));
    },
    {
        if(in.y == 0.0) return ZeroDivisionError("float division by zero");
        py_newfloat(py_retval(), in.x / in.y);
    })

K_NUMBER_OPERATOR(
    __floordiv__,
    {
        if(in.b == 0) return ZeroDivisionError("integer division or modulo by zero");
        if(in.a == INT64_MIN && in.b == -1) return pk_int_overflow();
        py_newint(py_retval(), cpy312__int_floordiv(in.a, in.b));
    },
    {
        if(in.y == 0.0) return ZeroDivisionError("float floor division by zero");
        double quotient;
        double rest;
        cpy312__float_divmod(in.x, in.y, &quotient, &rest);
        py_newfloat(py_retval(), quotient);
    })

K_NUMBER_OPERATOR(
    __mod__,
    {
        if(in.b == 0) return ZeroDivisionError("integer modulo by zero");
        py_newint(py_retval(), cpy312__int_mod(in.a, in.b));
    },
    {
        if(in.y == 0.0) return ZeroDivisionError("float modulo");
        double quotient;
        double rest;
        cpy312__float_divmod(in.x, in.y, &quotient, &rest);
        py_newfloat(py_retval(), rest);
    })

K_NUMBER_OPERATOR(
    __divmod__,
    {
        if(in.b == 0) return ZeroDivisionError("integer division or modulo by zero");
        if(in.a == INT64_MIN && in.b == -1) return pk_int_overflow();
        py_Ref pair = py_newtuple(py_retval(), 2);
        py_newint(&pair[0], cpy312__int_floordiv(in.a, in.b));
        py_newint(&pair[1], cpy312__int_mod(in.a, in.b));
    },
    {
        if(in.y == 0.0) return ZeroDivisionError("float divmod()");
        double quotient;
        double rest;
        cpy312__float_divmod(in.x, in.y, &quotient, &rest);
        py_Ref pair = py_newtuple(py_retval(), 2);
        py_newfloat(&pair[0], quotient);
        py_newfloat(&pair[1], rest);
    })

static bool k_negative_float_power(double base, double exponent);

static bool k_float_power(double base, double exponent) {
    if(base == 0.0 && exponent < 0.0 && isfinite(exponent)) {
        return ZeroDivisionError("0.0 cannot be raised to a negative power");
    }
    bool finite = isfinite(base) && isfinite(exponent);
    if(finite && base < 0.0 && exponent != floor(exponent)) {
        return k_negative_float_power(base, exponent);  // a complex number
    }
    double result = dmath_pow(base, exponent);
    if(finite && isinf(result)) {
        py_TValue arguments[2];
        py_newint(&arguments[0], ERANGE);
        py_newstr(&arguments[1], "Numerical result out of range");
        if(!py_tpcall(pk_current_vm->tp_OverflowError, 2, arguments)) return false;
        return py_raise(py_retval());
    }
    py_newfloat(py_retval(), result);
    return true;
}

static bool k_int_power(py_i64 base, py_i64 exponent) {
    if(exponent < 0) return k_float_power((double)base, (double)exponent);
    py_i64 result = 1;
    while(true) {
        if((exponent & 1) && __builtin_mul_overflow(result, base, &result)) {
            return pk_int_overflow();
        }
        exponent >>= 1;
        if(!exponent) break;
        // the remaining bits multiply at least this square into the result
        if(__builtin_mul_overflow(base, base, &base)) return pk_int_overflow();
    }
    py_newint(py_retval(), result);
    return true;
}

K_NUMBER_OPERATOR(__pow__, return k_int_power(in.a, in.b), return k_float_power(in.x, in.y))

// Comparisons. An int above 2**53 may round to the float next to it. Rounding keeps the order, so
// only equal floats need a second look at the ints.

static int k_order_of_equal_floats(const k_operands* in, bool a_is_float) {
    double number = a_is_float ? in->x : in->y;
    py_i64 other = a_is_float ? in->b : in->a;
    int order;  // of the float against the int
    if(number >= 9223372036854775808.0) order = 1;
    else order = ((py_i64)number > other) - ((py_i64)number < other);
    return a_is_float ? order : -order;
}

#define K_COMPARISON(name, op)                                                                     \
    K_NUMBER_OPERATOR(name, py_newbool(py_retval(), in.a op in.b), {                               \
        bool result = in.mixed && in.x == in.y                                                     \
                          ? k_order_of_equal_floats(&in, argv[0].type == tp_float) op 0            \
                          : in.x op in.y;                                                          \
        py_newbool(py_retval(), result);                                                           \
    })

K_COMPARISON(__eq__, ==)
K_COMPARISON(__ne__, !=)
K_COMPARISON(__lt__, <)
K_COMPARISON(__le__, <=)
K_COMPARISON(__gt__, >)
K_COMPARISON(__ge__, >=)

// Bits. Two bools give a bool.

#define K_BITWISE(name, op)                                                                        \
    K_NUMBER_OPERATOR(                                                                             \
        name,                                                                                      \
        {                                                                                          \
            py_i64 bits = in.a op in.b;                                                            \
            if(argv[0].type == tp_bool && argv[1].type == tp_bool) py_newbool(py_retval(), bits);  \
            else py_newint(py_retval(), bits);                                                     \
        },                                                                                         \
        py_newnotimplemented(py_retval()))

K_BITWISE(__and__, &)
K_BITWISE(__or__, |)
K_BITWISE(__xor__, ^)

// A shift count outside 0..63 is undefined in C
static bool k_shift_left(py_i64 value, py_i64 count) {
    if(count < 0) return ValueError("negative shift count");
    py_i64 result = 0;
    if(value != 0) {
        if(count >= 64) return pk_int_overflow();
        result = (py_i64)((uint64_t)value << count);
        if(result >> count != value) return pk_int_overflow();
    }
    py_newint(py_retval(), result);
    return true;
}

static bool k_shift_right(py_i64 value, py_i64 count) {
    if(count < 0) return ValueError("negative shift count");
    py_newint(py_retval(), value >> (count > 63 ? 63 : count));
    return true;
}

K_NUMBER_OPERATOR(__lshift__,
                  return k_shift_left(in.a, in.b),
                  py_newnotimplemented(py_retval()))
K_NUMBER_OPERATOR(__rshift__,
                  return k_shift_right(in.a, in.b),
                  py_newnotimplemented(py_retval()))

static void k_number__register(void) {
    const struct {
        py_Name name;
        py_CFunction function;
        bool of_floats;
    } operators[] = {
        {__add__, number__add__, true},
        {__sub__, number__sub__, true},
        {__mul__, number__mul__, true},
        {__truediv__, number__truediv__, true},
        {__floordiv__, number__floordiv__, true},
        {__mod__, number__mod__, true},
        {__divmod__, number__divmod__, true},
        {__pow__, number__pow__, true},
        {__eq__, number__eq__, true},
        {__ne__, number__ne__, true},
        {__lt__, number__lt__, true},
        {__le__, number__le__, true},
        {__gt__, number__gt__, true},
        {__ge__, number__ge__, true},
        {__and__, number__and__, false},
        {__or__, number__or__, false},
        {__xor__, number__xor__, false},
        {__lshift__, number__lshift__, false},
        {__rshift__, number__rshift__, false},
    };
    for(int i = 0; i < (int)(sizeof(operators) / sizeof(operators[0])); i++) {
        py_bindmagic(tp_int, operators[i].name, operators[i].function);
        py_bindmagic(tp_bool, operators[i].name, operators[i].function);
        if(operators[i].of_floats) {
            py_bindmagic(tp_float, operators[i].name, operators[i].function);
        }
    }
}

// Rounding

static bool k_round_int(py_i64 value, py_i64 digits) {
    uint64_t magnitude = u64_abs(value);
    if(digits < 0) {
        uint64_t scale = 1;
        for(py_i64 i = digits; i < 0 && scale; i++) {
            if(__builtin_mul_overflow(scale, 10, &scale)) scale = 0;
        }
        // beyond 10**19 every int is less than half of the scale
        uint64_t rest = scale ? magnitude % scale : magnitude;
        magnitude -= rest;
        if(scale) {
            bool is_odd = magnitude / scale % 2;
            bool up = rest > scale - rest || (rest == scale - rest && is_odd);
            if(up && __builtin_add_overflow(magnitude, scale, &magnitude)) return pk_int_overflow();
        }
    }
    if(magnitude > (uint64_t)INT64_MAX + (value < 0)) return pk_int_overflow();
    py_newint(py_retval(), (py_i64)(value < 0 ? 0 - magnitude : magnitude));
    return true;
}

// The float next to `value` rounded to `digits` decimal places. The C library rounds the exact
// decimal value and takes the even digit in the middle, as CPython does.
static bool k_round_float(double value, py_i64 digits) {
    double result = value;
    char text[400];
    if(!isfinite(value) || value == 0.0 || digits > 323) {
        // nothing to round
    } else if(digits >= 0) {
        int length = snprintf(text, sizeof(text), "%.*f", (int)digits, value);
        // more characters than this buffer holds only occur when every digit is kept
        if(length < (int)sizeof(text)) result = strtod(text, NULL);
    } else {
        // the position of the first digit
        snprintf(text, sizeof(text), "%.17e", value);
        int exponent = atoi(strchr(text, 'e') + 1);
        double magnitude = fabs(value);
        py_i64 kept = digits < -400 ? -1 : exponent + digits + 1;
        if(kept > 0) {
            snprintf(text, sizeof(text), "%.*e", (int)kept - 1, value);
            result = strtod(text, NULL);
        } else {
            result = 0.0;
            if(kept == 0) {
                // above the middle between 0 and the next power of ten; 330 digits are exact
                snprintf(text, sizeof(text), "%.330e", magnitude);
                bool above = text[0] > '5' || (text[0] == '5' && text[2 + strspn(text + 2, "0")] != 'e');
                if(above) {
                    snprintf(text, sizeof(text), "1e%d", exponent + 1);
                    result = strtod(text, NULL);
                }
            }
            result = copysign(result, value);
        }
        if(isinf(result)) {
            return py_exception(pk_current_vm->tp_OverflowError,
                                "rounded value too large to represent");
        }
    }
    py_newfloat(py_retval(), result);
    return true;
}

static bool k_round_to_int(double value) {
    double rounded = round(value);
    if(fabs(value - rounded) == 0.5) rounded = 2.0 * round(value / 2.0);
    py_i64 result;
    if(!pk_float_to_i64(rounded, &result)) return false;
    py_newint(py_retval(), result);
    return true;
}

// sum(). The rounding errors of floats are added up on the side, as CPython does since 3.12.
static void k_add_errors(py_Ref total, double errors) {
    if(total->type == tp_float && errors != 0.0 && isfinite(errors)) total->_f64 += errors;
}

static bool builtins_sum(int argc, py_Ref argv) {
    const char* join = argv[1].type == tp_str ? "strings [use ''" : NULL;
    if(argv[1].type == tp_bytes) join = "bytes [use b''";
    if(join) return TypeError("sum() can't sum %s.join(seq) instead]", join);
    if(!py_iter(&argv[0])) return false;
    py_push(py_retval());
    py_push(&argv[1]);
    double errors = 0.0;
    int found;
    while((found = py_next(py_peek(-2))) == 1) {
        py_Ref total = py_peek(-1);
        py_Ref item = py_retval();
        py_i64 number, item_number;
        if(total->type == tp_float && (item->type == tp_float || k_is_int(item, &number))) {
            double x = total->_f64;
            double y = item->type == tp_float ? item->_f64 : (double)number;
            double next = x + y;
            if(item->type == tp_float) errors += fabs(x) >= fabs(y) ? (x - next) + y : (y - next) + x;
            total->_f64 = next;
            continue;
        }
        if(k_is_int(total, &number) && k_is_int(item, &item_number)) {
            if(__builtin_add_overflow(number, item_number, &number)) return pk_int_overflow();
            py_newint(total, number);
            continue;
        }
        k_add_errors(total, errors);
        errors = 0.0;
        if(!py_binaryadd(total, item)) return false;
        *py_peek(-1) = *py_retval();
    }
    if(found < 0) return false;
    k_add_errors(py_peek(-1), errors);
    py_assign(py_retval(), py_peek(-1));
    py_shrink(2);
    return true;
}

// math.floor(), math.ceil() and math.trunc() keep an int as it is and ask other objects. Gives 1,
// 0 if `value` needs to be rounded as a float, or -1 for an error.
static int k_round_without_float(py_Ref value, const char* method) {
    py_i64 number;
    if(k_is_int(value, &number)) {
        py_newint(py_retval(), number);
        return 1;
    }
    if(value->type == tp_float) return 0;
    py_Ref function = py_tpfindmagic(value->type, py_name(method));
    if(!function) return 0;
    return py_call(function, 1, value) ? 1 : -1;
}

// From text

// The first of the ten digits of every script (Unicode 15.0, as in CPython 3.12). They follow
// each other in the order of their value.
static const uint32_t k_decimal_zeros[] = {
    0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66, 0xde6,
    0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90, 0x1b50,
    0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0, 0xff10, 0x104a0,
    0x10d30, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450, 0x114d0, 0x11650, 0x116c0,
    0x11730, 0x118e0, 0x11950, 0x11c50, 0x11d50, 0x11da0, 0x11f50, 0x16a60, 0x16ac0, 0x16b50,
    0x1d7ce, 0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e950, 0x1fbf0,
};

// The value of a decimal digit, or -1
static int k_decimal_value(uint32_t c) {
    int low = 0, high = (int)(sizeof(k_decimal_zeros) / sizeof(k_decimal_zeros[0]));
    while(low < high) {
        int middle = (low + high) / 2;
        if(k_decimal_zeros[middle] <= c) low = middle + 1;
        else high = middle;
    }
    if(low == 0 || c - k_decimal_zeros[low - 1] > 9) return -1;
    return (int)(c - k_decimal_zeros[low - 1]);
}

typedef struct {
    char* data;  // ends with a zero byte
    int size;
    char* memory;
    char small[64];
} k_number_text;

static bool k_is_space(char c) { return c == ' ' || (c >= '\t' && c <= '\r'); }

// The text of a number in ASCII, without the space around it. A character that no number has
// becomes '?'. Release `out->memory` after use.
static void k_read_number_text(k_number_text* out, c11_sv text, bool is_bytes) {
    out->memory = text.size < (int)sizeof(out->small) ? NULL : PK_MALLOC(text.size + 1);
    char* data = out->memory ? out->memory : out->small;
    bool is_ascii = true;
    for(int i = 0; i < text.size && is_ascii; i++)
        is_ascii = (unsigned char)text.data[i] < 128;
    int size = 0;
    if(is_ascii || is_bytes) {
        for(; size < text.size; size++)
            data[size] = (unsigned char)text.data[size] < 128 && text.data[size] ? text.data[size] : '?';
    } else {
        c11_sv spaces = {K_WHITE_SPACE, sizeof(K_WHITE_SPACE) - 1};
        for(int i = 0; i < text.size;) {
            c11_sv character = {text.data + i, k_utf8_size(text.data + i, text.size - i)};
            i += character.size;
            if(k_find_bytes(spaces, character, 0, spaces.size) >= 0) {
                data[size++] = ' ';
            } else if(character.size == 1) {
                data[size++] = character.data[0] ? character.data[0] : '?';
            } else {
                int value = k_decimal_value(c11__u8_value(character.size, character.data));
                data[size++] = value < 0 ? '?' : (char)('0' + value);
            }
        }
    }
    while(size > 0 && k_is_space(data[size - 1]))
        size--;
    while(size > 0 && k_is_space(data[0])) {
        data++;
        size--;
    }
    data[size] = '\0';
    out->data = data;
    out->size = size;
}

// The value of a digit in bases up to 36, or 36
static int k_base36_value(char c) {
    if(c >= '0' && c <= '9') return c - '0';
    if(c >= 'a' && c <= 'z') return c - 'a' + 10;
    if(c >= 'A' && c <= 'Z') return c - 'A' + 10;
    return 36;
}

typedef enum { K_INT_INVALID, K_INT_TOO_LARGE, K_INT_VALID } k_int_result;

static k_int_result k_parse_int(const char* p, int base, py_i64* out) {
    bool negative = *p == '-';
    if(*p == '-' || *p == '+') p++;
    bool only_zeros = false;
    if(p[0] == '0' && (base == 0 || base == 2 || base == 8 || base == 16)) {
        int prefix = k_base36_value(p[1]) == 33   ? 16
                     : k_base36_value(p[1]) == 24 ? 8
                     : k_base36_value(p[1]) == 11 ? 2
                                                 : 0;
        if(prefix != 0 && (base == 0 || base == prefix)) {
            base = prefix;
            p += 2;
            if(*p == '_') p++;
        } else if(base == 0) {
            only_zeros = true;  // 012 is ambiguous, 00 is not
        }
    }
    if(base == 0) base = 10;
    uint64_t value = 0;
    bool fits = true;
    do {
        // here a digit has to follow: at the start and after an underscore
        if(k_base36_value(*p) >= base) return K_INT_INVALID;
        for(; k_base36_value(*p) < base; p++) {
            fits = fits && !__builtin_mul_overflow(value, (uint64_t)base, &value) &&
                   !__builtin_add_overflow(value, (uint64_t)k_base36_value(*p), &value);
            if(only_zeros && *p != '0') return K_INT_INVALID;
        }
    } while(*p++ == '_');
    if(p[-1] != '\0') return K_INT_INVALID;
    if(!fits || value > (uint64_t)INT64_MAX + negative) return K_INT_TOO_LARGE;
    *out = (py_i64)(negative ? 0 - value : value);
    return K_INT_VALID;
}

// Moves digits with single underscores between them from `*p` to `*to`, without the underscores.
// False if there is no digit or an underscore has no digit after it.
static bool k_move_digits(char** p, char** to) {
    char* in = *p;
    do {
        if(!isdigit((unsigned char)*in)) return false;
        while(isdigit((unsigned char)*in))
            *(*to)++ = *in++;
    } while(*in++ == '_');
    *p = in - 1;
    return true;
}

static bool k_parse_float(char* text, double* out) {
    char* p = text;
    bool negative = *p == '-';
    if(*p == '-' || *p == '+') p++;
    static const char* const names[] = {"inf", "infinity", "nan"};
    for(int i = 0; i < 3; i++) {
        const char* name = names[i];
        const char* q = p;
        while(*name && tolower((unsigned char)*q) == *name) {
            name++;
            q++;
        }
        if(*name || *q) continue;
        *out = copysign(i == 2 ? NAN : INFINITY, negative ? -1.0 : 1.0);
        return true;
    }
    // the text only gets shorter, so it can stay where it is
    char* number = p;
    char* to = p;
    bool has_digits = isdigit((unsigned char)*p);
    if(has_digits && !k_move_digits(&p, &to)) return false;
    if(*p == '.') {
        p++;
        *to++ = '.';
        if(isdigit((unsigned char)*p)) {
            has_digits = true;
            if(!k_move_digits(&p, &to)) return false;
        }
    }
    if(!has_digits) return false;
    if(*p == 'e' || *p == 'E') {
        p++;
        *to++ = 'e';
        if(*p == '-' || *p == '+') *to++ = *p++;
        if(!k_move_digits(&p, &to)) return false;
    }
    if(*p != '\0') return false;
    *to = '\0';
    double value = strtod(number, NULL);
    *out = negative ? -value : value;
    return true;
}

// The bytes object for a bytes or bytearray. Gives 1, 0 for another type or -1 for an error.
static int k_to_bytes(py_Ref value, py_TValue* bytes) {
    *bytes = *value;
    if(value->type == tp_bytes) return 1;
    if(!k_is_bytearray(value->type)) return 0;
    py_Ref method = py_tpfindname(value->type, py_name("__bytes__"));
    if(!method) return 0;
    if(!py_call(method, 1, value)) return -1;
    *bytes = *py_retval();
    return 1;
}

// The text in `value`, a str, bytes or bytearray. Gives 1, 0 for another type or -1 for an error.
static int k_text_of_number(py_Ref value, k_number_text* out) {
    if(value->type == tp_str) {
        k_read_number_text(out, py_tosv(value), false);
        return 1;
    }
    py_TValue bytes;
    int found = k_to_bytes(value, &bytes);
    if(found != 1) return found;
    int size;
    const char* data = (const char*)py_tobytes(&bytes, &size);
    k_read_number_text(out, (c11_sv){data, size}, true);
    return 1;
}

// The result of `method` of an object. Gives 1, 0 without such a method or -1 for an error.
static int k_convert(py_Ref value, const char* method, py_Type type, const char* kind) {
    py_Ref function = py_tpfindmagic(value->type, py_name(method));
    if(!function) return 0;
    if(!py_call(function, 1, value)) return -1;
    py_Type found = py_retval()->type;
    if(found == type) return 1;
    if(type == tp_float) {
        TypeError("%t.%s returned non-%s (type %t)", value->type, method, kind, found);
    } else {
        TypeError("%s returned non-%s (type %t)", method, kind, found);
    }
    return -1;
}

// The float for a number or an object with `__float__` or `__index__`. Gives 1, 0 or -1.
static int k_to_float(py_Ref value, double* out) {
    py_i64 number;
    if(value->type == tp_float) {
        *out = value->_f64;
        return 1;
    }
    if(k_is_int(value, &number)) {
        *out = (double)number;
        return 1;
    }
    int found = k_convert(value, "__float__", tp_float, "float");
    if(found == 1) *out = py_retval()->_f64;
    if(found != 0) return found;
    found = k_to_index(value, &number);
    if(found == 1) *out = (double)number;
    return found;
}

static bool int__new__(int argc, py_Ref argv) {
    if(argc > 3) return TypeError("int() takes at most 2 arguments (%d given)", argc - 1);
    py_i64 result = 0;
    if(argc == 1) {
        py_newint(py_retval(), 0);
        return true;
    }
    py_Ref value = &argv[1];
    if(py_isnil(value)) return TypeError("int() missing string argument");
    py_i64 base = 10;
    if(argc == 2) {
        if(k_is_int(value, &result)) {
            py_newint(py_retval(), result);
            return true;
        }
        if(value->type == tp_float) {
            if(!pk_float_to_i64(value->_f64, &result)) return false;
            py_newint(py_retval(), result);
            return true;
        }
    } else {
        if(!k_check_index(&argv[2], &base)) return false;
        if(base != 0 && (base < 2 || base > 36)) {
            return ValueError("int() base must be >= 2 and <= 36, or 0");
        }
    }
    k_number_text text;
    int found = k_text_of_number(value, &text);
    if(found < 0) return false;
    if(found == 0) {
        if(argc == 3) return TypeError("int() can't convert non-string with explicit base");
        found = k_convert(value, "__int__", tp_int, "int");
        if(found == 0) {
            found = k_to_index(value, &result);
            if(found == 1) py_newint(py_retval(), result);
        }
        if(found == 0) {
            return TypeError("int() argument must be a string, a bytes-like object or a real "
                             "number, not '%t'",
                             value->type);
        }
        return found == 1;
    }
    // a zero in the text is a '?' here, so the text ends where the C string does
    k_int_result parsed = k_parse_int(text.data, (int)base, &result);
    if(text.memory) PK_FREE(text.memory);
    if(parsed == K_INT_TOO_LARGE) return pk_int_overflow();
    if(parsed == K_INT_INVALID) {
        // the text of a bytearray is shown as bytes
        if(value->type != tp_str && value->type != tp_bytes) {
            if(!py_tpcall(tp_bytes, 1, value)) return false;
            value = py_retval();
        }
        if(!py_repr(value)) return false;
        c11_sv repr = py_tosv(py_retval());
        return ValueError("invalid literal for int() with base %d: %v", (int)base, repr);
    }
    py_newint(py_retval(), result);
    return true;
}

static bool float__new__(int argc, py_Ref argv) {
    if(argc > 2) return TypeError("float expected at most 1 argument, got %d", argc - 1);
    double result = 0.0;
    if(argc == 2) {
        py_Ref value = &argv[1];
        if(value->type == tp_float) {
            *py_retval() = *value;  // the same object, which counts for a NaN
            return true;
        }
        k_number_text text;
        int found = k_text_of_number(value, &text);
        if(found < 0) return false;
        if(found == 1) {
            bool valid = k_parse_float(text.data, &result);
            if(text.memory) PK_FREE(text.memory);
            if(!valid) {
                if(!py_repr(value)) return false;
                c11_sv repr = py_tosv(py_retval());
                return ValueError("could not convert string to float: %v", repr);
            }
        } else {
            found = k_to_float(value, &result);
            if(found == 0) {
                return TypeError("float() argument must be a string or a real number, not '%t'",
                                 value->type);
            }
            if(found < 0) return false;
        }
    }
    py_newfloat(py_retval(), result);
    return true;
}

// To text

// The digits that `text` ("d.ddde+XX") has, without the point, and the exponent
static int k_split_exponent(const char* text, char* digits, int* exponent) {
    int count = 0;
    for(; *text != 'e'; text++)
        if(isdigit((unsigned char)*text)) digits[count++] = *text;
    digits[count] = '\0';
    *exponent = atoi(text + 1);
    return count;
}

// The next higher last digit. All digits 9 do not occur here.
static void k_increment(char* digits, int count) {
    while(count > 1 && digits[count - 1] == '9')
        digits[--count] = '0';
    digits[count - 1]++;
}

// The shortest text that gives the same float again, as repr() writes it
static void k_write_float_repr(c11_sbuf* self, double value) {
    double magnitude = fabs(value);
    char text[40], digits[24];
    int exponent, count;
    // 15 digits are always right for a normal float; subnormal floats have fewer
    int precision = magnitude < 1e-300 ? 1 : 15;
    // The floats below a power of two are closer to it than the floats above it. A text can then
    // be right although one with the same length is nearer to the value.
    int half_exponent;
    bool is_power_of_two = frexp(magnitude, &half_exponent) == 0.5;
    for(;; precision++) {
        snprintf(text, sizeof(text), "%.*e", precision - 1, magnitude);
        count = k_split_exponent(text, digits, &exponent);
        if(precision >= 17 || strtod(text, NULL) == magnitude) break;
        if(is_power_of_two) {
            k_increment(digits, count);
            snprintf(text, sizeof(text), "%se%d", digits, exponent - (count - 1));
            if(strtod(text, NULL) == magnitude) break;
        }
    }
    while(count > 1 && digits[count - 1] == '0')
        digits[--count] = '\0';
    if(signbit(value)) c11_sbuf__write_char(self, '-');
    if(exponent < -4 || exponent >= 16) {
        c11_sbuf__write_char(self, digits[0]);
        if(count > 1) {
            c11_sbuf__write_char(self, '.');
            c11_sbuf__write_cstr(self, digits + 1);
        }
        snprintf(text, sizeof(text), "e%+03d", exponent);
        c11_sbuf__write_cstr(self, text);
        return;
    }
    // digits before the point; zeros fill up on both sides
    int whole = exponent + 1;
    if(whole <= 0) c11_sbuf__write_char(self, '0');
    for(int i = 0; i < whole; i++)
        c11_sbuf__write_char(self, i < count ? digits[i] : '0');
    c11_sbuf__write_char(self, '.');
    for(int i = whole; i < 0; i++)
        c11_sbuf__write_char(self, '0');
    if(whole >= count) c11_sbuf__write_char(self, '0');
    else c11_sbuf__write_cstr(self, digits + (whole > 0 ? whole : 0));
}
