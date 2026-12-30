// `__getattribute__`, `__setattr__` and `__delattr__` of a class, and descriptors: attributes of a
// class whose type has `__get__`, `__set__` or `__delete__`. Included by vendor/pocketpy.c.
//
// A type knows whether it has such methods, so an ordinary attribute costs one comparison at most:
// `getattribute`, `setattribute` and `delattribute` in py_TypeInfo call the methods of a class, and
// `descriptor` says what the instances of a type do as attributes of a class.

enum { K_HAS_GET = 1, K_HAS_SET = 2 };  // K_HAS_SET is for `__set__` and `__delete__`

enum { K_ATTRIBUTE_ERROR, K_ATTRIBUTE_FOUND, K_ATTRIBUTE_MISSING };

// Nearly every use of an attribute comes through here, so a call of its own would be felt
#define K_ALWAYS_INLINE __attribute__((always_inline)) static inline

K_ALWAYS_INLINE int k_find_attribute(py_Ref self, py_TypeInfo* ti, py_Name name);
K_ALWAYS_INLINE bool k_store_attribute(py_Ref self, py_TypeInfo* ti, py_Name name, py_Ref val);
K_ALWAYS_INLINE bool k_delete_attribute(py_Ref self, py_TypeInfo* ti, py_Name name);

// Whether an attribute has all of these methods. Only classes made after the start of the runtime
// define them in Python.
K_ALWAYS_INLINE bool k_descriptor_has(py_Ref attribute, int methods) {
    if(attribute->type <= tp_KeyError) return false;
    return (pk_typeinfo(attribute->type)->descriptor & methods) == methods;
}

// Call the special method `name` of `self`, which its type has. The stack stays as it was.
static bool k_call_special(py_Ref self, py_Name name, int argc, const py_TValue* argv) {
    VM* vm = pk_current_vm;
    if(!k_enter_call(vm, " while calling a Python object")) return false;
    py_StackRef call = vm->stack.sp;
    py_TValue object = *self;
    vm->stack.sp += 2;
    k_bind_special(py_tpfindmagic(object.type, name), &object, call);
    for(int i = 0; i < argc; i++) *vm->stack.sp++ = argv[i];
    bool ok = py_vectorcall((uint16_t)argc, 0);
    if(!ok) vm->stack.sp = call;
    k_leave_call(vm);
    return ok;
}

/************ descriptors ************/

static py_Name k_property_name(py_Ref property) {
    py_Ref getter = py_getslot(property, K_GETTER);
    if(getter->type != tp_function) return py_name("?");
    const Function* function = py_touserdata(getter);
    return py_name(function->decl->code.name->data);
}

static bool k_has_get(py_Ref attribute) { return k_descriptor_has(attribute, K_HAS_GET); }

// descriptor.__get__(object or None, owner)
static bool k_call_get(py_Ref descriptor, py_Ref object, py_Type owner) {
    py_TValue argv[] = {object ? *object : *py_None(), *py_tpobject(owner)};
    return k_call_special(descriptor, __get__, 2, argv);
}

// descriptor.__set__(object, value), or descriptor.__delete__(object) without a value
static bool k_call_set(py_Ref descriptor, py_Ref object, py_Ref value) {
    py_Name name = value ? __set__ : __delete__;
    if(py_tpfindname(descriptor->type, name) == NULL) {
        return py_exception(tp_AttributeError, "%n", name);
    }
    py_TValue argv[] = {*object, value ? *value : *py_NIL()};
    return k_call_special(descriptor, name, value ? 2 : 1, argv);
}

/************ special methods that are objects ************/

// The engine calls a special method with the object as the first argument. That is right for a
// function. Any other attribute gets the object through `__get__`, or not at all: a property gives
// the method, a classmethod takes the class, a bound method or a class takes nothing more. A
// `method object` stands for such an attribute until it is called, and each type keeps its own.
static py_Ref k_method_object(py_TypeInfo* ti, py_Name name, py_Ref found) {
    if(name == __new__) return found;
    if(py_isnil(&ti->methods)) py_newobject(&ti->methods, tp_object, -1, 0);
    py_Ref known = py_getdict(&ti->methods, name);
    if(known && py_isidentical(py_getslot(known, 0), found)) return known;
    py_TValue method;
    py_newobject(&method, pk_current_vm->tp_method_object, 1, 0);
    py_setslot(&method, 0, found);
    py_setdict(&ti->methods, name, &method);
    return py_getdict(&ti->methods, name);
}

// What a classmethod with `held` gives for the class `owner`. It asks a descriptor for its value,
// so a property behind a classmethod is an attribute of the class.
static bool k_bind_held(py_Ref held, py_Ref owner) {
    switch(held->type) {
        case tp_property: return k_call_property(held, K_GETTER, k_property_name(held), 1, owner);
        case tp_staticmethod: *py_retval() = *py_getslot(held, 0); return true;
        case tp_classmethod: return k_bind_held(py_getslot(held, 0), owner);
        default:
            if(k_has_get(held)) return k_call_get(held, owner, py_totype(owner));
            py_newboundmethod(py_retval(), owner, held);
            return true;
    }
}

// What the attribute `found` of the class of `self` gives for it, as the special method `name`
static bool k_bind_attribute(py_Ref found, py_Ref self) {
    switch(found->type) {
        case tp_property: return k_call_property(found, K_GETTER, k_property_name(found), 1, self);
        case tp_staticmethod: *py_retval() = *py_getslot(found, 0); return true;
        case tp_classmethod: return k_bind_held(py_getslot(found, 0), py_tpobject(self->type));
        default:
            if(k_has_get(found)) return k_call_get(found, self, self->type);
            *py_retval() = *found;
            return true;
    }
}

// Replace the method object by what to call for `self`
static bool k_bind_method_object(py_StackRef method, py_Ref self) {
    if(!k_bind_attribute(py_getslot(method, 0), self)) return false;
    *method = *py_retval();
    return true;
}

// _kipferl_special(object, name): what the engine would call for a special method, or None. For
// functions written in Python that are native ones in CPython.
static bool k_find_special(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    PY_CHECK_ARG_TYPE(1, tp_str);
    py_Ref found = py_tpfindname(argv->type, py_namev(py_tosv(&argv[1])));
    if(found == NULL || py_isnone(found)) {
        py_newnone(py_retval());
        return true;
    }
    if(!k_is_plain_method(found)) return k_bind_attribute(found, argv);
    py_newboundmethod(py_retval(), argv, found);
    return true;
}

/************ the methods of a class ************/

static bool k_user_getattribute(py_Ref self, py_Name name) {
    py_StackRef object = pk_current_vm->stack.sp;
    py_push(self);
    py_TValue argument = *py_name2ref(name);
    bool ok = k_call_special(object, __getattribute__, 1, &argument);
    if(!ok && py_tpfindname(object->type, __getattr__) && py_matchexc(tp_AttributeError)) {
        py_clearexc(NULL);
        ok = k_call_special(object, __getattr__, 1, &argument);
    }
    pk_current_vm->stack.sp = object;
    return ok;
}

// `object.method()` must ask `__getattribute__` for the method
static bool k_no_unbound_method(py_Ref self, py_Name name) {
    (void)self;
    (void)name;
    return false;
}

static bool k_user_setattribute(py_Ref self, py_Name name, py_Ref value) {
    py_TValue argv[] = {*py_name2ref(name), *value};
    return k_call_special(self, __setattr__, 2, argv);
}

static bool k_user_delattribute(py_Ref self, py_Name name) {
    py_TValue argument = *py_name2ref(name);
    return k_call_special(self, __delattr__, 1, &argument);
}

/************ the methods of object and type ************/

static bool k_attribute_arguments(int argc, py_Ref argv, int count, py_Name* name) {
    if(argc != count + 1) {
        return TypeError("expected %d argument%s, got %d", count, count == 1 ? "" : "s", argc - 1);
    }
    if(!py_isstr(&argv[1])) {
        return TypeError("attribute name must be string, not '%t'", argv[1].type);
    }
    *name = py_namev(py_tosv(&argv[1]));
    return true;
}

// object.__setattr__() must not get around the checks of a type
static bool k_not_a_type(py_Ref self, const char* method) {
    if(self->type != tp_type) return true;
    return TypeError("can't apply this %s to type object", method);
}

static bool object__getattribute__(int argc, py_Ref argv) {
    py_Name name;
    if(!k_attribute_arguments(argc, argv, 1, &name)) return false;
    switch(k_find_attribute(argv, pk_typeinfo(argv->type), name)) {
        case K_ATTRIBUTE_FOUND: return true;
        case K_ATTRIBUTE_MISSING: return AttributeError(argv, name);
        default: return false;
    }
}

static bool type__setattr__(int argc, py_Ref argv) {
    py_Name name;
    if(argc != 3) return TypeError(" expected 2 arguments, got %d", argc - 1);  // as in CPython
    if(!k_attribute_arguments(argc, argv, 2, &name)) return false;
    if(!k_store_attribute(argv, pk_typeinfo(argv->type), name, &argv[2])) return false;
    py_newnone(py_retval());
    return true;
}

static bool object__setattr__(int argc, py_Ref argv) {
    return k_not_a_type(argv, "__setattr__") && type__setattr__(argc, argv);
}

static bool type__delattr__(int argc, py_Ref argv) {
    py_Name name;
    if(!k_attribute_arguments(argc, argv, 1, &name)) return false;
    if(!k_delete_attribute(argv, pk_typeinfo(argv->type), name)) return false;
    py_newnone(py_retval());
    return true;
}

static bool object__delattr__(int argc, py_Ref argv) {
    return k_not_a_type(argv, "__delattr__") && type__delattr__(argc, argv);
}

/************ __class__ ************/

// Whether the class of `self` decides what its `__class__` is, as a proxy does
static bool k_can_claim_class(py_Ref self) {
    if(self->type <= tp_KeyError) return false;
    return pk_typeinfo(self->type)->getattribute || py_tpfindname(self->type, __class__);
}

// Find the class that `self` names if that is not its type, for isinstance()
static bool k_claimed_class(py_Ref self, py_Type* claimed) {
    if(!k_can_claim_class(self)) return true;
    if(!py_getattr(self, __class__)) {
        if(!py_matchexc(tp_AttributeError)) return false;
        py_clearexc(NULL);
        return true;
    }
    if(py_istype(py_retval(), tp_type) && py_totype(py_retval()) != self->type) {
        *claimed = py_totype(py_retval());
    }
    return true;
}

/************ which methods a type has ************/

static bool k_is_overridden(py_TypeInfo* ti, py_Name name, py_CFunction original) {
    py_Ref method = pk_tpfindname(ti, name);
    return method && !(method->type == tp_nativefunc && method->_cfunc == original);
}

static void k_find_attribute_methods(py_TypeInfo* ti) {
    bool get = k_is_overridden(ti, __getattribute__, object__getattribute__);
    bool set = k_is_overridden(ti, __setattr__, object__setattr__);
    bool delete = k_is_overridden(ti, __delattr__, object__delattr__);
    ti->getattribute = get ? k_user_getattribute : NULL;
    ti->getunboundmethod = get ? k_no_unbound_method : NULL;
    ti->setattribute = set ? k_user_setattribute : NULL;
    ti->delattribute = delete ? k_user_delattribute : NULL;
    bool has_set = pk_tpfindname(ti, __set__) || pk_tpfindname(ti, __delete__);
    ti->descriptor = (pk_tpfindname(ti, __get__) ? K_HAS_GET : 0) | (has_set ? K_HAS_SET : 0);
}

// The same for a new class that defines none of them. A built-in base has no such methods.
static void k_inherit_attribute_methods(py_TypeInfo* ti) {
    if(ti->base_ti->qualname == NULL) return;
    ti->getattribute = ti->base_ti->getattribute;
    ti->setattribute = ti->base_ti->setattribute;
    ti->delattribute = ti->base_ti->delattribute;
    ti->getunboundmethod = ti->base_ti->getunboundmethod;
    ti->descriptor = ti->base_ti->descriptor;
}

static bool k_is_attribute_method(py_Name name) {
    return name == __getattribute__ || name == __setattr__ || name == __delattr__ ||
           name == __get__ || name == __set__ || name == __delete__;
}

// A class got or lost the attribute `name`, which its subclasses inherit
static void k_class_changed(py_TypeInfo* changed, py_Name name) {
    if(!k_is_attribute_method(name)) return;
    for(int i = changed->index; i < pk_current_vm->types.length; i++) {
        py_TypeInfo* ti = pk_typeinfo((py_Type)i);
        // the slots of types that are not loaded yet are empty
        if(ti && ti->qualname && py_issubclass(ti->index, changed->index)) k_find_attribute_methods(ti);
    }
}

/************ __get__ of the built-in descriptors ************/

static bool k_get_arguments(int argc, py_Ref argv) {
    if(argc != 2 && argc != 3) {
        return TypeError("expected at least 1 argument, got %d", argc - 1);
    }
    if(py_isnone(&argv[1]) && (argc == 2 || py_isnone(&argv[2]))) {
        return TypeError("__get__(None, None) is invalid");
    }
    return true;
}

static bool function__get__(int argc, py_Ref argv) {
    if(!k_get_arguments(argc, argv)) return false;
    if(py_isnone(&argv[1])) *py_retval() = argv[0];
    else py_newboundmethod(py_retval(), &argv[1], &argv[0]);
    return true;
}

static bool staticmethod__get__(int argc, py_Ref argv) {
    if(!k_get_arguments(argc, argv)) return false;
    *py_retval() = *py_getslot(argv, 0);
    return true;
}

static bool classmethod__get__(int argc, py_Ref argv) {
    if(!k_get_arguments(argc, argv)) return false;
    bool has_owner = argc == 3 && !py_isnone(&argv[2]);
    py_Ref owner = has_owner ? &argv[2] : py_tpobject(argv[1].type);
    if(!py_istype(owner, tp_type)) {
        py_newboundmethod(py_retval(), owner, py_getslot(argv, 0));
        return true;
    }
    return k_bind_held(py_getslot(argv, 0), owner);
}

static bool property__get__(int argc, py_Ref argv) {
    if(!k_get_arguments(argc, argv)) return false;
    if(py_isnone(&argv[1])) {
        *py_retval() = argv[0];
        return true;
    }
    return k_call_property(argv, K_GETTER, k_property_name(argv), 1, &argv[1]);
}

static bool property__set__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(3);
    if(!k_call_property(argv, K_SETTER, k_property_name(argv), 2, &argv[1])) return false;
    py_newnone(py_retval());
    return true;
}

static bool property__delete__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!k_call_property(argv, K_DELETER, k_property_name(argv), 1, &argv[1])) return false;
    py_newnone(py_retval());
    return true;
}

static void k_attributes_register(void) {
    pk_current_vm->tp_method_object =
        pk_newtype("method object", tp_object, NULL, NULL, false, true);
    py_bindmethod(tp_object, "__getattribute__", object__getattribute__);
    py_bindmethod(tp_object, "__setattr__", object__setattr__);
    py_bindmethod(tp_object, "__delattr__", object__delattr__);
    py_bindmethod(tp_type, "__setattr__", type__setattr__);
    py_bindmethod(tp_type, "__delattr__", type__delattr__);
    py_bindmethod(tp_function, "__get__", function__get__);
    py_bindmethod(tp_staticmethod, "__get__", staticmethod__get__);
    py_bindmethod(tp_classmethod, "__get__", classmethod__get__);
    py_bindmethod(tp_property, "__get__", property__get__);
    py_bindmethod(tp_property, "__set__", property__set__);
    py_bindmethod(tp_property, "__delete__", property__delete__);
}
