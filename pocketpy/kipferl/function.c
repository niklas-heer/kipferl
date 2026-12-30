// The attributes of function objects. Included by vendor/pocketpy.c.
//
// Functions made from one declaration share it, so an assigned attribute lives in the function
// object itself. functools.wraps, which renames one closure of many, depends on that.

static Function* k_self_function(py_Ref argv) { return py_touserdata(argv); }

static bool k_get_extra(Function* fn, int index) {
    if(fn->extra == NULL || py_isnil(&fn->extra[index])) return false;
    py_assign(py_retval(), &fn->extra[index]);
    return true;
}

static bool k_set_extra(py_Ref argv, int index) {
    k_function_extra(k_self_function(argv))[index] = argv[1];
    py_newnone(py_retval());
    return true;
}

static bool function__doc__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    if(k_get_extra(fn, KFN_DOC)) return true;
    if(fn->decl->docstring) py_newstrv(py_retval(), c11_string__sv(fn->decl->docstring));
    else py_newnone(py_retval());
    return true;
}

static bool function__doc__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    return k_set_extra(argv, KFN_DOC);
}

static bool function__name__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    if(k_get_extra(fn, KFN_NAME)) return true;
    py_newstr(py_retval(), fn->decl->code.name->data);
    return true;
}

static bool function__name__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_isstr(&argv[1])) return TypeError("__name__ must be set to a string object");
    return k_set_extra(argv, KFN_NAME);
}

static bool function__qualname__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    if(k_get_extra(fn, KFN_QUALNAME)) return true;
    if(fn->decl->qualname == NULL) return function__name__(argc, argv);
    py_newstr(py_retval(), fn->decl->qualname);
    return true;
}

static bool function__qualname__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_isstr(&argv[1])) return TypeError("__qualname__ must be set to a string object");
    return k_set_extra(argv, KFN_QUALNAME);
}

static bool function__module__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    if(k_get_extra(fn, KFN_MODULE)) return true;
    if(fn->module == NULL || fn->module->type != tp_module) return k_nativefunc_module(argc, argv);
    py_ModuleInfo* mi = py_touserdata(fn->module);
    py_newstrv(py_retval(), c11_string__sv(mi->path));
    return true;
}

static bool function__module__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    return k_set_extra(argv, KFN_MODULE);
}

static bool function__annotations__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TValue* extra = k_function_extra(k_self_function(argv));
    if(py_isnil(&extra[KFN_ANNOTATIONS])) py_newdict(&extra[KFN_ANNOTATIONS]);
    py_assign(py_retval(), &extra[KFN_ANNOTATIONS]);
    return true;
}

static bool function__annotations__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_isinstance(&argv[1], tp_dict)) return TypeError("__annotations__ must be set to a dict object");
    return k_set_extra(argv, KFN_ANNOTATIONS);
}

// The parameters with a default that take positional arguments
static int k_positional_defaults(const FuncDecl* decl) {
    return decl->kwonly < 0 ? decl->kwargs.length : decl->kwonly;
}

static bool function__defaults__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    int count = k_positional_defaults(fn->decl);
    if(count == 0) {
        py_newnone(py_retval());
        return true;
    }
    py_Ref items = py_newtuple(py_retval(), count);
    for(int i = 0; i < count; i++)
        items[i] = *k_default(fn, i);
    return true;
}

static bool function__defaults__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    Function* fn = k_self_function(argv);
    int count = k_positional_defaults(fn->decl);
    if(argv[1].type != tp_tuple || py_tuple_len(&argv[1]) != count) {
        return py_exception(tp_NotImplementedError, "Kipferl can only replace __defaults__ with as many values");
    }
    py_TValue all;
    py_Ref items = py_newtuple(&all, fn->decl->kwargs.length);
    for(int i = 0; i < fn->decl->kwargs.length; i++)
        items[i] = i < count ? *py_tuple_getitem(&argv[1], i) : *k_default(fn, i);
    fn->defaults = all;
    py_newnone(py_retval());
    return true;
}

static bool function__kwdefaults__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    py_StackRef result = py_pushtmp();
    py_newnone(result);
    for(int i = k_positional_defaults(fn->decl); i < fn->decl->kwargs.length; i++) {
        py_TValue* value = k_default(fn, i);
        if(py_isnil(value)) continue;
        if(py_isnone(result)) py_newdict(result);
        const FuncDeclKwArg* kw = c11__at(FuncDeclKwArg, &fn->decl->kwargs, i);
        if(!py_dict_setitem(result, py_name2ref(kw->key), (py_Ref)value)) return false;
    }
    py_assign(py_retval(), result);
    py_pop();
    return true;
}

static bool function__closure__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Function* fn = k_self_function(argv);
    if(fn->cells == NULL) {
        py_newnone(py_retval());
        return true;
    }
    int count = fn->decl->freenames.length;
    py_Ref items = py_newtuple(py_retval(), count);
    for(int i = 0; i < count; i++)
        items[i] = fn->cells[i];
    return true;
}

static bool cell_contents(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref value = k_cell_value(argv);
    if(py_isnil(value)) return ValueError("Cell is empty");
    py_assign(py_retval(), value);
    return true;
}

static bool cell_contents_set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    *k_cell_value(argv) = argv[1];
    py_newnone(py_retval());
    return true;
}

static py_Type k_cell_register(void) {
    py_Type type = pk_newtype("cell", tp_object, NULL, NULL, false, true);
    py_bindproperty(type, "cell_contents", cell_contents, cell_contents_set);
    return type;
}

static bool function__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    if(!function__qualname__(1, argv)) return false;
    py_TValue name = *py_retval();
    if(k_self_function(argv)->cfunc) {
        py_newfstr(py_retval(), "<built-in function %v>", py_tosv(&name));
    } else {
        py_newfstr(py_retval(), "<function %v at %p>", py_tosv(&name), argv->_obj);
    }
    return true;
}

py_Type pk_function__register() {
    py_Type type =
        pk_newtype("function", tp_object, NULL, (void (*)(void*))Function__dtor, false, true);
    py_bindproperty(type, "__doc__", function__doc__, function__doc__set);
    py_bindproperty(type, "__name__", function__name__, function__name__set);
    py_bindproperty(type, "__qualname__", function__qualname__, function__qualname__set);
    py_bindproperty(type, "__module__", function__module__, function__module__set);
    py_bindproperty(type, "__annotations__", function__annotations__, function__annotations__set);
    py_bindproperty(type, "__defaults__", function__defaults__, function__defaults__set);
    py_bindproperty(type, "__kwdefaults__", function__kwdefaults__, NULL);
    py_bindproperty(type, "__closure__", function__closure__, NULL);
    py_bindmagic(type, __repr__, function__repr__);
    return type;
}
