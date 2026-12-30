// Classes whose instances stand in for an int, str, float or tuple. Included by vendor/pocketpy.c.
//
// A class cannot derive from these types here. So a named tuple holds a tuple, and a member of an
// IntEnum holds an int, in the attribute `_kipferl_native`. The class says so in its `held` field,
// which subclasses inherit. A program cannot reach that field by accident, so its own attributes
// mean nothing here, whatever their names are.

// The type that the instances of `type` hold, or 0
PK_API py_Type pk_held_type(py_Type type) { return pk_typeinfo(type)->held; }

// What `value` holds, or NULL
PK_API py_Ref pk_held_value(py_Ref value) {
    if(!pk_typeinfo(value->type)->held || !value->is_ptr || value->_obj->slots != -1) return NULL;
    return py_getdict(value, py_name("_kipferl_native"));
}

// The tuple in a value: the tuple itself, or the one that a named tuple holds. NULL if there is none.
static py_Ref k_held_tuple(py_Ref value) {
    if(value->type == tp_tuple) return value;
    py_Ref held = value->type < tp_object ? NULL : pk_held_value(value);
    return held && held->type == tp_tuple ? held : NULL;
}

// _kipferl_holds(cls, kind): the instances of a new class hold a `kind`
static bool k_set_held_type(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_checktype(&argv[0], tp_type) || !py_checktype(&argv[1], tp_type)) return false;
    pk_typeinfo(py_totype(&argv[0]))->held = py_totype(&argv[1]);
    py_newnone(py_retval());
    return true;
}

// _kipferl_held(value): what `value` holds, or the value itself
static bool k_get_held(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref held = pk_held_value(argv);
    *py_retval() = held ? *held : *argv;
    return true;
}

// _kipferl_held_type(cls): the type that the instances of a class hold, or None
static bool k_get_held_type(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    if(!py_checktype(argv, tp_type)) return false;
    py_Type held = pk_held_type(py_totype(argv));
    *py_retval() = held ? *py_tpobject(held) : *py_None();
    return true;
}
