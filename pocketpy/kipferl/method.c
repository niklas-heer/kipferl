// Objects that wrap another callable: bound methods, `staticmethod`, `classmethod` and
// `iter(function, stop)`. Included by vendor/pocketpy.c.

/************ the names of native functions ************/

typedef struct KNativeName {
    py_Ref function;
    py_Name name;
} KNativeName;

static bool k_is_other_entry(py_Name name, py_Ref value, void* ctx) {
    KNativeName* search = ctx;
    if(value->type == tp_classmethod || value->type == tp_staticmethod) value = py_getslot(value, 0);
    if(!py_isidentical(value, search->function)) return true;
    search->name = name;
    return false;
}

// A function made in C does not know its name, so look for the module or type that contains it.
// Gives NULL for a function that is in none of them.
static py_Name k_native_name(py_Ref function, py_TypeInfo** owner) {
    VM* vm = pk_current_vm;
    KNativeName search = {.function = function};
    *owner = NULL;
    if(!py_applydict(vm->builtins, k_is_other_entry, &search)) return search.name;
    py_Ref module = k_find_native_module(&vm->modules, function);
    if(module && !py_applydict(module, k_is_other_entry, &search)) return search.name;
    for(int i = 1; i < vm->types.length; i++) {
        py_TypeInfo* ti = c11__getitem(TypePointer, &vm->types, i).ti;
        if(!ti || py_applydict(&ti->self, k_is_other_entry, &search)) continue;
        *owner = ti;
        return search.name;
    }
    return NULL;
}

static bool nativefunc__name__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TypeInfo* owner;
    py_Name name = k_native_name(argv, &owner);
    if(name == NULL) return AttributeError(argv, py_name("__name__"));
    *py_retval() = *py_name2ref(name);
    return true;
}

static bool nativefunc__qualname__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TypeInfo* owner;
    py_Name name = k_native_name(argv, &owner);
    if(name == NULL) return AttributeError(argv, py_name("__qualname__"));
    if(owner) py_newfstr(py_retval(), "%n.%n", owner->name, name);
    else *py_retval() = *py_name2ref(name);
    return true;
}

// The error for a keyword argument that a native function does not take
static bool k_no_keywords(py_CFunction function) {
    py_TValue value;
    py_newnativefunc(&value, function);
    py_TypeInfo* owner;
    py_Name name = k_native_name(&value, &owner);
    if(name == NULL) return TypeError("a built-in function takes no keyword arguments");
    if(owner == NULL) return TypeError("%n() takes no keyword arguments", name);
    if(name == __new__) return TypeError("%n() takes no keyword arguments", owner->name);
    return TypeError("%n.%n() takes no keyword arguments", owner->name, name);
}

static bool nativefunc__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TypeInfo* owner;
    py_Name name = k_native_name(argv, &owner);
    if(owner) {
        py_newfstr(py_retval(), "<method '%n' of '%n' objects>", name, owner->name);
        return true;
    }
    py_newfstr(py_retval(), "<built-in function %s>", name ? py_name2str(name) : "?");
    return true;
}

py_Type pk_nativefunc__register() {
    py_Type type =
        pk_newtype("builtin_function_or_method", tp_object, NULL, NULL, false, true);
    py_bindmagic(type, __repr__, nativefunc__repr__);
    py_bindproperty(type, "__module__", k_nativefunc_module, NULL);
    py_bindproperty(type, "__name__", nativefunc__name__, NULL);
    py_bindproperty(type, "__qualname__", nativefunc__qualname__, NULL);
    return type;
}

// The type that a program sees. A built-in function that takes arguments by name is a function object
// inside, and a method of a built-in object is a bound method.
static py_Type k_type_of(py_Ref value) {
    py_Ref function = value->type == tp_boundmethod ? py_getslot(value, 1) : value;
    if(function->type == tp_nativefunc) return tp_nativefunc;
    if(function->type == tp_function && ((Function*)py_touserdata(function))->cfunc) {
        return tp_nativefunc;
    }
    return value->type;
}

/************ bound methods ************/

enum { K_METHOD_SELF, K_METHOD_FUNCTION };

// types.MethodType(function, instance)
static bool boundmethod__new__(int argc, py_Ref argv) {
    if(argc != 3) return TypeError("method expected 2 arguments, got %d", argc - 1);
    if(!py_callable(&argv[1])) return TypeError("first argument must be callable");
    if(py_isnone(&argv[2])) return TypeError("instance must not be None");
    py_newobject(py_retval(), tp_boundmethod, 2, 0);
    py_setslot(py_retval(), K_METHOD_SELF, &argv[2]);
    py_setslot(py_retval(), K_METHOD_FUNCTION, &argv[1]);
    return true;
}

static bool boundmethod__self__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *py_getslot(argv, K_METHOD_SELF);
    return true;
}

static bool boundmethod__func__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *py_getslot(argv, K_METHOD_FUNCTION);
    return true;
}

// Every access to a method makes a new object, so compare what is in it. The objects have to be
// the same one, since `first.close` is not `second.close` even if first == second.
static bool boundmethod__eq__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_istype(&argv[1], tp_boundmethod)) {
        py_newnotimplemented(py_retval());
        return true;
    }
    if(!py_isidentical(py_getslot(argv, K_METHOD_SELF), py_getslot(&argv[1], K_METHOD_SELF))) {
        py_newbool(py_retval(), false);
        return true;
    }
    int is_equal = py_equal(py_getslot(argv, K_METHOD_FUNCTION),
                            py_getslot(&argv[1], K_METHOD_FUNCTION));
    if(is_equal < 0) return false;
    py_newbool(py_retval(), is_equal);
    return true;
}

static bool boundmethod__hash__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    int64_t hash;
    if(!py_hash(py_getslot(argv, K_METHOD_FUNCTION), &hash)) return false;
    py_Ref self = py_getslot(argv, K_METHOD_SELF);
    // not hash(self): the object may be unhashable
    uint64_t identity = self->is_ptr ? (uint64_t)(uintptr_t)self->_obj : (uint64_t)self->_i64;
    py_newint(py_retval(), (py_i64)((uint64_t)hash ^ (identity * 0x9E3779B97F4A7C15u)));
    return true;
}

static bool k_write_method(c11_sbuf* buf, py_Ref self) {
    py_Ref function = py_getslot(self, K_METHOD_FUNCTION);
    py_Ref object = py_getslot(self, K_METHOD_SELF);
    if(function->type == tp_nativefunc) {
        py_TypeInfo* owner;
        py_Name name = k_native_name(function, &owner);
        pk_sprintf(buf, "<built-in method %s of ", name ? py_name2str(name) : "?");
        if(object->type == tp_type) pk_sprintf(buf, "type object at %p>", object->_obj);
        else pk_sprintf(buf, "%t object at %p>", object->type, k_address(object));
        return true;
    }
    c11_sbuf__write_cstr(buf, "<bound method ");
    if(function->type == tp_function) {
        if(!function__qualname__(1, function)) return false;
        c11_sbuf__write_sv(buf, py_tosv(py_retval()));
    } else {
        c11_sbuf__write_char(buf, '?');
    }
    c11_sbuf__write_cstr(buf, " of ");
    if(!py_repr(object)) return false;
    c11_sbuf__write_sv(buf, py_tosv(py_retval()));
    c11_sbuf__write_char(buf, '>');
    return true;
}

static bool boundmethod__repr__(int argc, py_Ref argv) {
    return k_repr_method(argc, argv, k_write_method);
}

py_Type pk_boundmethod__register() {
    py_Type type = pk_newtype("method", tp_object, NULL, NULL, false, true);
    py_bindmagic(type, __new__, boundmethod__new__);
    py_bindproperty(type, "__self__", boundmethod__self__, NULL);
    py_bindproperty(type, "__func__", boundmethod__func__, NULL);
    py_bindmagic(type, __eq__, boundmethod__eq__);
    py_bindmagic(type, __ne__, pk_default__ne__);
    py_bindmagic(type, __hash__, boundmethod__hash__);
    py_bindmagic(type, __repr__, boundmethod__repr__);
    return type;
}

/************ staticmethod and classmethod ************/

static bool k_new_wrapper(int argc, py_Ref argv, py_Type type) {
    if(argc != 2) return TypeError("%t expected 1 argument, got %d", type, argc - 1);
    py_newobject(py_retval(), type, 1, 0);
    py_setslot(py_retval(), 0, &argv[1]);
    return true;
}

static bool staticmethod__new__(int argc, py_Ref argv) {
    return k_new_wrapper(argc, argv, tp_staticmethod);
}

static bool classmethod__new__(int argc, py_Ref argv) {
    return k_new_wrapper(argc, argv, tp_classmethod);
}

static bool wrapper__func__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *py_getslot(argv, 0);
    return true;
}

static bool k_write_wrapper(c11_sbuf* buf, py_Ref self) {
    if(!py_repr(py_getslot(self, 0))) return false;
    pk_sprintf(buf, "<%t(", self->type);
    c11_sbuf__write_sv(buf, py_tosv(py_retval()));
    c11_sbuf__write_cstr(buf, ")>");
    return true;
}

static bool wrapper__repr__(int argc, py_Ref argv) {
    return k_repr_method(argc, argv, k_write_wrapper);
}

static py_Type k_register_wrapper(const char* name, py_CFunction new_wrapper) {
    py_Type type = pk_newtype(name, tp_object, NULL, NULL, false, true);
    py_bindmagic(type, __new__, new_wrapper);
    py_bindmagic(type, __repr__, wrapper__repr__);
    py_bindproperty(type, "__func__", wrapper__func__, NULL);
    py_bindproperty(type, "__wrapped__", wrapper__func__, NULL);
    return type;
}

py_Type pk_staticmethod__register() {
    return k_register_wrapper("staticmethod", staticmethod__new__);
}

py_Type pk_classmethod__register() { return k_register_wrapper("classmethod", classmethod__new__); }

// The function that `self` wraps, which has the attributes that `self` itself does not have
static py_Ref k_wrapped_function(py_Ref self) {
    switch(self->type) {
        case tp_boundmethod: return py_getslot(self, K_METHOD_FUNCTION);
        case tp_staticmethod:
        case tp_classmethod: return py_getslot(self, 0);
        default: return NULL;
    }
}

/************ iter(function, stop) ************/

enum { K_ITER_FUNCTION, K_ITER_STOP };

static bool builtins_iter(int argc, py_Ref argv) {
    if(argc == 1) return py_iter(argv);
    if(argc == 0) return TypeError("iter expected at least 1 argument, got 0");
    if(argc > 2) return TypeError("iter expected at most 2 arguments, got %d", argc);
    if(!py_callable(argv)) return TypeError("iter(v, w): v must be callable");
    py_newobject(py_retval(), pk_current_vm->tp_callable_iterator, 2, 0);
    py_setslot(py_retval(), K_ITER_FUNCTION, &argv[0]);
    py_setslot(py_retval(), K_ITER_STOP, &argv[1]);
    return true;
}

static bool k_finish_calls(py_Ref self) {
    py_newnil(py_getslot(self, K_ITER_FUNCTION));
    py_newnil(py_getslot(self, K_ITER_STOP));
    return StopIteration();
}

static bool callable_iterator__next__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TValue self = *argv;
    if(py_isnil(py_getslot(&self, K_ITER_FUNCTION))) return StopIteration();
    if(!py_call(py_getslot(&self, K_ITER_FUNCTION), 0, NULL)) {
        // a function can end the iteration itself
        if(pk_current_vm->unhandled_exc.type != tp_StopIteration) return false;
        py_clearexc(NULL);
        return k_finish_calls(&self);
    }
    // the function may have used this iterator up
    py_Ref stop = py_getslot(&self, K_ITER_STOP);
    if(py_isnil(stop)) return StopIteration();
    py_push(py_retval());
    int is_equal = py_isidentical(stop, py_peek(-1)) ? 1 : py_equal(stop, py_peek(-1));
    if(is_equal < 0) return false;
    *py_retval() = *py_peek(-1);
    py_pop();
    return is_equal ? k_finish_calls(&self) : true;
}

static bool callable_iterator__iter__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *argv;
    return true;
}

static bool callable_iterator__new__(int argc, py_Ref argv) {
    (void)argc;
    (void)argv;
    return TypeError("cannot create 'callable_iterator' instances");
}

static void k_callable_iterator_register(void) {
    py_Type type = pk_newtype("callable_iterator", tp_object, NULL, NULL, false, true);
    pk_current_vm->tp_callable_iterator = type;
    py_bindmagic(type, __new__, callable_iterator__new__);
    py_bindmagic(type, __iter__, callable_iterator__iter__);
    py_bindmagic(type, __next__, callable_iterator__next__);
}

/************ built-in functions as class attributes ************/

// Functions of a module that are written in the other language than in CPython. NULL stands for
// every function of the module.
typedef struct {
    const char* module;
    const char* name;
} KFunctionName;

static bool k_is_listed(const KFunctionName* list, int count, const char* module, py_Name name) {
    for(int i = 0; i < count; i++) {
        if(strcmp(list[i].module, module) != 0) continue;
        if(list[i].name == NULL || k_name_is(name, list[i].name)) return true;
    }
    return false;
}

// Whether CPython has `function` as a built-in function, which is no method when a class has it as
// an attribute. The methods of built-in types become methods.
static bool k_is_builtin_function(py_Ref function) {
    // written in Python here
    static const KFunctionName python[] = {
        {"builtins", NULL}, {"_operator", NULL}, {"operator", NULL}, {"time", NULL},
        {"sys", NULL}, {"struct", NULL}, {"cmath", NULL}, {"bisect", NULL}, {"stat", NULL},
        {"atexit", NULL}, {"grp", NULL}, {"pwd", NULL}, {"functools", "reduce"},
        {"functools", "cmp_to_key"}, {"abc", "get_cache_token"}, {"csv", NULL}, {"hashlib", "md5"},
        {"hashlib", "sha1"}, {"hashlib", "sha256"}, {"hashlib", "sha512"}, {"io", "open_code"},
        {"io", "text_encoding"}, {"keyword", NULL}, {"os", "WCOREDUMP"}, {"os", "WEXITSTATUS"},
        {"os", "WIFCONTINUED"}, {"os", "WIFEXITED"}, {"os", "WIFSIGNALED"},
        {"os", "WIFSTOPPED"}, {"os", "WSTOPSIG"}, {"os", "WTERMSIG"}, {"os", "device_encoding"},
        {"os", "execve"}, {"os", "fspath"}, {"os", "scandir"}, {"os", "sched_getaffinity"},
        {"os", "wait"}, {"os", "waitstatus_to_exitcode"}, {"secrets", "choice"},
        {"sqlite3", "connect"}, {"statistics", "fsum"}, {"statistics", "sumprod"},
        {"warnings", "warn"}, {"warnings", "warn_explicit"},
    };
    // written in C or Rust here
    static const KFunctionName native[] = {
        {"base64", NULL}, {"copy", NULL}, {"fnmatch", NULL}, {"os.path", NULL},
        {"posixpath", NULL}, {"re", NULL}, {"secrets", NULL}, {"traceback", NULL},
        {"typing", NULL}, {"heapq", "nlargest"}, {"heapq", "nsmallest"}, {"os", "fsdecode"},
        {"os", "fsencode"}, {"inspect", "isgeneratorfunction"},
    };
    if(function->type == tp_nativefunc) {
        if(function->extra != 0) return false;  // it belongs to a type
    } else if(function->type == tp_function) {
        Function* data = py_touserdata(function);
        if(data->receiver != 0 || data->clazz != NULL) return false;
        if(data->cfunc == NULL) {
            const char* name = data->decl->code.name->data;
            if(data->module == NULL || name[0] == '<') return false;
            const char* module = ((py_ModuleInfo*)py_touserdata(data->module))->path->data;
            return k_is_listed(python, c11__count_array(python), module, py_name(name));
        }
    } else {
        return false;
    }
    for(int i = 0; i < (int)c11__count_array(native); i++) {
        py_Ref module = py_getmodule(native[i].module);
        if(module == NULL) continue;
        if(native[i].name) {
            py_Ref entry = py_getdict(module, py_name(native[i].name));
            if(entry && py_isidentical(entry, function)) return false;
        } else {
            KNativeName search = {.function = function};
            if(py_applydict(module, k_is_other_entry, &search)) continue;
            // os.path has two that are built in: `normpath` and its private name of os.fspath
            return k_name_is(search.name, "normpath") || py_name2str(search.name)[0] == '_';
        }
    }
    return true;
}

// Whether the running code is a module that Kipferl contains. Its classes use native functions as
// their methods.
static bool k_runs_embedded_module(void) {
    py_Frame* frame = pk_current_vm->top_frame;
    if(frame == NULL || frame->module == NULL) return true;
    const char* path = ((py_ModuleInfo*)py_touserdata(frame->module))->path->data;
    if(strcmp(path, "__main__") == 0) return false;
    if(load_kPythonLib(path) != NULL) return true;
    return py_getdict(frame->module, py_name("__file__")) == NULL;  // no file: made in Rust
}

// A built-in function in a class gets the wrapper of a static method, so finding an attribute
// costs nothing more. False for every other value.
static bool k_wrap_builtin_function(py_Ref value, py_OutRef out) {
    if(value->type != tp_nativefunc && value->type != tp_function) return false;
    if(k_runs_embedded_module() || !k_is_builtin_function(value)) return false;
    py_newobject(out, tp_staticmethod, 1, 0);
    py_setslot(out, 0, value);
    return true;
}
