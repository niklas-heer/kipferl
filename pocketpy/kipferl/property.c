// The type `property`. Included by vendor/pocketpy.c.

enum { K_GETTER, K_SETTER, K_DELETER, K_PROPERTY_DOC, K_PROPERTY_SLOTS };

static void k_new_property(py_OutRef out) {
    py_newobject(out, tp_property, K_PROPERTY_SLOTS, 0);
    for(int i = 0; i < K_PROPERTY_SLOTS; i++)
        py_setslot(out, i, py_None());
}

// property(fget=None, fset=None, fdel=None, doc=None)
static bool property__new__(int argc, py_Ref argv) {
    if(argc > 1 + K_PROPERTY_SLOTS) {
        return TypeError("property() takes at most 4 arguments (%d given)", argc - 1);
    }
    k_new_property(py_retval());
    for(int i = 1; i < argc; i++)
        py_setslot(py_retval(), i - 1, &argv[i]);
    return true;
}

// A decorator such as `@name.setter` gives a new property with one more function
static bool k_property_with(int argc, py_Ref argv, int slot) {
    PY_CHECK_ARGC(2);
    k_new_property(py_retval());
    for(int i = 0; i < K_PROPERTY_SLOTS; i++)
        py_setslot(py_retval(), i, i == slot ? &argv[1] : py_getslot(argv, i));
    return true;
}

static bool property_getter(int argc, py_Ref argv) { return k_property_with(argc, argv, K_GETTER); }

static bool property_setter(int argc, py_Ref argv) { return k_property_with(argc, argv, K_SETTER); }

static bool property_deleter(int argc, py_Ref argv) {
    return k_property_with(argc, argv, K_DELETER);
}

static bool property_fget(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *py_getslot(argv, K_GETTER);
    return true;
}

static bool property_fset(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *py_getslot(argv, K_SETTER);
    return true;
}

static bool property_fdel(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *py_getslot(argv, K_DELETER);
    return true;
}

static bool property__doc__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref getter = py_getslot(argv, K_GETTER);
    *py_retval() = *py_getslot(argv, K_PROPERTY_DOC);
    if(!py_isnone(py_retval()) || !py_istype(getter, tp_function)) return true;
    return py_getattr(getter, py_name("__doc__"));
}

static bool property__doc__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_setslot(argv, K_PROPERTY_DOC, &argv[1]);
    py_newnone(py_retval());
    return true;
}

// Call one of the functions for the attribute `name` of argv[0]
static bool k_call_property(py_Ref property, int slot, py_Name name, int argc, py_Ref argv) {
    static const char* const missing[] = {"getter", "setter", "deleter"};
    py_Ref function = py_getslot(property, slot);
    if(!py_isnone(function)) return py_call(function, argc, argv);
    py_TypeInfo* ti = pk_typeinfo(argv->type);
    return py_exception(tp_AttributeError,
                        "property '%n' of '%n' object has no %s",
                        name,
                        ti->qualname ? ti->qualname : ti->name,
                        missing[slot]);
}

py_Type pk_property__register() {
    py_Type type = pk_newtype("property", tp_object, NULL, NULL, false, true);
    py_bindmagic(type, __new__, property__new__);
    py_bindmethod(type, "getter", property_getter);
    py_bindmethod(type, "setter", property_setter);
    py_bindmethod(type, "deleter", property_deleter);
    py_bindproperty(type, "fget", property_fget, NULL);
    py_bindproperty(type, "fset", property_fset, NULL);
    py_bindproperty(type, "fdel", property_fdel, NULL);
    py_bindproperty(type, "__doc__", property__doc__, property__doc__set);
    return type;
}
