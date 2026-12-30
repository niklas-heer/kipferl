// Attributes of types and objects that PocketPy lacks. Included by vendor/pocketpy.c.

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
    return py_issubclass(derived, base) || (derived == tp_bool && base == tp_int) ||
           (derived == tp_namedict && base == tp_dict);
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

static bool k_is_ordering(py_Name op) {
    return op == __lt__ || op == __le__ || op == __gt__ || op == __ge__;
}

static bool k_can_concatenate(py_Type type) {
    return type == tp_str || type == tp_bytes || type == tp_list || type == tp_tuple ||
           k_is_bytearray(type);
}

// Whether the right operand is asked before the left one. CPython does that when the right type is
// a subclass of the left type with its own reflected method. It also does it for `+` and `*` of a
// built-in sequence, which has no such numeric operator of its own.
static bool k_asks_right_first(py_Name op, py_Name rop, py_Type left, py_Type right) {
    if((op == __add__ || op == __mul__) && k_can_concatenate(left)) {
        return !k_can_concatenate(right) && py_tpfindmagic(right, rop);
    }
    if(left == tp_object || pk_typeinfo(left)->is_final || !py_issubclass(right, left)) return false;
    // a comparison asks the subclass even when it inherits the method
    if(op == __eq__ || op == __ne__ || k_is_ordering(op)) return true;
    py_Ref mine = py_tpfindname(right, rop);
    py_Ref theirs = py_tpfindname(left, rop);
    return mine && !(theirs && py_isidentical(mine, theirs));
}

static bool k_divmod(py_Ref argv) {
    py_TValue swapped[2] = {argv[1], argv[0]};
    py_Name reflected = py_name("__rdivmod__");
    bool right_first = argv[0].type != argv[1].type &&
                       k_asks_right_first(__divmod__, reflected, argv[0].type, argv[1].type);
    for(int i = 0; i < 2; i++) {
        bool left = (i == 0) != right_first;
        py_Ref operands = left ? argv : swapped;
        py_Ref method = py_tpfindmagic(operands->type, left ? __divmod__ : reflected);
        if(!method) continue;
        if(!py_call(method, 2, operands)) return false;
        if(!py_istype(py_retval(), tp_NotImplementedType)) return true;
    }
    return TypeError("unsupported operand type(s) for divmod(): '%t' and '%t'",
                     argv[0].type, argv[1].type);
}

// No operand has a method for the arithmetic operator `op`
static bool k_unsupported_operands(py_Name op, py_Type left, py_Type right, bool is_assignment) {
    if(op == __add__ && k_can_concatenate(left)) {
        if(left != tp_str && left != tp_list && left != tp_tuple) {
            return TypeError("can't concat %t to %t", right, left);
        }
        return TypeError("can only concatenate %t (not \"%t\") to %t", left, right, left);
    }
    // `x *= "a"` looks at the right operand only if x has no methods of a sequence
    bool is_plain = !is_assignment || left == tp_float || left == tp_NoneType ||
                    left == pk_current_vm->tp_complex;
    if(op == __mul__ && (k_can_concatenate(left) || (is_plain && k_can_concatenate(right)))) {
        return TypeError("can't multiply sequence by non-int of type '%t'",
                         k_can_concatenate(left) ? right : left);
    }
    const char* text = op == __pow__ && !is_assignment ? "** or pow()" : pk_op2str(op);
    return TypeError("unsupported operand type(s) for %s%s: '%t' and '%t'",
                     text,
                     is_assignment ? "=" : "",
                     left,
                     right);
}

static bool k_no_init_subclass(int argc, py_Ref argv);
static bool int__new__(int argc, py_Ref argv);
static bool str__new__(int argc, py_Ref argv);
static bool complex__new__(int argc, py_Ref argv);
static bool builtins_exit(int argc, py_Ref argv);
static bool builtins_round(int argc, py_Ref argv);
static bool builtins_compile(int argc, py_Ref argv);
static bool builtins__import__(int argc, py_Ref argv);
static bool module__new__(int argc, py_Ref argv);
static bool module__init__(int argc, py_Ref argv);

static bool k_no_keywords(py_CFunction function);

// The most arguments of a native that takes keywords, with the class of a `__new__`
#define K_NATIVE_ARGUMENTS 6

// Move the keyword arguments of a native, pairs of name and value from `p1` on, to their positions
// behind `argv`, which has room for K_NATIVE_ARGUMENTS values. A missing argument before the last
// one becomes nil. Gives the number of arguments or -1 for an error.
static int k_native_keywords(py_CFunction function, py_Ref argv, py_Ref p1, int kwargc) {
    static const struct {
        py_CFunction function;
        const char* name;
        int first;     // 1 after the class of a `__new__`
        int required;  // arguments without a default
        int count;
        const char* parameters[K_NATIVE_ARGUMENTS];
    } natives[] = {
        {str__new__, "str", 1, 0, 3, {"object", "encoding", "errors"}},
        {int__new__, "int", 1, 0, 2, {"", "base"}},
        {complex__new__, "complex", 1, 0, 2, {"real", "imag"}},
        {module__init__, "module", 1, 1, 2, {"name", "doc"}},
        {builtins_round, "round", 0, 1, 2, {"number", "ndigits"}},
        {builtins_exit, "exit", 0, 0, 1, {"code"}},
        {builtins_compile, "compile", 0, 3, 6,
         {"source", "filename", "mode", "flags", "dont_inherit", "optimize"}},
        {builtins__import__, "__import__", 0, 1, 5,
         {"name", "globals", "locals", "fromlist", "level"}},
    };
    const int length = (int)(sizeof(natives) / sizeof(natives[0]));
    if(function == module__new__) return (int)(p1 - argv);  // `__init__` reads them
    int n = 0;
    while(n < length && natives[n].function != function) n++;
    if(n == length) {
        // the `__init__` of an exception names the class of the new object
        py_Ref init = p1 > argv && py_isinstance(argv, tp_BaseException)
                          ? py_tpfindname(argv->type, __init__) : NULL;
        if(init && init->type == tp_nativefunc && init->_cfunc == function) {
            TypeError("%t() takes no keyword arguments", argv->type);
        } else if(function == k_no_init_subclass && py_istype(argv, tp_type)) {
            py_TypeInfo* ti = py_touserdata(argv);
            TypeError("%n.__init_subclass__() takes no keyword arguments",
                      ti->qualname ? ti->qualname : ti->name);
        } else {
            k_no_keywords(function);
        }
        return -1;
    }
    const char* name = natives[n].name;
    int first = natives[n].first;
    int positional = (int)(p1 - argv) - first;
    int count = natives[n].count;
    if(positional < 0) {
        TypeError("%s.__new__(): not enough arguments", name);
        return -1;
    }
    if(positional + kwargc > count) {
        TypeError("%s() takes at most %d arguments (%d given)", name, count, positional + kwargc);
        return -1;
    }
    py_TValue values[K_NATIVE_ARGUMENTS];
    for(int i = 0; i < count; i++) py_newnil(&values[i]);
    int last = positional;
    py_Name unknown = NULL;
    for(int i = 0; i < kwargc; i++) {
        py_Name keyword = (py_Name)py_toint(&p1[i * 2]);
        bool is_empty = py_name2sv(keyword).size == 0;
        int at = 0;
        while(at < count && (is_empty || !k_name_is(keyword, natives[n].parameters[at]))) at++;
        if(at == count) {
            unknown = keyword;
            continue;
        }
        if(at < positional) {
            TypeError("argument for %s() given by name ('%n') and position (%d)", name, keyword, at + 1);
            return -1;
        }
        values[at] = p1[i * 2 + 1];
        if(at >= last) last = at + 1;
    }
    for(int i = positional; i < natives[n].required; i++) {
        if(!py_isnil(&values[i])) continue;
        TypeError("%s() missing required argument '%s' (pos %d)",
                  name, natives[n].parameters[i], i + 1);
        return -1;
    }
    if(unknown) {
        TypeError("'%n' is an invalid keyword argument for %s()", unknown, name);
        return -1;
    }
    for(int i = positional; i < last; i++) argv[first + i] = values[i];
    return first + last;
}

static bool k_name_is(py_Name name, const char* text) { return c11__sveq2(py_name2sv(name), text); }

// The attributes that every object has through its type. A class can define them itself, so this
// comes after the usual lookup.
static bool k_object_attribute(py_Ref self, py_TypeInfo* type, py_Name name) {
    if(k_name_is(name, "__class__")) {
        *py_retval() = *py_tpobject(k_type_of(self));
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

static bool k_is_program_module(py_Ref module) {
    py_ModuleInfo* info = py_touserdata(module);
    return c11__sveq2(c11_string__sv(info->path), "__main__") ||
           py_getdict(module, py_name("__file__")) != NULL;
}

static py_Ref k_find_native_module(BinTree* modules, py_Ref function) {
    if(modules == NULL) return NULL;
    // A variable of the program that holds the function is no name for it
    if(modules->value.type == tp_module && !k_is_program_module(&modules->value) &&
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

// The dict whose keys are the items of a set or a frozenset
static py_Ref k_set_items(py_Ref self) {
    py_Ref items = py_hasdict(self) ? py_getdict(self, pk_current_vm->items_name) : NULL;
    if(items && py_istype(items, tp_dict)) return items;
    TypeError("expected a set or a frozenset, got '%t'", self->type);
    return NULL;
}

// Check the arguments of a set method that takes one item.
static bool k_set_check(const char* name, int argc, py_Ref argv) {
    if(argc != 2) {
        return TypeError("set.%s() takes exactly one argument (%d given)", name, argc - 1);
    }
    return k_set_items(argv) != NULL;
}

// repr(set) and repr(frozenset)
static bool k_write_set(c11_sbuf* buf, py_Ref self) {
    py_Ref attribute = k_set_items(self);
    if(!attribute) return false;
    py_TValue items = *attribute;
    const char* name = py_tpname(self->type);
    PyObject* object = self->_obj;
    char text[128];
    snprintf(text, sizeof(text), "%.110s(...)", name);
    if(!k_repr_enter(buf, object, text)) return true;
    py_push(&items);
    Dict* members = py_touserdata(&items);
    // CPython makes a list of the items and prints that, which counts as a level
    VM* vm = pk_current_vm;
    bool ok = k_enter_call(vm, k_getting_repr);
    if(ok) {
        bool plain = strcmp(name, "set") == 0 && members->length > 0;
        if(!plain) {
            c11_sbuf__write_cstr(buf, name);
            c11_sbuf__write_char(buf, '(');
        }
        bool is_empty = members->length == 0;
        if(!is_empty) c11_sbuf__write_char(buf, '{');
        bool is_first = true;
        for(int i = 0; i < members->entries.length && ok; i++) {
            DictEntry* entry = c11__at(DictEntry, &members->entries, i);
            if(py_isnil(&entry->key)) continue;
            if(!is_first) c11_sbuf__write_cstr(buf, ", ");
            is_first = false;
            ok = k_repr_append(buf, &entry->key);
        }
        if(!is_empty) c11_sbuf__write_char(buf, '}');
        if(!plain) c11_sbuf__write_char(buf, ')');
        k_leave_call(vm);
    }
    k_repr_leave(object);
    if(ok) py_pop();
    return ok;
}

static bool k_repr_set(int argc, py_Ref argv) { return k_repr_method(argc, argv, k_write_set); }

// hash(frozenset). The dict has the hash of each item, so nested sets need no recursion. The order
// of the items must not matter.
static bool k_hash_set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref items = k_set_items(argv);
    if(!items) return false;
    Dict* members = py_touserdata(items);
    uint64_t hash = ((uint64_t)members->length + 1) * 1927868237;
    for(int i = 0; i < members->entries.length; i++) {
        DictEntry* entry = c11__at(DictEntry, &members->entries, i);
        if(py_isnil(&entry->key)) continue;
        hash ^= (entry->hash ^ 89869747 ^ (entry->hash << 16)) * 3644798167;
    }
    hash ^= (hash >> 11) ^ (hash >> 25);
    py_newint(py_retval(), (py_i64)(hash * 69069 + 907133923));
    return true;
}

// Finding an item in a set failed. A set has no hash, so look for an equal frozenset instead.
static bool k_set_retry(py_Ref item) {
    if(!py_isinstance(item, py_totype(py_getbuiltin(py_name("set"))))) return false;
    if(!py_matchexc(tp_TypeError)) return false;
    py_clearexc(NULL);
    if(!py_call(py_getbuiltin(py_name("frozenset")), 1, item)) return false;
    *item = *py_retval();
    return true;
}

// These methods of a set are native, because code that ends with `finally: names.discard(name)` has
// to work at the recursion limit too. A Python function would need one more call there.
static bool set__add(int argc, py_Ref argv) {
    if(!k_set_check("add", argc, argv)) return false;
    py_TValue none;
    py_newnone(&none);
    if(!py_dict_setitem(k_set_items(argv), &argv[1], &none)) return false;
    py_newnone(py_retval());
    return true;
}

static bool set__discard(int argc, py_Ref argv) {
    if(!k_set_check("discard", argc, argv)) return false;
    while(py_dict_delitem(k_set_items(argv), &argv[1]) < 0) {
        if(!k_set_retry(&argv[1])) return false;
    }
    py_newnone(py_retval());
    return true;
}

static bool set__remove(int argc, py_Ref argv) {
    if(!k_set_check("remove", argc, argv)) return false;
    py_push(&argv[1]);
    int found;
    while((found = py_dict_delitem(k_set_items(argv), py_peek(-1))) < 0) {
        if(!k_set_retry(py_peek(-1))) return false;
    }
    py_pop();
    if(found == 0) return KeyError(&argv[1]);
    py_newnone(py_retval());
    return true;
}

static bool set__contains__(int argc, py_Ref argv) {
    if(!k_set_check("__contains__", argc, argv)) return false;
    int found;
    while((found = py_dict_getitem(k_set_items(argv), &argv[1])) < 0) {
        if(!k_set_retry(&argv[1])) return false;
    }
    py_newbool(py_retval(), found);
    return true;
}

static bool set__len__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref items = k_set_items(argv);
    if(!items) return false;
    py_newint(py_retval(), py_dict_len(items));
    return true;
}

static void k_bind_set_functions(py_Ref builtins) {
    py_bindfunc(builtins, "_set_repr", k_repr_set);
    py_bindfunc(builtins, "_set_hash", k_hash_set);
    py_bindfunc(builtins, "_set_add", set__add);
    py_bindfunc(builtins, "_set_discard", set__discard);
    py_bindfunc(builtins, "_set_remove", set__remove);
    py_bindfunc(builtins, "_set_contains", set__contains__);
    py_bindfunc(builtins, "_set_len", set__len__);
}

static void k_type_register(void) {
    k_type_names_register();
    py_bindproperty(tp_type, "__doc__", type__doc__, type__doc__set);
}

static void k_add_names(py_Ref names, py_Ref object) {
    NameDict* dict = PyObject__dict(object->_obj);
    for(int i = 0; i < dict->used; i++) {
        py_Name name = dict->items[i].key;
        if(name) py_dict_setitem_by_str(names, py_name2str(name), py_None());
    }
}

static void k_names_of(py_Ref object, py_Ref names) {
    py_newdict(names);
    if(object->is_ptr && object->_obj->slots == -1) k_add_names(names, object);
    if(py_isinstance(object, tp_module)) return;
    py_Type type = object->type == tp_type ? pk_typeinfo(py_totype(object))->base : object->type;
    for(; type; type = pk_typeinfo(type)->base)
        k_add_names(names, py_tpobject(type));
}

// dir(object), or the names that locals() has
static bool builtins_dir(int argc, py_Ref argv) {
    if(argc > 1) return TypeError("dir expected at most 1 argument, got %d", argc);
    py_StackRef names = py_pushtmp();
    if(argc == 0) {
        py_newlocals(names);
        if(names->type == tp_namedict) {
            py_TValue module = *py_getslot(names, 0);
            k_names_of(&module, names);
        }
    } else {
        bool is_module = argv->type == tp_module;
        py_Ref method = is_module ? py_getdict(argv, py_name("__dir__"))
                                  : py_tpfindmagic(argv->type, py_name("__dir__"));
        if(method) {
            if(!py_call(method, is_module ? 0 : 1, argv)) return false;
            *names = *py_retval();
        } else {
            k_names_of(argv, names);
        }
    }
    if(!py_tpcall(tp_list, 1, names)) return false;
    *names = *py_retval();
    py_push(names);
    bool is_found = py_pushmethod(py_name("sort"));
    c11__rtassert(is_found);
    if(!py_vectorcall(0, 0)) return false;
    *py_retval() = *names;
    py_pop();
    return true;
}

/************ enum classes ************/

// The module enum gives `type` the methods that EnumType has in CPython. They belong to the enum
// classes only. The subscript of `type` serves list[int] and is no attribute of a class either.
static bool k_is_enum_only(py_Ref type, py_Ref attribute, py_Name name) {
    if(attribute->type != tp_function && !k_name_is(name, "__getitem__")) return false;
    return !pk_tpfindname(py_touserdata(type), py_name("_member_map_"));
}
