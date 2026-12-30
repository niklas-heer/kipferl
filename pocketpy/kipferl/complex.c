// The type `complex`. The arithmetic, the text forms and the messages follow Objects/complexobject.c
// of CPython 3.12. A value holds both floats itself, so it needs no memory of its own. Included by
// vendor/pocketpy.c.

typedef struct KComplex {
    double real;
    double imag;
} KComplex;

_Static_assert(sizeof(KComplex) <= sizeof(((py_TValue*)0)->_chars), "a complex number fits in a value");

static KComplex k_complex_value(py_Ref value) {
    KComplex out;
    memcpy(&out, value->_chars, sizeof(out));
    return out;
}

static bool k_is_complex(py_Ref value) { return value->type == pk_current_vm->tp_complex; }

static void k_new_complex(py_OutRef out, double real, double imag) {
    KComplex value = {real, imag};
    memset(out, 0, sizeof(*out));  // no byte of the value keeps old memory
    out->type = pk_current_vm->tp_complex;
    if(real != real || imag != imag) out->extra = k_nan_number();
    memcpy(out->_chars, &value, sizeof(value));
}

static bool k_return_complex(KComplex value) {
    k_new_complex(py_retval(), value.real, value.imag);
    return true;
}

// An operand of an operator: a complex, float, int or bool
static bool k_complex_operand(py_Ref value, KComplex* out) {
    py_i64 number;
    if(k_is_complex(value)) *out = k_complex_value(value);
    else if(value->type == tp_float) *out = (KComplex){value->_f64, 0.0};
    else if(k_is_int(value, &number)) *out = (KComplex){(double)number, 0.0};
    else return false;
    return true;
}

// ---------------------------------------------------------------------------
// Arithmetic
// ---------------------------------------------------------------------------

static KComplex k_complex_add(KComplex a, KComplex b) {
    return (KComplex){a.real + b.real, a.imag + b.imag};
}

static KComplex k_complex_subtract(KComplex a, KComplex b) {
    return (KComplex){a.real - b.real, a.imag - b.imag};
}

static KComplex k_complex_multiply(KComplex a, KComplex b) {
    return (KComplex){a.real * b.real - a.imag * b.imag, a.real * b.imag + a.imag * b.real};
}

// Dividing both parts by the larger part of `b` first avoids an overflow. False if `b` is zero.
static bool k_complex_divide(KComplex a, KComplex b, KComplex* out) {
    double real = fabs(b.real), imag = fabs(b.imag);
    if(real >= imag) {
        if(real == 0.0) return false;
        double ratio = b.imag / b.real;
        double divisor = b.real + b.imag * ratio;
        *out = (KComplex){(a.real + a.imag * ratio) / divisor, (a.imag - a.real * ratio) / divisor};
    } else if(imag >= real) {
        double ratio = b.real / b.imag;
        double divisor = b.real * ratio + b.imag;
        *out = (KComplex){(a.real * ratio + a.imag) / divisor, (a.imag * ratio - a.real) / divisor};
    } else {
        *out = (KComplex){NAN, NAN};  // a part of `b` is not a number
    }
    return true;
}

typedef enum { K_POWER_VALID, K_POWER_OF_ZERO, K_POWER_TOO_LARGE } KPowerResult;

static KPowerResult k_complex_raise(KComplex a, KComplex b, KComplex* out) {
    if(b.imag == 0.0 && b.real == floor(b.real) && fabs(b.real) <= 100.0) {
        // multiplying is faster and more exact for a small whole exponent
        KComplex result = {1.0, 0.0}, square = a;
        int count = (int)fabs(b.real);
        for(int bit = 1; bit <= count; bit <<= 1) {
            if(count & bit) result = k_complex_multiply(result, square);
            square = k_complex_multiply(square, square);
        }
        if(b.real <= 0.0 && !k_complex_divide((KComplex){1.0, 0.0}, result, &result)) {
            return K_POWER_OF_ZERO;
        }
        *out = result;
    } else if(a.real == 0.0 && a.imag == 0.0) {
        if(b.imag != 0.0 || b.real < 0.0) return K_POWER_OF_ZERO;
        *out = (KComplex){0.0, 0.0};
        return K_POWER_VALID;
    } else {
        double size = hypot(a.real, a.imag);
        double length = pow(size, b.real);
        double angle = atan2(a.imag, a.real);
        double phase = angle * b.real;
        if(b.imag != 0.0) {
            length *= exp(-angle * b.imag);
            phase += b.imag * log(size);
        }
        // the C library of CPython reports the sine of infinity as an error
        if(isinf(phase)) return K_POWER_OF_ZERO;
        *out = (KComplex){length * cos(phase), length * sin(phase)};
    }
    return isinf(out->real) || isinf(out->imag) ? K_POWER_TOO_LARGE : K_POWER_VALID;
}

static bool k_complex_power(KComplex a, KComplex b) {
    KComplex result;
    switch(k_complex_raise(a, b, &result)) {
        case K_POWER_OF_ZERO: return ZeroDivisionError("0.0 to a negative or complex power");
        case K_POWER_TOO_LARGE:
            return py_exception(pk_current_vm->tp_OverflowError, "complex exponentiation");
        case K_POWER_VALID: return k_return_complex(result);
    }
    c11__unreachable();
}

// A float operator whose result is complex
static bool k_negative_float_power(double base, double exponent) {
    return k_complex_power((KComplex){base, 0.0}, (KComplex){exponent, 0.0});
}

static bool k_complex_quotient(KComplex a, KComplex b) {
    KComplex result;
    if(!k_complex_divide(a, b, &result)) return ZeroDivisionError("complex division by zero");
    return k_return_complex(result);
}

// An operator and its reflected form. `result` is an expression with the operands a and b.
#define K_COMPLEX_OPERATOR(name, reflected, result)                                                \
    static bool k_complex_apply##name(py_Ref left, py_Ref right) {                                 \
        KComplex a, b;                                                                             \
        if(!k_complex_operand(left, &a) || !k_complex_operand(right, &b)) {                        \
            py_newnotimplemented(py_retval());                                                     \
            return true;                                                                           \
        }                                                                                          \
        return result;                                                                             \
    }                                                                                              \
    static bool complex##name(int argc, py_Ref argv) {                                             \
        PY_CHECK_ARGC(2);                                                                          \
        return k_complex_apply##name(&argv[0], &argv[1]);                                          \
    }                                                                                              \
    static bool complex##reflected(int argc, py_Ref argv) {                                        \
        PY_CHECK_ARGC(2);                                                                          \
        return k_complex_apply##name(&argv[1], &argv[0]);                                          \
    }

K_COMPLEX_OPERATOR(__add__, __radd__, k_return_complex(k_complex_add(a, b)))
K_COMPLEX_OPERATOR(__sub__, __rsub__, k_return_complex(k_complex_subtract(a, b)))
K_COMPLEX_OPERATOR(__mul__, __rmul__, k_return_complex(k_complex_multiply(a, b)))
K_COMPLEX_OPERATOR(__truediv__, __rtruediv__, k_complex_quotient(a, b))
K_COMPLEX_OPERATOR(__pow__, __rpow__, k_complex_power(a, b))

static bool complex__neg__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    return k_return_complex((KComplex){-value.real, -value.imag});
}

static bool complex__pos__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *argv;
    return true;
}

static bool complex__abs__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    double size = hypot(value.real, value.imag);
    if(isinf(size) && isfinite(value.real) && isfinite(value.imag)) {
        return py_exception(pk_current_vm->tp_OverflowError, "absolute value too large");
    }
    py_newfloat(py_retval(), size);
    return true;
}

static bool complex__bool__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    py_newbool(py_retval(), value.real != 0.0 || value.imag != 0.0);
    return true;
}

// Gives 1 or 0, or -1 if `other` is no number
static int k_complex_equals(py_Ref self, py_Ref other) {
    KComplex a = k_complex_value(self), b;
    py_i64 number;
    if(!k_complex_operand(other, &b)) return -1;
    if(a.real != b.real || a.imag != b.imag) return 0;
    if(!k_is_int(other, &number)) return 1;
    // a large int may have been rounded
    return a.real < 9223372036854775808.0 && (py_i64)a.real == number;
}

static bool k_complex_compare(int argc, py_Ref argv, bool equal) {
    PY_CHECK_ARGC(2);
    int result = k_complex_equals(&argv[0], &argv[1]);
    if(result < 0) py_newnotimplemented(py_retval());
    else py_newbool(py_retval(), result == equal);
    return true;
}

static bool complex__eq__(int argc, py_Ref argv) { return k_complex_compare(argc, argv, true); }

static bool complex__ne__(int argc, py_Ref argv) { return k_complex_compare(argc, argv, false); }

static bool complex__hash__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    if(value.real != value.real || value.imag != value.imag) {
        py_newint(py_retval(), k_nan_hash(argv->extra));
        return true;
    }
    // an int or float that is equal has the same hash
    uint64_t imag = (uint64_t)k_float_hash(value.imag);
    py_newint(py_retval(), (py_i64)((uint64_t)k_float_hash(value.real) + 1000003 * imag));
    return true;
}

// ---------------------------------------------------------------------------
// To text
// ---------------------------------------------------------------------------

// A part without ".0" at the end
static void k_write_complex_part(c11_sbuf* buf, double value, bool with_sign) {
    c11_sbuf text;
    c11_sbuf__ctor(&text);
    c11_sbuf__write_f64(&text, isnan(value) ? NAN : value, -1);
    c11_string* written = c11_sbuf__submit(&text);
    c11_sv part = c11_string__sv(written);
    if(part.data[0] == '-' && isnan(value)) part = c11_sv__slice(part, 1);
    if(part.size > 2 && memcmp(part.data + part.size - 2, ".0", 2) == 0) part.size -= 2;
    if(with_sign && part.data[0] != '-') c11_sbuf__write_char(buf, '+');
    c11_sbuf__write_sv(buf, part);
    c11_string__delete(written);
}

static bool k_is_plus_zero(double value) { return value == 0.0 && !signbit(value); }

static bool complex__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    if(k_is_plus_zero(value.real)) {
        k_write_complex_part(&buf, value.imag, false);
        c11_sbuf__write_char(&buf, 'j');
    } else {
        c11_sbuf__write_char(&buf, '(');
        k_write_complex_part(&buf, value.real, false);
        k_write_complex_part(&buf, value.imag, true);
        c11_sbuf__write_cstr(&buf, "j)");
    }
    return c11_sbuf__py_submit(&buf, py_retval());
}

static bool k_format_complex_part(c11_sbuf* buf, double value, FormatSpec spec, bool is_plain) {
    c11_sbuf text;
    c11_sbuf__ctor(&text);
    if(!pk_format_float(&text, value, &spec, pk_current_vm->tp_complex)) {
        c11_sbuf__dtor(&text);
        return false;
    }
    c11_string* written = c11_sbuf__submit(&text);
    c11_sv part = c11_string__sv(written);
    if(is_plain && part.size > 2 && memcmp(part.data + part.size - 2, ".0", 2) == 0) {
        part.size -= spec.alternate ? 1 : 2;  // the point stays in the alternate form
    }
    c11_sbuf__write_sv(buf, part);
    c11_string__delete(written);
    return true;
}

static bool k_write_formatted_complex(c11_sbuf* buf, KComplex value, const FormatSpec* spec) {
    FormatSpec part = *spec;
    part.fill.size = 0;
    part.align = '<';
    part.zero = false;
    part.width = -1;
    bool is_plain = spec->type == 0 && spec->precision < 0;
    bool only_imag = spec->type == 0 && k_is_plus_zero(value.real);
    bool brackets = spec->type == 0 && !only_imag;
    if(spec->type == 0 && spec->precision >= 0) part.type = 'g';
    if(brackets) c11_sbuf__write_char(buf, '(');
    if(!only_imag) {
        if(!k_format_complex_part(buf, value.real, part, is_plain)) return false;
        part.sign = '+';
    }
    if(!k_format_complex_part(buf, value.imag, part, is_plain)) return false;
    c11_sbuf__write_cstr(buf, brackets ? "j)" : "j");
    return true;
}

static bool complex__format__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    PY_CHECK_ARG_TYPE(1, tp_str);
    c11_sv text = py_tosv(&argv[1]);
    if(text.size == 0) return py_str(argv);
    FormatSpec spec;
    if(!pk_parse_format_spec(text, &spec, argv->type)) return false;
    if(spec.type >= 128 || (spec.type && !strchr("eEfFgGn", spec.type))) {
        return k_unknown_format_code(&spec, argv->type);
    }
    if(spec.fill.size > 0 ? c11__sveq2(spec.fill, "0") : spec.zero) {
        return ValueError("Zero padding is not allowed in complex format specifier");
    }
    if(spec.align == '=') {
        return ValueError("'=' alignment flag is not allowed in complex format specifier");
    }
    c11_sbuf number;
    c11_sbuf__ctor(&number);
    if(!k_write_formatted_complex(&number, k_complex_value(argv), &spec)) {
        c11_sbuf__dtor(&number);
        return false;
    }
    c11_string* body = c11_sbuf__submit(&number);
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    if(!spec.align) spec.align = '>';
    pk_write_formatted(&buf, &spec, (c11_sv){NULL, 0}, c11_string__sv(body), false, 0, 0);
    c11_string__delete(body);
    return c11_sbuf__py_submit(&buf, py_retval());
}

// ---------------------------------------------------------------------------
// From text and other objects
// ---------------------------------------------------------------------------

// Read the float at the start of `*p`. False if there is none.
static bool k_scan_float(const char** p, double* out) {
    const char* start = *p;
    const char* q = start;
    if(*q == '+' || *q == '-') q++;
    // strtod() knows more forms than Python, such as 0x1p3 and nan(1)
    static const char* const names[] = {"infinity", "inf", "nan"};
    for(int i = 0; i < 3; i++) {
        size_t length = strlen(names[i]);
        size_t same = 0;
        while(same < length && tolower((unsigned char)q[same]) == names[i][same]) same++;
        if(same < length) continue;
        *out = copysign(i == 2 ? NAN : INFINITY, *start == '-' ? -1.0 : 1.0);
        *p = q + length;
        return true;
    }
    if(!isdigit((unsigned char)*q) && !(*q == '.' && isdigit((unsigned char)q[1]))) return false;
    if(q[0] == '0' && (q[1] == 'x' || q[1] == 'X')) {
        *out = *start == '-' ? -0.0 : 0.0;
        *p = q + 1;
        return true;
    }
    char* end;
    *out = strtod(start, &end);
    *p = end;
    return true;
}

static bool k_parse_complex(const char* p, KComplex* out) {
    *out = (KComplex){0.0, 0.0};
    bool brackets = *p == '(';
    if(brackets) {
        p++;
        while(k_is_space(*p)) p++;
    }
    double number;
    bool imag = true;
    if(!k_scan_float(&p, &number)) {
        // "j", "+j" or "-j"
        out->imag = *p == '-' ? -1.0 : 1.0;
        if(*p == '+' || *p == '-') p++;
    } else if(*p == '+' || *p == '-') {
        out->real = number;
        double sign = *p == '-' ? -1.0 : 1.0;
        if(!k_scan_float(&p, &out->imag)) {
            out->imag = sign;
            p++;
        }
    } else if(*p == 'j' || *p == 'J') {
        out->imag = number;
    } else {
        out->real = number;
        imag = false;
    }
    if(imag) {
        if(*p != 'j' && *p != 'J') return false;
        p++;
    }
    while(k_is_space(*p)) p++;
    if(brackets) {
        if(*p != ')') return false;
        p++;
        while(k_is_space(*p)) p++;
    }
    return *p == '\0';
}

// Remove the underscores. Each one needs a digit on both sides.
static bool k_remove_underscores(char* text) {
    char before = '\0';
    char* to = text;
    for(const char* p = text; *p; before = *p++) {
        if(*p == '_') {
            if(!isdigit((unsigned char)before)) return false;
        } else {
            if(before == '_' && !isdigit((unsigned char)*p)) return false;
            *to++ = *p;
        }
    }
    *to = '\0';
    return before != '_';
}

static bool k_complex_from_text(py_Ref value) {
    k_number_text text;
    k_read_number_text(&text, py_tosv(value), false);
    KComplex result;
    bool has_digits = k_remove_underscores(text.data);
    bool is_valid = has_digits && k_parse_complex(text.data, &result);
    if(text.memory) PK_FREE(text.memory);
    if(is_valid) return k_return_complex(result);
    if(has_digits) return ValueError("complex() arg is a malformed string");
    if(!py_repr(value)) return false;
    return ValueError("could not convert string to complex: %v", py_tosv(py_retval()));
}

// Gives 1, 0 for an object that is no number or -1 for an error
static int k_to_complex(py_Ref value, KComplex* out, bool* is_complex) {
    *is_complex = k_is_complex(value);
    if(k_complex_operand(value, out)) return 1;
    out->imag = 0.0;
    return k_to_float(value, &out->real);
}

static bool complex__new__(int argc, py_Ref argv) {
    if(argc > 3) return TypeError("complex() takes at most 2 arguments (%d given)", argc - 1);
    if(argc == 1) return k_return_complex((KComplex){0.0, 0.0});
    py_Ref real = &argv[1];
    bool has_imag = argc == 3;
    py_Ref imag = has_imag ? &argv[2] : NULL;
    if(py_isnil(real)) py_newint(real, 0);
    if(!has_imag && k_is_complex(real)) {
        *py_retval() = *real;
        return true;
    }
    if(real->type == tp_str) {
        if(has_imag) return TypeError("complex() can't take second arg if first is a string");
        return k_complex_from_text(real);
    }
    if(has_imag && imag->type == tp_str) {
        return TypeError("complex() second arg can't be a string");
    }
    KComplex a, b = {0.0, 0.0};
    bool a_is_complex, b_is_complex = false;
    int found = 0;
    if(!k_is_complex(real)) {
        found = k_convert(real, "__complex__", pk_current_vm->tp_complex, "complex");
        if(found < 0) return false;
        if(found == 1) *real = *py_retval();
    }
    // like CPython, look at both arguments before converting one of them
    if(found == 0 && !k_complex_operand(real, &a) &&
       !py_tpfindmagic(real->type, py_name("__float__")) &&
       !py_tpfindmagic(real->type, py_name("__index__"))) {
        return TypeError("complex() first argument must be a string or a number, not '%t'",
                         real->type);
    }
    if(has_imag && !k_complex_operand(imag, &b) &&
       !py_tpfindmagic(imag->type, py_name("__float__")) &&
       !py_tpfindmagic(imag->type, py_name("__index__"))) {
        return TypeError("complex() second argument must be a number, not '%t'", imag->type);
    }
    if(k_to_complex(real, &a, &a_is_complex) < 0) return false;
    if(has_imag && k_to_complex(imag, &b, &b_is_complex) < 0) return false;
    // both arguments can be complex: real + imag * 1j
    if(b_is_complex) a.real -= b.imag;
    if(!has_imag) b.real = a.imag;
    else if(a_is_complex) b.real += a.imag;
    return k_return_complex((KComplex){a.real, b.real});
}

// ---------------------------------------------------------------------------
// For modules in Rust
// ---------------------------------------------------------------------------

PK_API void pk_newcomplex(py_OutRef out, double real, double imag) { k_new_complex(out, real, imag); }

// The parts of a number, or of an object with `__complex__`, `__float__` or `__index__`
PK_API bool pk_castcomplex(py_Ref value, double* real, double* imag) {
    KComplex number;
    bool is_complex;
    int found = 1;
    if(!k_complex_operand(value, &number)) {
        found = k_convert(value, "__complex__", pk_current_vm->tp_complex, "complex");
        if(found == 1) number = k_complex_value(py_retval());
        else if(found == 0) found = k_to_complex(value, &number, &is_complex);
    }
    if(found < 0) return false;
    if(found == 0) return TypeError("must be real number, not %t", value->type);
    *real = number.real;
    *imag = number.imag;
    return true;
}

// ---------------------------------------------------------------------------
// Attributes
// ---------------------------------------------------------------------------

static bool complex__real(int argc, py_Ref argv) {
    py_newfloat(py_retval(), k_complex_value(argv).real);
    return true;
}

static bool complex__imag(int argc, py_Ref argv) {
    py_newfloat(py_retval(), k_complex_value(argv).imag);
    return true;
}

static bool complex_conjugate(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    return k_return_complex((KComplex){value.real, -value.imag});
}

static bool complex__getnewargs__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    KComplex value = k_complex_value(argv);
    py_Ref parts = py_newtuple(py_retval(), 2);
    py_newfloat(&parts[0], value.real);
    py_newfloat(&parts[1], value.imag);
    return true;
}

static void k_complex_register(void) {
    py_Type type = pk_newtype("complex", tp_object, NULL, NULL, false, true);
    pk_current_vm->tp_complex = type;
    py_setdict(pk_current_vm->builtins, py_name("complex"), py_tpobject(type));
    const struct {
        py_Name name;
        py_CFunction function;
    } methods[] = {
        {__new__, complex__new__},
        {__add__, complex__add__},
        {__radd__, complex__radd__},
        {__sub__, complex__sub__},
        {__rsub__, complex__rsub__},
        {__mul__, complex__mul__},
        {__rmul__, complex__rmul__},
        {__truediv__, complex__truediv__},
        {__rtruediv__, complex__rtruediv__},
        {__pow__, complex__pow__},
        {__rpow__, complex__rpow__},
        {__neg__, complex__neg__},
        {py_name("__pos__"), complex__pos__},
        {__abs__, complex__abs__},
        {__bool__, complex__bool__},
        {__eq__, complex__eq__},
        {__ne__, complex__ne__},
        {__hash__, complex__hash__},
        {__repr__, complex__repr__},
        {py_name("__format__"), complex__format__},
        {py_name("__complex__"), complex__pos__},
        {py_name("__getnewargs__"), complex__getnewargs__},
        {py_name("conjugate"), complex_conjugate},
    };
    for(int i = 0; i < (int)c11__count_array(methods); i++) {
        py_bindmagic(type, methods[i].name, methods[i].function);
    }
    py_bindproperty(type, "real", complex__real, NULL);
    py_bindproperty(type, "imag", complex__imag, NULL);
}
