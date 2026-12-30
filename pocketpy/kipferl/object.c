// Attributes of types and objects that PocketPy lacks. Included by vendor/pocketpy.c.

static bool type__qualname__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TypeInfo* ti = py_touserdata(argv);
    py_assign(py_retval(), py_name2ref(ti->qualname ? ti->qualname : ti->name));
    return true;
}

static bool type__doc__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref doc = py_getdict(argv, py_name("__doc__"));
    if(doc && !py_istype(doc, tp_property)) py_assign(py_retval(), doc);
    else py_newnone(py_retval());
    return true;
}

static bool type__doc__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_setdict(argv, py_name("__doc__"), &argv[1]);
    py_newnone(py_retval());
    return true;
}

static bool k_object_init(int argc, py_Ref argv) {
    (void)argv;
    if(argc != 1) {
        return TypeError("object.__init__() takes exactly one argument (the instance to initialize)");
    }
    py_newnone(py_retval());
    return true;
}

// The attribute `name` of super(): from the classes after the current one, bound to the object
static bool super__getattribute(py_Ref self, py_Name name) {
    py_Type type = *(py_Type*)py_touserdata(self);
    py_Ref object = py_getslot(self, 0);
    py_Ref found = py_tpfindname(type, name);
    if(found == NULL) {
        if(name != __init__) return AttributeError(self, name);
        py_TValue init;
        py_newnativefunc(&init, k_object_init);
        py_newboundmethod(py_retval(), object, &init);
        return true;
    }
    switch(found->type) {
        case tp_function:
        case tp_nativefunc:
            if(name == __new__) break;
            py_newboundmethod(py_retval(), object, found);
            return true;
        case tp_staticmethod: found = py_getslot(found, 0); break;
        case tp_classmethod:
            py_newboundmethod(py_retval(), py_tpobject(object->type), py_getslot(found, 0));
            return true;
        case tp_property: return py_call(py_getslot(found, 0), 1, object);
        default: break;
    }
    py_assign(py_retval(), found);
    return true;
}

// What len(), bool(), hash() and the other built-ins do when a type has no fitting method, or when
// the method gives a value of the wrong type.

// Turn the result of `__len__` in py_retval() into a length
static bool k_check_length(void) {
    py_TValue value = *py_retval();
    if(!py_istype(&value, tp_int) && !py_istype(&value, tp_bool)) {
        py_Ref index = py_tpfindmagic(value.type, py_name("__index__"));
        if(!index) return TypeError("'%t' object cannot be interpreted as an integer", value.type);
        py_push(&value);
        bool ok = py_call(index, 1, py_peek(-1));
        py_pop();
        if(!ok || !py_checkint(py_retval())) return false;
        value = *py_retval();
    }
    py_i64 length = py_istype(&value, tp_bool) ? py_tobool(&value) : py_toint(&value);
    if(length < 0) return ValueError("__len__() should return >= 0");
    py_newint(py_retval(), length);
    return true;
}

static bool k_call_len(py_Ref method, py_Ref value) {
    if(!py_call(method, 1, value)) return false;
    if(py_istype(py_retval(), tp_int) && py_toint(py_retval()) >= 0) return true;
    return k_check_length();
}

// -value, ~value and abs(value)
static bool k_unary(py_Name name, const char* operation, py_Ref value) {
    if(py_istype(value, tp_bool) && name != __invert__) {
        int number = py_tobool(value);
        py_newint(py_retval(), name == __neg__ ? -number : number);
        return true;
    }
    py_Ref method = py_tpfindmagic(value->type, name);
    if(!method) return TypeError("bad operand type for %s: '%t'", operation, value->type);
    return py_call(method, 1, value);
}

// bool is a subclass of int for programs. The runtime stores the two differently, so
// py_issubclass() keeps them apart.
static bool k_issubclass(py_Type derived, py_Type base) {
    return py_issubclass(derived, base) || (derived == tp_bool && base == tp_int);
}

// The reflected method of the operators that PocketPy never reflected. They are looked up only
// after the left operand has declined, so they cost nothing at startup.
static py_Name k_reflected(py_Name op) {
    if(op == __and__) return py_name("__rand__");
    if(op == __or__) return py_name("__ror__");
    if(op == __xor__) return py_name("__rxor__");
    if(op == __lshift__) return py_name("__rlshift__");
    if(op == __rshift__) return py_name("__rrshift__");
    if(op == __matmul__) return py_name("__rmatmul__");
    return NULL;
}

static bool k_divmod(py_Ref argv) {
    py_Ref method = py_tpfindmagic(argv[0].type, __divmod__);
    if(method) {
        if(!py_call(method, 2, argv)) return false;
        if(!py_istype(py_retval(), tp_NotImplementedType)) return true;
    }
    return TypeError("unsupported operand type(s) for divmod(): '%t' and '%t'",
                     argv[0].type, argv[1].type);
}

static bool int__new__(int argc, py_Ref argv);
static bool builtins_round(int argc, py_Ref argv);

// Move the only keyword argument at `p1`, a pair of name and value, to the end of the positional
// arguments, or raise TypeError
static bool k_native_keyword(py_CFunction function, py_Ref argv, py_Ref p1, int kwargc) {
    static const struct {
        py_CFunction function;
        const char* name;
        int position;
    } keywords[] = {
        {int__new__, "base", 2},
        {builtins_round, "ndigits", 1},
    };
    for(int i = 0; i < (int)(sizeof(keywords) / sizeof(keywords[0])); i++) {
        if(function != keywords[i].function || kwargc != 1) continue;
        if((py_Name)py_toint(p1) != py_name(keywords[i].name)) continue;
        if(p1 - argv != keywords[i].position) break;
        p1[0] = p1[1];
        return true;
    }
    return TypeError("nativefunc does not accept keyword arguments");
}

static bool k_name_is(py_Name name, const char* text) { return strcmp(py_name2str(name), text) == 0; }

// The attributes that every object has through its type. A class can define them itself, so this
// comes after the usual lookup.
static bool k_object_attribute(py_Ref self, py_TypeInfo* type, py_Name name) {
    if(k_name_is(name, "__class__")) {
        py_assign(py_retval(), &type->self);
        return true;
    }
    // The instances of a built-in type have no __module__, as in CPython
    if(!k_name_is(name, "__module__") || type->module == NULL || py_isnil(type->module)) return false;
    if(type->module->_obj == pk_current_vm->builtins->_obj) return false;
    py_ModuleInfo* info = py_touserdata(type->module);
    py_newstrv(py_retval(), c11_string__sv(info->path));
    return true;
}

// A function made in C does not know its module, so look for the module that contains it
static bool k_differs_from(py_Name name, py_Ref value, void* function) {
    (void)name;
    return !py_isidentical(value, function);
}

static py_Ref k_find_native_module(BinTree* modules, py_Ref function) {
    if(modules == NULL) return NULL;
    if(modules->value.type == tp_module &&
       !py_applydict(&modules->value, k_differs_from, function)) {
        return &modules->value;
    }
    py_Ref found = k_find_native_module(modules->left, function);
    return found ? found : k_find_native_module(modules->right, function);
}

static bool k_nativefunc_module(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref module = pk_current_vm->builtins;
    if(py_applydict(module, k_differs_from, argv)) {
        module = k_find_native_module(&pk_current_vm->modules, argv);
    }
    if(module == NULL) {
        py_newnone(py_retval());
        return true;
    }
    py_ModuleInfo* info = py_touserdata(module);
    py_newstrv(py_retval(), c11_string__sv(info->path));
    return true;
}

// Write bytes as in b'...'. A bytearray escapes the single quote even between double quotes.
static void k_write_bytes(c11_sbuf* buf, const unsigned char* data, int size) {
    bool single = size > 0 && memchr(data, '\'', (size_t)size) != NULL;
    bool twice = size > 0 && memchr(data, '"', (size_t)size) != NULL;
    char quote = single && !twice ? '"' : '\'';
    c11_sbuf__write_char(buf, 'b');
    c11_sbuf__write_char(buf, quote);
    for(int i = 0; i < size; i++) {
        unsigned char c = data[i];
        if(c == quote || c == '\\') {
            c11_sbuf__write_char(buf, '\\');
            c11_sbuf__write_char(buf, (char)c);
        } else if(c == '\t') {
            c11_sbuf__write_cstrn(buf, "\\t", 2);
        } else if(c == '\n') {
            c11_sbuf__write_cstrn(buf, "\\n", 2);
        } else if(c == '\r') {
            c11_sbuf__write_cstrn(buf, "\\r", 2);
        } else if(c >= 0x20 && c < 0x7f) {
            c11_sbuf__write_char(buf, (char)c);
        } else {
            c11_sbuf__write_cstrn(buf, "\\x", 2);
            c11_sbuf__write_hex(buf, c, false);
        }
    }
    c11_sbuf__write_char(buf, quote);
}

// The text of a set or a frozenset, whose members are the keys of the dict argv[1]
static bool k_repr_set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    PY_CHECK_ARG_TYPE(1, tp_dict);
    const char* name = py_tpname(argv->type);
    PyObject* object = argv->_obj;
    char text[128];
    snprintf(text, sizeof(text), "%.110s(...)", name);
    if(!k_repr_enter(object, text)) return true;
    Dict* members = py_touserdata(&argv[1]);
    bool plain = strcmp(name, "set") == 0 && members->length > 0;
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    if(!plain) {
        c11_sbuf__write_cstr(&buf, name);
        c11_sbuf__write_char(&buf, '(');
    }
    if(members->length > 0) c11_sbuf__write_char(&buf, '{');
    bool is_first = true;
    for(int i = 0; i < members->entries.length; i++) {
        DictEntry* entry = c11__at(DictEntry, &members->entries, i);
        if(py_isnil(&entry->key)) continue;
        if(!is_first) c11_sbuf__write_cstr(&buf, ", ");
        is_first = false;
        if(!k_repr_append(&buf, &entry->key)) {
            k_repr_leave(object);
            c11_sbuf__dtor(&buf);
            return false;
        }
    }
    k_repr_leave(object);
    if(!is_first) c11_sbuf__write_char(&buf, '}');
    if(!plain) c11_sbuf__write_char(&buf, ')');
    c11_sbuf__py_submit(&buf, py_retval());
    return true;
}

static void k_type_register(void) {
    py_bindproperty(tp_type, "__qualname__", type__qualname__, NULL);
    py_bindproperty(tp_type, "__doc__", type__doc__, type__doc__set);
}
