// Pickling of functions, methods and classes by their name. Included by vendor/pocketpy.c.

static const char k_locals[] = "<locals>";

static bool k_check_not_local(const char* qualname) {
    if(strstr(qualname, k_locals) == NULL) return true;
    return py_exception(tp_AttributeError, "Can't get local object '%s'", qualname);
}

/************ classes ************/

// The path of a class in the header of a pickle: "module.Outer.Inner"
static void k_write_type_path(c11_sbuf* buf, py_TypeInfo* ti) {
    if(!py_isnil(ti->module)) {
        c11_sbuf__write_sv(buf, k_module_of_type(ti));
        c11_sbuf__write_char(buf, '.');
    }
    pk_sprintf(buf, "%n", ti->qualname ? ti->qualname : ti->name);
}

static bool k_check_picklable_type(py_TypeInfo* ti) {
    return ti->qualname == NULL || k_check_not_local(py_name2str(ti->qualname));
}

// Follow the names in `path`, separated by dots, from `module` on. Gives 0 if there is no class.
static py_Type k_find_nested_type(py_Ref module, c11_sv path) {
    py_Ref found = module;
    while(true) {
        int dot = c11_sv__index(path, '.');
        c11_sv name = dot < 0 ? path : c11_sv__slice2(path, 0, dot);
        found = py_getdict(found, py_namev(name));
        if(found == NULL || !py_istype(found, tp_type)) return 0;
        if(dot < 0) return py_totype(found);
        path = c11_sv__slice(path, dot + 1);
    }
}

static py_Type k_find_pickled_type(c11_sv path, bool may_import) {
    char module[PK_MAX_MODULE_PATH_LEN + 1];
    for(int dot = path.size - 1; dot > 0; dot--) {
        if(path.data[dot] != '.' || dot > PK_MAX_MODULE_PATH_LEN) continue;
        memcpy(module, path.data, (size_t)dot);
        module[dot] = '\0';
        py_Ref found = py_getmodule(module);
        if(found == NULL && may_import) {
            int result = py_import(module);
            if(result < 0) py_clearexc(NULL);
            if(result > 0) found = py_retval();
        }
        if(found == NULL) continue;
        py_Type type = k_find_nested_type(found, c11_sv__slice(path, dot + 1));
        if(type != 0) return type;
    }
    return 0;
}

static py_Type pkl__header_find_type(c11_sv path) {
    if(c11_sv__index(path, '.') < 0) return py_gettype(NULL, py_namev(path));
    py_Type type = k_find_pickled_type(path, false);
    return type ? type : k_find_pickled_type(path, true);
}

/************ functions and methods ************/

// [module, qualname] -> [module, qualname, what the names lead to], or false without an exception
static bool k_push_global(void) {
    py_StackRef names = py_peek(-2);
    int result = py_import(py_tostr(&names[0]));
    if(result < 0) py_clearexc(NULL);
    if(result <= 0) return false;
    py_push(py_retval());
    c11_sv path = py_tosv(&names[1]);
    while(path.size > 0) {
        int dot = c11_sv__index(path, '.');
        c11_sv name = dot < 0 ? path : c11_sv__slice2(path, 0, dot);
        if(!py_getattr(&names[2], py_namev(name))) {
            py_clearexc(NULL);
            return false;
        }
        names[2] = *py_retval();
        path = dot < 0 ? (c11_sv){"", 0} : c11_sv__slice(path, dot + 1);
    }
    return true;
}

static bool k_write_getattr(PickleObject* buf, c11_sv name) {
    pkl__emit_op(buf, PKL_GETATTR);
    PickleObject__write_bytes(buf, name.data, name.size);
    pkl__emit_op(buf, 0);
    return true;
}

// A function is stored as the names that lead to it
static bool k_write_function(PickleObject* buf, py_Ref function) {
    if(function->is_ptr && pkl__try_memo(buf, function->_obj)) return true;
    py_StackRef names = pk_current_vm->stack.sp;
    if(!py_getattr(function, py_name("__module__"))) return false;
    if(!py_isstr(py_retval())) py_newstr(py_retval(), "builtins");  // the methods of built-in types
    py_push(py_retval());
    if(!py_getattr(function, py_name("__qualname__"))) return false;
    if(!py_isstr(py_retval())) return TypeError("__qualname__ must be a string");
    py_push(py_retval());
    if(!k_check_not_local(py_tostr(&names[1]))) return false;
    bool is_found = k_push_global();
    if(!is_found || !py_isidentical(&names[2], function)) {
        if(!py_repr(function)) return false;
        const char* text = is_found ? "Can't pickle %v: it's not the same object as %s.%s"
                                    : "Can't pickle %v: %s.%s cannot be found";
        return ValueError(text, py_tosv(py_retval()), py_tostr(&names[0]), py_tostr(&names[1]));
    }
    pkl__emit_op(buf, PKL_IMPORT_PATH);
    pkl__emit_cstr(buf, py_tostr(&names[0]));
    c11_sv path = py_tosv(&names[1]);
    for(int dot; (dot = c11_sv__index(path, '.')) >= 0; path = c11_sv__slice(path, dot + 1))
        k_write_getattr(buf, c11_sv__slice2(path, 0, dot));
    k_write_getattr(buf, path);
    pk_current_vm->stack.sp = names;
    if(function->is_ptr) pkl__store_memo(buf, function->_obj);
    return true;
}

// A bound method is stored as its object and its name
static bool k_write_bound_method(PickleObject* buf, py_Ref method) {
    if(pkl__try_memo(buf, method->_obj)) return true;
    if(!pkl__write_object(buf, py_getslot(method, K_METHOD_SELF))) return false;
    if(!py_getattr(py_getslot(method, K_METHOD_FUNCTION), py_name("__name__"))) return false;
    if(!py_isstr(py_retval())) return TypeError("__name__ must be a string");
    k_write_getattr(buf, py_tosv(py_retval()));
    pkl__store_memo(buf, method->_obj);
    return true;
}

// `obj.__dict__` is stored as a dict. The names of a class cannot be stored.
static bool k_write_names(PickleObject* buf, py_Ref names) {
    if(py_istype(py_getslot(names, 0), tp_type)) {
        return TypeError("cannot pickle 'mappingproxy' object");
    }
    k_names_to_dict(names, py_pushtmp());
    if(!pkl__write_object(buf, py_peek(-1))) return false;
    py_pop();
    return true;
}
