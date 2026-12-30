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

static void k_type_register(void) {
    py_bindproperty(tp_type, "__qualname__", type__qualname__, NULL);
    py_bindproperty(tp_type, "__doc__", type__doc__, type__doc__set);
}
