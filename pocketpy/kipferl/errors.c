// What the built-in exceptions keep apart from `args`: the place of a SyntaxError, the bytes that
// a codec refuses, and the name that is missing. Included by vendor/pocketpy.c.
//
// The values are in a tuple that an exception gets when the first one is set. They are not in its
// `__dict__`, so `vars(error)` shows only what a program adds. A value that is nil reads as None.

enum { K_MSG, K_FILENAME, K_LINENO, K_OFFSET, K_TEXT, K_END_LINENO, K_END_OFFSET, K_PRINT_TEXT };
enum { K_ENCODING, K_OBJECT, K_START, K_END, K_REASON };
enum { K_ERROR_NAME, K_ERROR_OBJ };

#define K_MAX_FIELDS 8

static bool _py_BaseException__init__(int argc, py_Ref argv);

/************ fields ************/

static py_Ref k_field(py_Ref exception, int index) {
    BaseException* self = py_touserdata(exception);
    if(py_isnil(&self->fields) || index >= py_tuple_len(&self->fields)) return py_NIL();
    return py_tuple_getitem(&self->fields, index);
}

static void k_new_fields(py_Ref exception, int count) {
    BaseException* self = py_touserdata(exception);
    if(!py_isnil(&self->fields) && py_tuple_len(&self->fields) >= count) return;
    py_TValue fields;
    py_TValue* items = py_newtuple(&fields, count);
    for(int i = 0; i < count; i++)
        items[i] = *k_field(exception, i);
    self->fields = fields;
}

static bool k_get_field(int argc, py_Ref argv, int index) {
    PY_CHECK_ARGC(1);
    py_Ref value = k_field(argv, index);
    if(py_isnil(value)) py_newnone(py_retval());
    else *py_retval() = *value;
    return true;
}

static bool k_set_field(int argc, py_Ref argv, int index) {
    PY_CHECK_ARGC(2);
    k_new_fields(argv, K_MAX_FIELDS);
    *k_field(argv, index) = argv[1];
    py_newnone(py_retval());
    return true;
}

static bool k_delete_field(int argc, py_Ref argv, int index) {
    PY_CHECK_ARGC(1);
    py_Ref value = k_field(argv, index);
    if(!py_isnil(value)) py_newnil(value);
    py_newnone(py_retval());
    return true;
}

// `start` and `end` of the Unicode errors are numbers
static bool k_get_number(int argc, py_Ref argv, int index) {
    PY_CHECK_ARGC(1);
    py_Ref value = k_field(argv, index);
    if(py_isnil(value)) py_newint(py_retval(), 0);
    else *py_retval() = *value;
    return true;
}

static bool k_set_number(int argc, py_Ref argv, int index) {
    PY_CHECK_ARGC(2);
    py_i64 number;
    if(!k_is_int(&argv[1], &number)) {
        return TypeError("an integer is required");
    }
    py_newint(&argv[1], number);
    return k_set_field(argc, argv, index);
}

static bool k_delete_number(int argc, py_Ref argv) {
    return TypeError("can't delete numeric/char attribute");
}

#define K_FIELD(index)                                                                             \
    static bool k_get_field_##index(int argc, py_Ref argv) {                                       \
        return k_get_field(argc, argv, index);                                                     \
    }                                                                                              \
    static bool k_set_field_##index(int argc, py_Ref argv) {                                       \
        return k_set_field(argc, argv, index);                                                     \
    }                                                                                              \
    static bool k_delete_field_##index(int argc, py_Ref argv) {                                    \
        return k_delete_field(argc, argv, index);                                                  \
    }

#define K_NUMBER(index)                                                                            \
    static bool k_get_number_##index(int argc, py_Ref argv) {                                      \
        return k_get_number(argc, argv, index);                                                    \
    }                                                                                              \
    static bool k_set_number_##index(int argc, py_Ref argv) {                                      \
        return k_set_number(argc, argv, index);                                                    \
    }

K_FIELD(0)
K_FIELD(1)
K_FIELD(2)
K_FIELD(3)
K_FIELD(4)
K_FIELD(5)
K_FIELD(6)
K_FIELD(7)
K_NUMBER(2)
K_NUMBER(3)

typedef struct {
    py_CFunction get;
    py_CFunction set;
    py_CFunction delete;
} KFieldFunctions;

static void k_bind_field(py_Type type, const char* name, KFieldFunctions functions) {
    py_bindproperty(type, name, functions.get, functions.set);
    py_Ref deleter = py_getslot(py_tpfindname(type, py_name(name)), K_DELETER);
    py_newnativefunc(deleter, functions.delete);
    deleter->extra = type;
}

static void k_bind_fields(py_Type type, const char* const* names, int count) {
    static const KFieldFunctions functions[K_MAX_FIELDS] = {
#define K_ENTRY(index) {k_get_field_##index, k_set_field_##index, k_delete_field_##index}
        K_ENTRY(0), K_ENTRY(1), K_ENTRY(2), K_ENTRY(3), K_ENTRY(4), K_ENTRY(5), K_ENTRY(6), K_ENTRY(7),
#undef K_ENTRY
    };
    for(int i = 0; i < count; i++)
        k_bind_field(type, names[i], functions[i]);
}

static void k_store_args(BaseException* self, py_Ref args) {
    int count = py_tuple_len(args);
    self->args_is_tuple = count > 1;
    if(count > 1) self->args = *args;
    else if(count == 1) self->args = *py_tuple_getitem(args, 0);
    else py_newnil(&self->args);
}

static bool k_set_args(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_call(py_tpobject(tp_tuple), 1, &argv[1])) return false;
    k_store_args(py_touserdata(argv), py_retval());
    py_newnone(py_retval());
    return true;
}

/************ SyntaxError ************/

static bool SyntaxError__init__(int argc, py_Ref argv) {
    if(!_py_BaseException__init__(argc, argv)) return false;
    if(argc > 1) {
        k_new_fields(argv, K_MAX_FIELDS);
        *k_field(argv, K_MSG) = argv[1];
    }
    if(argc == 3) {
        if(!py_call(py_tpobject(tp_tuple), 1, &argv[2])) return false;
        py_push(py_retval());
        py_Ref place = py_peek(-1);
        int count = py_tuple_len(place);
        if(count < 4 || count > 6) {
            return TypeError("function takes at %s %d arguments (%d given)", count < 4 ? "least" : "most",
                             count < 4 ? 4 : 6, count);
        }
        if(count == 5) {
            return TypeError("end_offset must be provided when end_lineno is provided");
        }
        for(int i = 0; i < count; i++)
            *k_field(argv, K_FILENAME + i) = *py_tuple_getitem(place, i);
        py_pop();
    }
    py_newnone(py_retval());
    return true;
}

static bool SyntaxError__str__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref msg = k_field(argv, K_MSG);
    py_Ref filename = k_field(argv, K_FILENAME);
    py_Ref lineno = k_field(argv, K_LINENO);
    if(!py_str(py_isnil(msg) ? py_None() : msg)) return false;
    // the text may come from a program, so it can have changed the fields
    bool has_name = py_isstr(filename);
    bool has_line = lineno->type == tp_int;
    if(!has_name && !has_line) return true;
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    c11_sbuf__write_sv(&buf, py_tosv(py_retval()));
    c11_sbuf__write_cstr(&buf, " (");
    if(has_name) {
        c11_sv name = py_tosv(filename);
        for(int i = name.size - 1; i >= 0; i--) {
            if(name.data[i] != '/') continue;
            name = (c11_sv){name.data + i + 1, name.size - i - 1};
            break;
        }
        c11_sbuf__write_sv(&buf, name);
    }
    if(has_line) pk_sprintf(&buf, has_name ? ", line %i" : "line %i", py_toint(lineno));
    c11_sbuf__write_char(&buf, ')');
    c11_sbuf__py_submit(&buf, py_retval());
    return true;
}

// The number of characters in [from, to), plus one
static int k_column(const char* from, const char* to) {
    int column = 1;
    while(from < to) {
        from += c11__u8_header((unsigned char)*from, true);
        column++;
    }
    return column;
}

static const char* k_line_start(const char* source, const char* p) {
    while(p > source && p[-1] != '\n')
        p--;
    return p;
}

// Fill in what the compiler found, as CPython does: `args` is (msg, place)
static void k_syntax_error_attributes(py_Ref exception, const Error* error) {
    BaseException* self = py_touserdata(exception);
    k_new_fields(exception, K_MAX_FIELDS);
    py_newstr(k_field(exception, K_MSG), error->msg);
    py_newstrv(k_field(exception, K_FILENAME), c11_string__sv(error->src->filename));
    py_newint(k_field(exception, K_LINENO), error->lineno);
    const char* source = error->src->source->data;
    const char* end = source + error->src->source->size;
    if(error->from && error->from >= source && error->from <= end) {
        const char* from = error->from;
        const char* to = error->to && error->to != k_no_end ? error->to : from;
        int offset = k_column(k_line_start(source, from), from);
        int lines = 0;
        int end_offset = 0;
        if(error->to == k_no_end) {
            end_offset = -1;
        } else if(error->newline && error->to && (from == end || *from == '\n')) {
            end_offset = offset + 1;  // the end of the line, which the last line may not have
        } else if(error->to) {
            for(const char* p = from; p < to; p++)
                lines += *p == '\n';
            end_offset = k_column(k_line_start(source, to), to);
        }
        py_newint(k_field(exception, K_OFFSET), offset);
        py_newint(k_field(exception, K_END_LINENO), error->lineno + lines);
        py_newint(k_field(exception, K_END_OFFSET), end_offset);
    }
    const char* start;
    const char* stop;
    // the later steps of the compiler look for the line in the file
    bool has_text = !error->is_parsed || !error->src->is_dynamic ||
                    access(error->src->filename->data, R_OK) == 0;
    if(has_text && SourceData__get_line(error->src, error->lineno, &start, &stop)) {
        py_newfstr(k_field(exception, K_TEXT), error->newline ? "%v\n" : "%v",
                   (c11_sv){start, (int)(stop - start)});
    }
    py_TValue place;
    py_TValue* items = py_newtuple(&place, 6);
    for(int i = 0; i < 6; i++) {
        py_Ref value = k_field(exception, K_FILENAME + i);
        if(py_isnil(value)) py_newnone(&items[i]);
        else items[i] = *value;
    }
    py_TValue* args = py_newtuple(&self->args, 2);
    args[0] = *k_field(exception, K_MSG);
    args[1] = place;
    self->args_is_tuple = true;
}

/************ Unicode errors ************/

// Check the arguments and store them from field `first`: the codec, the text or bytes, two
// positions and the reason. UnicodeTranslateError has no codec.
static bool k_init_unicode_error(int argc, py_Ref argv, int first, bool is_bytes) {
    if(!_py_BaseException__init__(argc, argv)) return false;
    int expected = 5 - first;
    if(argc - 1 != expected) {
        return TypeError("function takes exactly %d arguments (%d given)", expected, argc - 1);
    }
    for(int i = 0; i < expected; i++) {
        py_Ref value = &argv[1 + i];
        int field = first + i;
        if(field == K_START || field == K_END) {
            int result = k_convert(value, "__index__", tp_int, "int");
            if(result < 0) return false;
            if(result == 0) {
                return TypeError("'%t' object cannot be interpreted as an integer", value->type);
            }
            if(py_retval()->type != tp_int) {
                return py_exception(pk_current_vm->tp_OverflowError,
                                    "Python int too large to convert to C ssize_t");
            }
            *value = *py_retval();
        } else if(!py_isstr(value) && !(field == K_OBJECT && is_bytes)) {
            return TypeError("argument %d must be str, not %t", i + 1, value->type);
        }
    }
    py_Ref object = &argv[2];
    if(is_bytes && object->type != tp_bytes) {
        py_i64 number;
        if(py_isstr(object) || k_is_int(object, &number)) {
            return TypeError("a bytes-like object is required, not '%t'", object->type);
        }
        if(!py_call(py_tpobject(tp_bytes), 1, object)) return false;
        *object = *py_retval();
    }
    k_new_fields(argv, 5);
    for(int i = 0; i < expected; i++)
        *k_field(argv, first + i) = argv[1 + i];
    py_newnone(py_retval());
    return true;
}

static bool UnicodeDecodeError__init__(int argc, py_Ref argv) {
    return k_init_unicode_error(argc, argv, K_ENCODING, true);
}

static bool UnicodeEncodeError__init__(int argc, py_Ref argv) {
    return k_init_unicode_error(argc, argv, K_ENCODING, false);
}

static bool UnicodeTranslateError__init__(int argc, py_Ref argv) {
    return k_init_unicode_error(argc, argv, K_OBJECT, false);
}

static bool k_describe_unicode_error(int argc, py_Ref argv, const char* verb, bool has_encoding) {
    PY_CHECK_ARGC(1);
    py_Ref object = k_field(argv, K_OBJECT);
    if(py_isnil(object)) {
        py_newstr(py_retval(), "");
        return true;
    }
    if(!py_str(k_field(argv, K_REASON))) return false;
    py_push(py_retval());
    if(has_encoding) {
        if(!py_str(k_field(argv, K_ENCODING))) return false;
        py_push(py_retval());
    }
    object = k_field(argv, K_OBJECT);
    py_i64 start = py_toint(k_field(argv, K_START));
    py_i64 end = py_toint(k_field(argv, K_END));
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    if(has_encoding) pk_sprintf(&buf, "'%v' codec ", py_tosv(py_peek(-1)));
    pk_sprintf(&buf, "can't %s ", verb);
    bool is_bytes = object->type == tp_bytes;
    const char* unit = is_bytes ? "byte" : "character";
    int size = 0;
    if(is_bytes) py_tobytes(object, &size);
    else if(py_isstr(object)) size = c11_sv__u8_length(py_tosv(object));
    if(start >= 0 && start < size && end == start + 1) {
        char shown[16];
        if(is_bytes) {
            snprintf(shown, sizeof(shown), "0x%02x", py_tobytes(object, &size)[start]);
        } else {
            c11_sv text = c11_sv__u8_getitem(py_tosv(object), (int)start);
            uint32_t code = c11__u8_value(text.size, text.data);
            snprintf(shown, sizeof(shown), code < 0x100 ? "'\\x%02x'" : code < 0x10000 ? "'\\u%04x'" : "'\\U%08x'",
                     (unsigned)code);
        }
        pk_sprintf(&buf, "%s %s in position %i", unit, shown, start);
    } else {
        pk_sprintf(&buf, "%ss in position %i-%i", unit, start, end - 1);
    }
    pk_sprintf(&buf, ": %v", py_tosv(py_peek(has_encoding ? -2 : -1)));
    py_shrink(has_encoding ? 2 : 1);
    c11_sbuf__py_submit(&buf, py_retval());
    return true;
}

static bool UnicodeDecodeError__str__(int argc, py_Ref argv) {
    return k_describe_unicode_error(argc, argv, "decode", true);
}

static bool UnicodeEncodeError__str__(int argc, py_Ref argv) {
    return k_describe_unicode_error(argc, argv, "encode", true);
}

static bool UnicodeTranslateError__str__(int argc, py_Ref argv) {
    return k_describe_unicode_error(argc, argv, "translate", false);
}

/************ the missing name ************/

static bool k_init_named_error(int argc, py_Ref argv, int fields) {
    (void)argc;
    // [self, args, name] and [obj] for AttributeError
    py_Ref given = &argv[1];
    k_store_args(py_touserdata(argv), given);
    for(int i = 0; i < fields; i++) {
        if(py_isnone(&argv[2 + i])) continue;
        k_new_fields(argv, fields);
        *k_field(argv, i) = argv[2 + i];
    }
    py_newnone(py_retval());
    return true;
}

static bool AttributeError__init__(int argc, py_Ref argv) { return k_init_named_error(argc, argv, 2); }

static bool NameError__init__(int argc, py_Ref argv) { return k_init_named_error(argc, argv, 1); }

// Tell the AttributeError that is raised which attribute of `object` is missing, unless it knows
static void k_note_attribute(py_Ref object, py_Name name) {
    py_Ref exception = &pk_current_vm->unhandled_exc;
    if(py_isnil(exception) || !py_isinstance(exception, tp_AttributeError)) return;
    BaseException* self = py_touserdata(exception);
    if(!py_isnil(&self->fields)) return;
    k_new_fields(exception, 2);
    *k_field(exception, K_ERROR_NAME) = *py_name2ref(name);
    *k_field(exception, K_ERROR_OBJ) = *object;
}

static bool k_missing_attribute(py_Ref object, py_Name name) {
    if(object->type == tp_type) {
        const py_TypeInfo* ti = py_touserdata(object);
        py_exception(tp_AttributeError, "type object '%n' has no attribute '%n'", ti->name, name);
    } else if(object->type == tp_module) {
        const py_ModuleInfo* module = py_touserdata(object);
        py_exception(tp_AttributeError, "module '%s' has no attribute '%n'", module->path->data, name);
    } else {
        py_exception(tp_AttributeError, "'%t' object has no attribute '%n'", object->type, name);
    }
    return false;
}

static bool k_attribute_error(py_Ref object, py_Name name) {
    k_missing_attribute(object, name);
    k_note_attribute(object, name);
    return false;
}

static void k_note_name(py_Name name) {
    py_Ref exception = &pk_current_vm->unhandled_exc;
    if(exception->type != tp_NameError) return;
    k_new_fields(exception, 1);
    *k_field(exception, K_ERROR_NAME) = *py_name2ref(name);
}

static bool k_name_error(py_Name name) {
    py_exception(tp_NameError, "name '%n' is not defined", name);
    k_note_name(name);
    return false;
}

/************ registration ************/

static void k_errors_register(void) {
    static const char* const place[] = {"msg", "filename", "lineno", "offset",
                                        "text", "end_lineno", "end_offset", "print_file_and_line"};
    k_bind_fields(tp_SyntaxError, place, 8);
    py_bindmagic(tp_SyntaxError, __init__, SyntaxError__init__);
    py_bindmagic(tp_SyntaxError, __str__, SyntaxError__str__);

    static const struct {
        const char* name;
        py_CFunction init;
        py_CFunction str;
    } unicode[] = {
        {"UnicodeDecodeError", UnicodeDecodeError__init__, UnicodeDecodeError__str__},
        {"UnicodeEncodeError", UnicodeEncodeError__init__, UnicodeEncodeError__str__},
        {"UnicodeTranslateError", UnicodeTranslateError__init__, UnicodeTranslateError__str__},
    };
    for(int i = 0; i < (int)c11__count_array(unicode); i++) {
        py_Type type = py_totype(py_getbuiltin(py_name(unicode[i].name)));
        k_bind_field(type, "encoding", (KFieldFunctions){k_get_field_0, k_set_field_0, k_delete_field_0});
        k_bind_field(type, "object", (KFieldFunctions){k_get_field_1, k_set_field_1, k_delete_field_1});
        k_bind_field(type, "start", (KFieldFunctions){k_get_number_2, k_set_number_2, k_delete_number});
        k_bind_field(type, "end", (KFieldFunctions){k_get_number_3, k_set_number_3, k_delete_number});
        k_bind_field(type, "reason", (KFieldFunctions){k_get_field_4, k_set_field_4, k_delete_field_4});
        py_bindmagic(type, __init__, unicode[i].init);
        py_bindmagic(type, __str__, unicode[i].str);
    }

    static const char* const missing[] = {"name", "obj"};
    k_bind_fields(tp_AttributeError, missing, 2);
    k_bind_fields(tp_NameError, missing, 1);
}

// The signatures need the parser, which does not work until the built-in types exist
static void k_errors_bind_signatures(void) {
    py_bind(py_tpobject(tp_AttributeError), "__init__(self, *args, name=None, obj=None)",
            AttributeError__init__);
    py_bind(py_tpobject(tp_NameError), "__init__(self, *args, name=None)", NameError__init__);
}
