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

static void k_type_register(void) {
    py_bindproperty(tp_type, "__qualname__", type__qualname__, NULL);
    py_bindproperty(tp_type, "__doc__", type__doc__, type__doc__set);
}
