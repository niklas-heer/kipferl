// The names of types and the text for an object without a __repr__. Included by vendor/pocketpy.c.

static bool k_name_is(py_Name name, const char* text);

/************ names ************/

// The module that a type names, or an empty text for `__module__ = None`
static c11_sv k_module_of_type(py_TypeInfo* ti) {
    // a class can say that it belongs to another module
    py_Ref assigned = py_getdict(&ti->self, py_name("__module__"));
    if(assigned && assigned->type != tp_property) {
        return py_isstr(assigned) ? py_tosv(assigned) : (c11_sv){"", 0};
    }
    if(ti->module && !py_isnil(ti->module)) {
        py_ModuleInfo* mi = py_touserdata(ti->module);
        return c11_string__sv(mi->path);
    }
    return (c11_sv){"builtins", 8};
}

// Whether this is the built-in `bytearray`. The Rust runtime registers it, so it has no constant. A
// class of a program can have the same name, but its instances hold no bytes.
static bool k_is_bytearray(py_Type type) {
    py_TypeInfo* ti = pk_typeinfo(type);
    return ti->dtor && ti->base == tp_object && strcmp(py_name2str(ti->name), "bytearray") == 0;
}

// The name of a type as in its repr: with the module, unless the type is built in. The name of an
// exception in a traceback has no module either if the class is in the program itself.
static void k_write_type_name(c11_sbuf* buf, py_TypeInfo* ti, bool in_traceback) {
    c11_sv module = k_module_of_type(ti);
    if(in_traceback) {
        if(c11__sveq2(module, "__main__")) module.size = 0;
        else if(module.size == 0) module = (c11_sv){"<unknown>", 9};
    }
    if(module.size > 0 && !c11__sveq2(module, "builtins")) {
        c11_sbuf__write_sv(buf, module);
        c11_sbuf__write_char(buf, '.');
    }
    pk_sprintf(buf, "%n", ti->qualname ? ti->qualname : ti->name);
}

// Return the name of a type without its module. As in CPython, the name of a built-in type can have
// a module, for example "types.UnionType".
static void k_type_name(py_TypeInfo* ti) {
    c11_sv name = py_name2sv(ti->name);
    bool has_module = ti->module && !py_isnil(ti->module);
    int dot = has_module ? -1 : c11_sv__index(name, '.');
    if(dot < 0) *py_retval() = *py_name2ref(ti->name);
    else py_newstrv(py_retval(), (c11_sv){name.data + dot + 1, name.size - dot - 1});
}

static bool type__name__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_type_name(py_touserdata(argv));
    return true;
}

static bool type__qualname__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TypeInfo* ti = py_touserdata(argv);
    if(ti->qualname) *py_retval() = *py_name2ref(ti->qualname);
    else k_type_name(ti);
    return true;
}

static bool type__module__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TypeInfo* ti = py_touserdata(argv);
    py_Ref assigned = py_getdict(argv, py_name("__module__"));
    c11_sv name = py_name2sv(ti->name);
    int dot = c11_sv__index(name, '.');
    if(assigned && assigned->type != tp_property) *py_retval() = *assigned;
    else if(dot >= 0 && !ti->qualname) py_newstrv(py_retval(), (c11_sv){name.data, dot});
    else py_newstrv(py_retval(), k_module_of_type(ti));
    return true;
}

// The names of a class can be assigned, those of a built-in type cannot
static bool k_check_new_name(int argc, py_Ref argv, const char* attribute, bool needs_text) {
    PY_CHECK_ARGC(2);
    py_TypeInfo* ti = py_touserdata(argv);
    if(ti->qualname == NULL) {
        return TypeError("cannot set '%s' attribute of immutable type '%n'", attribute, ti->name);
    }
    if(needs_text && !py_isstr(&argv[1])) {
        return TypeError("can only assign string to %n.%s, not '%t'",
                         ti->name,
                         attribute,
                         argv[1].type);
    }
    py_newnone(py_retval());
    return true;
}

static bool type__name__set(int argc, py_Ref argv) {
    if(!k_check_new_name(argc, argv, "__name__", true)) return false;
    if(k_has_nul(&argv[1])) {
        return ValueError("type name must not contain null characters");
    }
    ((py_TypeInfo*)py_touserdata(argv))->name = py_namev(py_tosv(&argv[1]));
    return true;
}

static bool type__qualname__set(int argc, py_Ref argv) {
    if(!k_check_new_name(argc, argv, "__qualname__", true)) return false;
    ((py_TypeInfo*)py_touserdata(argv))->qualname = py_namev(py_tosv(&argv[1]));
    return true;
}

static bool type__module__set(int argc, py_Ref argv) {
    if(!k_check_new_name(argc, argv, "__module__", false)) return false;
    py_setdict(argv, py_name("__module__"), &argv[1]);
    return true;
}

static void k_type_names_register(void) {
    py_bindproperty(tp_type, "__name__", type__name__, type__name__set);
    py_bindproperty(tp_type, "__qualname__", type__qualname__, type__qualname__set);
    py_bindproperty(tp_type, "__module__", type__module__, type__module__set);
}

/************ repr ************/

static bool type__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    c11_sbuf__write_cstr(&buf, "<class '");
    k_write_type_name(&buf, py_touserdata(argv), false);
    c11_sbuf__write_cstr(&buf, "'>");
    return c11_sbuf__py_submit(&buf, py_retval());
}

// The address in the default repr. Small values are not on the heap, so they show where they are.
static void* k_address(py_Ref value) { return value->is_ptr ? (void*)value->_obj : (void*)value; }

static bool object__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    c11_sbuf__write_char(&buf, '<');
    k_write_type_name(&buf, pk_typeinfo(argv->type), false);
    pk_sprintf(&buf, " object at %p>", k_address(argv));
    return c11_sbuf__py_submit(&buf, py_retval());
}
