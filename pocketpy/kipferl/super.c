// `super()` in instance methods, class methods and `__new__`, and `super(Class, object)`.
// Included by vendor/pocketpy.c.

// The slot of super() is the object, or the class in a class method and in `__new__`. It is nil for
// `super(Class)`, which waits until it is found as an attribute of an object.
typedef struct {
    py_Type owner;  // the class whose method calls super()
    py_Type start;  // the search starts here, 0 after `object`
    bool on_class;
} k_Super;

// The class that a class method gets
static py_Ref k_class_of_super(py_Ref self) {
    const k_Super* super = py_touserdata(self);
    py_Ref object = py_getslot(self, 0);
    return super->on_class ? object : py_tpobject(object->type);
}

static bool k_no_init_subclass(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    (void)argv;
    py_newnone(py_retval());
    return true;
}

// What super() finds if no class has the attribute, or NULL
static py_CFunction k_object_method(py_Name name) {
    if(name == __init__) return k_object_init;
    if(k_name_is(name, "__init_subclass__")) return k_no_init_subclass;
    return NULL;
}

static bool k_call_property(py_Ref property, int slot, py_Name name, int argc, py_Ref argv);

// The attributes of the super object itself: all that `super(Class)` has
static bool k_unbound_super_attribute(py_Ref self, py_Name name) {
    if(k_name_is(name, "__thisclass__")) {
        *py_retval() = *py_tpobject(((k_Super*)py_touserdata(self))->owner);
        return true;
    }
    if(k_name_is(name, "__self__") || k_name_is(name, "__self_class__")) {
        py_newnone(py_retval());
        return true;
    }
    py_Ref method = py_tpfindname(tp_super, name);
    if(method == NULL) return AttributeError(self, name);
    py_newboundmethod(py_retval(), self, method);
    return true;
}

static bool super__getattribute(py_Ref self, py_Name name) {
    const k_Super* super = py_touserdata(self);
    py_Ref object = py_getslot(self, 0);
    if(name == __class__) {
        *py_retval() = *py_tpobject(tp_super);
        return true;
    }
    if(py_isnil(object)) return k_unbound_super_attribute(self, name);
    py_Ref found = super->start ? py_tpfindname(super->start, name) : NULL;
    if(found == NULL) {
        if(k_name_is(name, "__self__")) {
            *py_retval() = *object;
            return true;
        }
        if(k_name_is(name, "__thisclass__")) {
            *py_retval() = *py_tpobject(super->owner);
            return true;
        }
        if(k_name_is(name, "__self_class__")) {
            *py_retval() = *k_class_of_super(self);
            return true;
        }
        py_CFunction method = k_object_method(name);
        if(method == NULL) return k_unbound_super_attribute(self, name);
        py_TValue function;
        py_newnativefunc(&function, method);
        if(name == __init__ && super->on_class) {
            *py_retval() = function;
            return true;
        }
        py_newboundmethod(py_retval(), object, &function);
        return true;
    }
    switch(found->type) {
        case tp_function:
        case tp_nativefunc:
            if(name == __new__ || super->on_class) break;
            py_newboundmethod(py_retval(), object, found);
            return true;
        case tp_staticmethod: found = py_getslot(found, 0); break;
        case tp_classmethod:
            return k_bind_held(py_getslot(found, 0), k_class_of_super(self));
        case tp_property:
            if(super->on_class) break;
            return k_call_property(found, 0, name, 1, object);
        default:
            if(!k_has_get(found)) break;
            return k_call_get(found, super->on_class ? NULL : object,
                              py_totype(k_class_of_super(self)));
    }
    py_assign(py_retval(), found);
    return true;
}

// Find the method `name` of super() at `self`, and put it and its first argument, or nil, there
static bool k_load_super_method(py_StackRef self, py_Name name) {
    const k_Super* super = py_touserdata(self);
    py_TValue object = *py_getslot(self, 0);
    if(py_isnil(&object)) return false;
    py_Ref found = super->start ? py_tpfindname(super->start, name) : NULL;
    if(found == NULL) {
        py_CFunction method = k_object_method(name);
        if(method == NULL || (name == __init__ && super->on_class)) return false;
        py_newnativefunc(&self[0], method);
        self[1] = object;
        return true;
    }
    switch(found->type) {
        case tp_function:
        case tp_nativefunc:
            self[1] = super->on_class ? *py_NIL() : object;
            self[0] = *found;
            return true;
        case tp_staticmethod:
            self[1] = *py_NIL();
            self[0] = *py_getslot(found, 0);
            return true;
        case tp_classmethod:
            if(!k_is_plain_method(py_getslot(found, 0))) return false;
            self[1] = *k_class_of_super(self);
            self[0] = *py_getslot(found, 0);
            return true;
        default: return false;
    }
}

static Function* k_frame_function(py_Frame* frame);

static bool k_has_first_argument(py_Frame* frame) {
    FuncDecl* declaration = k_frame_function(frame)->decl;
    return declaration->args.length > 0 || declaration->starred_arg == 0;
}

// `object` is nil or None if there is none
static bool k_new_super(py_Type owner, py_Ref object) {
    bool on_class = false;
    if(py_isnil(object) || py_isnone(object)) {
        object = py_NIL();
    } else if(py_istype(object, tp_type) && py_issubclass(py_totype(object), owner)) {
        on_class = true;
    } else if(!py_isinstance(object, owner)) {
        return TypeError("super(type, obj): obj must be an instance or subtype of type");
    }
    k_Super* super = py_newobject(py_retval(), tp_super, 1, sizeof(k_Super));
    *super = (k_Super){owner, pk_typeinfo(owner)->base, on_class};
    py_setslot(py_retval(), 0, object);
    return true;
}

static bool super__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    const k_Super* super = py_touserdata(argv);
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    pk_sprintf(&buf, "<super: <class '%t'>, ", super->owner);
    if(py_isnil(py_getslot(argv, 0))) c11_sbuf__write_cstr(&buf, "NULL>");
    else pk_sprintf(&buf, "<%t object>>", py_totype(k_class_of_super(argv)));
    return c11_sbuf__py_submit(&buf, py_retval());
}

// What `super(Class)` is as an attribute of `object`
static bool k_bind_super(py_Ref self, py_Ref object) {
    if(!py_isnil(py_getslot(self, 0)) || py_isnone(object)) {
        *py_retval() = *self;
        return true;
    }
    return k_new_super(((k_Super*)py_touserdata(self))->owner, object);
}

static bool super__get__(int argc, py_Ref argv) {
    if(argc < 2) return TypeError("expected at least 1 argument, got 0");
    if(argc > 3) return TypeError("expected at most 2 arguments, got %d", argc - 1);
    if(py_isnone(&argv[1]) && (argc == 2 || py_isnone(&argv[2]))) {
        return TypeError("__get__(None, None) is invalid");
    }
    return k_bind_super(argv, &argv[1]);
}
