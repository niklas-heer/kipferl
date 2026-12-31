// What the bytecode of Kipferl's compiler needs from the virtual machine: closures, class
// definitions, calls with unpacked arguments, f-string fields and pattern matching.
// vendor/pocketpy.c includes this file before its interpreter loop.
//
// The garbage collector only runs at a call. Values that live across a call into Python code are
// therefore kept on the value stack or in an object that is.

/************ cells and functions ************/

static py_Ref k_cell_value(py_Ref cell) {
    assert(cell->type == tp_cell);
    return PyObject__slots(cell->_obj);
}

static void k_new_cell(py_OutRef out, const py_TValue* value) {
    py_TValue cell;
    py_newobject(&cell, tp_cell, 1, 0);
    *k_cell_value(&cell) = *value;
    *out = cell;
}

// The function that a frame runs, or NULL for the code of a module and of exec()
static Function* k_frame_function(py_Frame* frame) {
    if(frame->is_locals_special && !frame->is_class) return NULL;
    return py_touserdata(frame->p0);
}

// Find a captured variable by name.
static py_Ref k_find_cell(Function* fn, py_Name name) {
    if(fn == NULL || fn->cells == NULL) return NULL;
    for(int i = 0; i < fn->decl->freenames.length; i++) {
        if(c11__getitem(py_Name, &fn->decl->freenames, i) == name) return &fn->cells[i];
    }
    return NULL;
}

static py_TValue* k_function_extra(Function* fn) {
    if(fn->extra == NULL) {
        fn->extra = PK_MALLOC(sizeof(py_TValue) * KFN__COUNT);
        for(int i = 0; i < KFN__COUNT; i++)
            py_newnil(&fn->extra[i]);
    }
    return fn->extra;
}

// [evaluated defaults..., annotations, cells...] -> [function]
static void k_load_function(VM* self, py_Frame* frame, FuncDecl* decl) {
    py_TValue function;
    Function* fn = py_newobject(&function, tp_function, -1, sizeof(Function));
    Function__ctor(fn, decl, frame->module, frame->globals);
    py_StackRef sp = self->stack.sp;
    int cells = decl->freenames.length;
    if(cells) {
        fn->cells = PK_MALLOC(sizeof(py_TValue) * (size_t)cells);
        if(decl->class_cell) k_new_cell(&fn->cells[--cells], py_NIL());
        sp -= cells;
        if(cells) memcpy(fn->cells, sp, sizeof(py_TValue) * (size_t)cells);
    }
    if(decl->has_annotations) k_function_extra(fn)[KFN_ANNOTATIONS] = *--sp;
    if(decl->n_evaluated) {
        sp -= decl->n_evaluated;
        const py_TValue* value = sp;
        py_Ref all = py_newtuple(&fn->defaults, decl->kwargs.length);
        for(int i = 0; i < decl->kwargs.length; i++) {
            const FuncDeclKwArg* kw = c11__at(FuncDeclKwArg, &decl->kwargs, i);
            all[i] = kw->evaluated ? *value++ : kw->value;
        }
    }
    *sp++ = function;
    self->stack.sp = sp;
}

static py_TValue* k_default(Function* fn, int i) {
    if(!py_isnil(&fn->defaults)) return py_tuple_data((py_Ref)&fn->defaults) + i;
    return &c11__at(FuncDeclKwArg, &fn->decl->kwargs, i)->value;
}

static bool k_free_variable_error(Function* fn, int index) {
    py_Name name = c11__getitem(py_Name, &fn->decl->freenames, index);
    py_exception(tp_NameError,
                 "cannot access free variable '%n' where it is not associated with a value in "
                 "enclosing scope",
                 name);
    k_note_name(name);
    return false;
}

static void k_reverse(py_TValue* values, int count) {
    for(int i = 0; i < count / 2; i++) {
        py_TValue tmp = values[i];
        values[i] = values[count - 1 - i];
        values[count - 1 - i] = tmp;
    }
}

/************ class definitions ************/

typedef struct KClassBody {
    py_Ref cls;
    py_Name failed;
    bool has_attribute_methods;  // see attribute.c
} KClassBody;

// The functions of a class body remember their class.
static void k_adopt(py_Ref value, PyObject* cls) {
    switch(value->type) {
        case tp_function: {
            Function* fn = py_touserdata(value);
            if(fn->clazz == NULL && fn->cfunc == NULL) fn->clazz = cls;
            break;
        }
        case tp_staticmethod:
        case tp_classmethod: k_adopt(py_getslot(value, 0), cls); break;
        case tp_property:
            for(int i = K_GETTER; i <= K_DELETER; i++)
                k_adopt(py_getslot(value, i), cls);
            break;
        default: break;
    }
}

static bool k_class_entry(py_Ref key, py_Ref value, void* ctx) {
    KClassBody* body = ctx;
    if(!py_isstr(key)) return true;
    py_Name name = py_namev(py_tosv(key));
    py_TypeInfo* ti = py_touserdata(body->cls);
    if(k_is_attribute_method(name)) body->has_attribute_methods = true;
    if(k_name_is(name, "__annotations__")) {
        ti->annotations = *value;
        return true;
    }
    if(k_name_is(name, "__qualname__")) {
        if(!py_isstr(value)) return TypeError("type __qualname__ must be a str, not %t", value->type);
        ti->qualname = py_namev(py_tosv(value));
        return true;
    }
    // Only a module that the class names itself is stored, or one that hides the name of a base
    if(k_name_is(name, "__module__") && py_isstr(value) &&
       c11__sveq(py_tosv(value), k_module_of_type(ti)) && !py_tpfindname(ti->index, name)) {
        return true;
    }
    py_TValue wrapped;
    if(k_wrap_builtin_function(value, &wrapped)) {
        py_setdict(body->cls, name, &wrapped);
        return true;
    }
    k_adopt(value, body->cls->_obj);
    if(value->type == tp_function &&
       (k_name_is(name, "__init_subclass__") || k_name_is(name, "__class_getitem__"))) {
        py_newobject(&wrapped, tp_classmethod, 1, 0);
        py_setslot(&wrapped, 0, value);
        py_setdict(body->cls, name, &wrapped);
        return true;
    }
    py_setdict(body->cls, name, value);
    return true;
}

// Say in a note of the exception which attribute its `__set_name__` was for
static void k_note_set_name(py_Type type, c11_sv attribute, py_TypeInfo* owner) {
    py_Ref exception = &pk_current_vm->unhandled_exc;
    py_Name name = py_name("__notes__");
    if(py_getdict(exception, name) == NULL) {
        py_TValue list;
        py_newlist(&list);
        py_setdict(exception, name, &list);
    }
    py_Ref notes = py_getdict(exception, name);
    if(notes->type != tp_list) return;
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    pk_sprintf(&buf, "Error calling __set_name__ on '%t' instance %q in '%n'", type, attribute,
               owner->name);
    c11_sbuf__py_submit(&buf, py_list_emplace(notes));
}

static bool k_set_name_entry(py_Ref key, py_Ref value, void* ctx) {
    KClassBody* body = ctx;
    if(!py_isstr(key)) return true;
    py_Ref hook = py_tpfindmagic(value->type, py_name("__set_name__"));
    if(hook == NULL) return true;
    py_TypeInfo* ti = py_touserdata(body->cls);
    py_push(hook);
    py_push(value);
    py_push(body->cls);
    py_push(key);
    if(py_vectorcall(2, 0)) return true;
    k_note_set_name(value->type, py_tosv(key), ti);
    return false;
}

#define K_STACK_ARGUMENTS 256  // longer argument lists stay in their list object

static bool k_call_long(VM* self, py_StackRef p);

// Call super(cls, cls).__init_subclass__(**keywords).
static bool k_init_subclass(VM* self, py_Ref cls, py_Ref keywords) {
    py_TypeInfo* ti = py_touserdata(cls);
    py_Ref hook = pk_tpfindname(ti->base_ti, py_name("__init_subclass__"));
    int count = py_isnone(keywords) ? 0 : py_dict_len(keywords);
    if(hook == NULL) {
        if(count == 0) return true;
        return TypeError("%t.__init_subclass__() takes no keyword arguments", ti->index);
    }
    py_StackRef call = self->stack.sp;
    if(hook->type == tp_classmethod && k_is_plain_method(py_getslot(hook, 0))) {
        py_push(py_getslot(hook, 0));
        py_push(cls);
    } else {
        // super(cls, cls) gives anything else as an attribute of the class
        if(!k_new_super(ti->index, cls)) return false;
        py_push(py_retval());
        if(!py_getattr(call, py_name("__init_subclass__"))) return false;
        *call = *py_retval();
        py_pushnil();
    }
    if(count * 2 > K_STACK_ARGUMENTS) {
        py_newlist(self->stack.sp++);
        py_push(keywords);
        return k_call_long(self, call);
    }
    if(count) {
        py_TValue* end = self->stack.sp;
        if(!py_dict_apply(keywords, unpack_dict_to_buffer, &end)) return false;
        self->stack.sp = end;
    }
    return py_vectorcall(0, (uint16_t)count);
}

// Types have 16-bit numbers and stay until the end. The last ones are for the modules of the
// runtime, which cannot report an error while they create their classes.
#define K_MAX_TYPES 65000
#define K_TYPE_RESERVE 1000
#define K_MODULE_TYPES 500

static int k_module_imports;  // modules of the runtime that are being created right now

static bool k_check_type_room(int reserve) {
    if(k_module_imports) return true;
    int most = K_MAX_TYPES - reserve;
    if(pk_current_vm->types.length < most) return true;
    return RuntimeError("too many classes: a program can create about %d", most);
}

// `metaclass=type` changes nothing, every other metaclass is an error.
static bool k_check_metaclass(py_Name name, py_Ref keywords) {
    if(py_isnone(keywords)) return true;
    int found = py_dict_getitem_by_str(keywords, "metaclass");
    if(found <= 0) return found == 0;
    py_Ref meta = py_retval();
    if(meta->type != tp_type) {
        return TypeError("Kipferl does not support metaclasses yet ('%n' uses a '%t' object)",
                         name,
                         meta->type);
    }
    if(py_totype(meta) != tp_type) {
        return TypeError("Kipferl does not support metaclasses yet ('%n' uses '%t')",
                         name,
                         py_totype(meta));
    }
    return py_dict_delitem_by_str(keywords, "metaclass") >= 0;
}

// Classes such as typing.Generic only inform type checkers: a class works the same without them.
static bool k_is_typing_marker(py_Type type) {
    return py_getdict(py_tpobject(type), py_name("_kipferl_typing_marker")) != NULL;
}

// Whether both classes derive from one class that knows how to combine its subclasses (TypedDict).
static bool k_combines(py_Type base, py_Type other) {
    for(py_TypeInfo* ti = pk_typeinfo(base); ti != NULL; ti = ti->base_ti) {
        if(py_getdict(&ti->self, py_name("_kipferl_combine_bases")) == NULL) continue;
        return py_issubclass(other, ti->index);
    }
    return false;
}

// A class has one base. Further bases are allowed only where leaving them out changes nothing,
// all others are an error. pocketpy/kipferl/README.md lists the rules; `kipferl check` has the
// same list.
static bool k_choose_base(py_Name name, py_Ref bases, py_Type* out) {
    int count = py_tuple_len(bases);
    for(int i = 0; i < count; i++) {
        if(!py_checktype(py_tuple_getitem(bases, i), tp_type)) return false;
    }
    *out = count ? py_totype(py_tuple_getitem(bases, 0)) : tp_object;
    if(count < 2) return true;
    for(int i = 0; i < count; i++) {
        py_Type base = py_totype(py_tuple_getitem(bases, i));
        for(int j = 0; j < i; j++) {
            py_Type before = py_totype(py_tuple_getitem(bases, j));
            if(before == base) return TypeError("duplicate base class %t", base);
            if(!py_issubclass(base, before)) continue;
            return TypeError("Cannot create a consistent method resolution\n"
                             "order (MRO) for bases %t, %t",
                             before,
                             base);
        }
    }
    // the first base that is more than a marker
    for(int i = 0; i < count; i++) {
        py_Type base = py_totype(py_tuple_getitem(bases, i));
        if(base == tp_object || k_is_typing_marker(base)) continue;
        *out = base;
        break;
    }
    if(pk_typeinfo(*out)->is_final) return true;  // the caller reports it
    for(int i = 0; i < count; i++) {
        py_Type base = py_totype(py_tuple_getitem(bases, i));
        if(py_issubclass(*out, base) || k_is_typing_marker(base)) continue;
        if(k_combines(*out, base)) continue;
        return TypeError(
            "Kipferl does not support classes with several bases yet ('%n' has '%t' and '%t')",
            name,
            *out,
            base);
    }
    return true;
}

// Make a class from its namespace: [body, bases, keywords or None, namespace] -> [class]
static bool k_create_class(VM* self, py_StackRef p, py_Name name, py_Type base, py_Ref module) {
    py_TypeInfo* base_ti = pk_typeinfo(base);
    py_Frame* frame = self->top_frame;
    py_Type type = pk_newtypewithmode(name,
                                      base,
                                      module,
                                      NULL,
                                      base_ti->is_python,
                                      false,
                                      frame ? frame->co->src->mode : EXEC_MODE);
    py_push(py_tpobject(type));  // p[4]
    py_TypeInfo* ti = pk_typeinfo(type);
    ti->qualname = name;
    KClassBody ctx = {.cls = &p[4]};
    if(!py_dict_apply(&p[3], k_class_entry, &ctx)) return false;
    if(ti->base != tp_object && ti->base_ti->on_end_subclass) ti->base_ti->on_end_subclass(ti);
    if(p->type == tp_function) {
        Function* body = py_touserdata(p);
        if(body->decl->class_cell) {
            *k_cell_value(&body->cells[body->decl->freenames.length - 1]) = p[4];
        }
    }
    if(ctx.has_attribute_methods) k_find_attribute_methods(ti);
    else k_inherit_attribute_methods(ti);
    if(!py_dict_apply(&p[3], k_set_name_entry, &ctx)) return false;
    if(py_tuple_len(&p[1]) > 1) {
        py_Ref combine = pk_tpfindname(base_ti, py_name("_kipferl_combine_bases"));
        if(combine != NULL) {
            py_push(combine);
            py_pushnil();
            py_push(&p[4]);
            py_push(&p[1]);
            if(!py_vectorcall(2, 0)) return false;
        }
    }
    if(!k_init_subclass(self, &p[4], &p[2])) return false;
    p[0] = p[4];
    self->stack.sp = p + 1;
    return true;
}

// Choose the base of a class and check that the class can be made
static bool k_check_class(py_Name name, py_StackRef p, py_Type* base) {
    if(!k_choose_base(name, &p[1], base)) return false;
    if(pk_typeinfo(*base)->is_final) {
        return TypeError("type '%t' is not an acceptable base type", *base);
    }
    return k_check_metaclass(name, &p[2]) && k_check_type_room(K_TYPE_RESERVE);
}

// A class statement: [body, bases, keywords or None] -> [class]
static bool k_build_class(VM* self, py_Frame* frame) {
    py_StackRef p = self->stack.sp - 3;
    Function* body = py_touserdata(p);
    py_Name name = py_name(body->decl->code.name->data);
    py_Type base;
    if(!k_check_class(name, p, &base)) return false;

    // run the body with a dict for its names: [body, bases, keywords, namespace, body]
    py_newdict(self->stack.sp++);
    py_push(&p[0]);
    py_Frame* inner =
        Frame__new(&body->decl->code, &p[4], body->module, &body->globals, &p[3], true);
    inner->is_class = true;
    py_ModuleInfo* mi = py_touserdata(frame->module);
    py_TValue text;
    py_newstrv(&text, c11_string__sv(mi->path));
    if(!py_dict_setitem_by_str(&p[3], "__module__", &text)) return false;
    py_newstr(&text, body->decl->qualname);
    if(!py_dict_setitem_by_str(&p[3], "__qualname__", &text)) return false;
    VM__push_frame(self, inner);
    if(VM__run_top_frame(self) == RES_ERROR) return false;
    return k_create_class(self, p, name, base, frame->module);
}

static bool k_copy_entry(py_Ref key, py_Ref value, void* ctx) {
    return py_dict_setitem(ctx, key, value);
}

// type(object), or type(name, bases, names, **keywords), which makes a class.
// [type, NULL, args..., kwargs...] -> [], the result is the return value
static bool k_call_type_of(VM* self, py_StackRef p, int argc, int kwargc) {
    py_Ref args = &p[2];
    if(argc == 1 && kwargc == 0) {
        *py_retval() = *py_tpobject(k_type_of(args));
        self->stack.sp = p;
        return true;
    }
    if(argc != 3) return TypeError("type() takes 1 or 3 arguments");
    static const struct {
        py_Type type;
        const char* name;
    } expected[] = {{tp_str, "str"}, {tp_tuple, "tuple"}, {tp_dict, "dict"}};
    for(int i = 0; i < 3; i++) {
        if(py_isinstance(&args[i], expected[i].type)) continue;
        return TypeError("type.__new__() argument %d must be %s, not %t",
                         i + 1,
                         expected[i].name,
                         args[i].type);
    }
    if(k_has_nul(&args[0])) {
        return ValueError("type name must not contain null characters");
    }
    py_StackRef call = self->stack.sp;
    py_pushnone();
    py_push(&args[1]);
    py_pushnone();
    if(kwargc) py_newdict(&call[2]);
    for(int i = 0; i < kwargc; i++) {
        py_Name keyword = (py_Name)py_toint(&args[3 + i * 2]);
        if(!py_dict_setitem(&call[2], py_name2ref(keyword), &args[4 + i * 2])) return false;
    }
    py_newdict(py_pushtmp());
    if(!py_dict_apply(&args[2], k_copy_entry, &call[3])) return false;
    py_Name name = py_namev(py_tosv(&args[0]));
    py_Type base;
    if(!k_check_class(name, call, &base)) return false;
    py_Ref module = self->top_frame ? self->top_frame->module : self->main;
    if(!k_create_class(self, call, name, base, module)) return false;
    *py_retval() = call[0];
    self->stack.sp = p;
    return true;
}

// `name: annotation` in a class body or a module; [annotation] -> []
static bool k_store_annotation(VM* self, py_Frame* frame, py_Name name) {
    py_Name key = py_name("__annotations__");
    py_TValue annotations;
    bool in_dict = frame->is_locals_special && frame->locals->type == tp_dict;
    int found = in_dict ? py_dict_getitem(frame->locals, py_name2ref(key))
                        : Frame__getglobal(frame, key);
    if(found == -1) return false;
    if(found == 1) {
        annotations = self->last_retval;
    } else {
        py_newdict(&annotations);
        bool ok = in_dict ? py_dict_setitem(frame->locals, py_name2ref(key), &annotations)
                          : Frame__setglobal(frame, key, &annotations);
        if(!ok) return false;
    }
    if(annotations.type != tp_dict) return TypeError("__annotations__ must be a dict");
    if(!py_dict_setitem(&annotations, py_name2ref(name), self->stack.sp - 1)) return false;
    self->stack.sp--;
    return true;
}

/************ methods ************/

// Is `name` in the names of the object itself, or in those of a class and its bases?
static inline bool k_has_attribute(py_Ref object, py_Name name) {
    if(!object->is_ptr || object->_obj->slots != -1) return false;
    if(object->type == tp_type) return pk_tpfindname(py_touserdata(object), name) != NULL;
    return NameDict__try_get(PyObject__dict(object->_obj), name) != NULL;
}

// Find `object.name` for a call: [object] -> [callable, receiver or nil]
static bool k_push_attribute(py_Name name) {
    if(!k_has_attribute(py_peek(-1), name) && py_pushmethod(name)) return true;
    if(!py_getattr(py_peek(-1), name)) return false;
    *py_peek(-1) = *py_retval();
    py_pushnil();
    return true;
}

/************ calling objects that are not functions ************/

// Bind a method found on the type of `self`: [?, ?] -> [method, self]
static void k_bind_special(py_Ref method, py_Ref self, py_StackRef out) {
    out[1] = *self;
    out[0] = *method;
}

// Find the special method of the object at the top: [object] -> [method, receiver or NULL].
// Gives -1 for an error and 0 if there is no such method.
static int k_push_special(py_Name name) {
    py_StackRef self = py_peek(-1);
    py_Ref method = py_tpfindmagic(self->type, name);
    if(method == NULL) return 0;
    py_TValue object = *self;
    k_bind_special(method, &object, self);
    pk_current_vm->stack.sp++;
    if(self->type != pk_current_vm->tp_method_object) return 1;
    if(!k_bind_method_object(self, &self[1])) return -1;
    py_newnil(&self[1]);
    return 1;
}

// [object, NULL] -> [object.__call__, receiver or NULL]
static bool k_load_call(py_StackRef p) {
    py_Ref method = py_tpfindmagic(p->type, __call__);
    if(method == NULL) return TypeError("'%t' object is not callable", p->type);
    py_TValue object = *p;
    k_bind_special(method, &object, p);
    return true;
}

// Replace bound methods and objects with `__call__` by the function or type behind them.
// [callable, NULL or self, args...] -> [function, NULL or self, args...] or [type, NULL, args...]
static bool k_resolve_callable(VM* self, py_StackRef p, uint16_t* argc) {
    for(int depth = 0;; depth++) {
        if(p->type == tp_function || p->type == tp_nativefunc) return true;
        if(p->type == self->tp_method_object) {
            // its first argument is the object that it belongs to
            bool has_receiver = !py_isnil(&p[1]);
            if(!k_bind_method_object(p, has_receiver ? &p[1] : &p[2])) return false;
            if(!has_receiver) {
                memmove(&p[2], &p[3], (char*)self->stack.sp - (char*)&p[3]);
                self->stack.sp--;
                (*argc)--;
            }
            py_newnil(&p[1]);
            continue;
        }
        if(!py_isnil(&p[1])) {
            // only functions take a receiver, for everything else it is the first argument
            if(*argc == UINT16_MAX) return TypeError("too many arguments in a call");
            memmove(&p[2], &p[1], (char*)self->stack.sp - (char*)&p[1]);
            self->stack.sp++;
            (*argc)++;
            py_newnil(&p[1]);
        }
        if(p->type == tp_type) return true;
        if(depth >= self->max_recursion_depth) {
            return k_recursion_error(self, " while calling a Python object");
        }
        if(p->type == tp_boundmethod) {
            py_TValue* slots = PyObject__slots(p->_obj);
            p[0] = slots[1];
            p[1] = slots[0];
        } else if(p->type == tp_staticmethod) {
            p[0] = *py_getslot(p, 0);
        } else if(!k_load_call(p)) {
            return false;
        }
    }
}

// The `__new__` of a class, which is an ordinary attribute: only `out` may be behind the stack
static bool k_load_new(py_Ref cls, py_Ref method, py_TValue* out) {
    if(method->type == tp_staticmethod) {
        *out = *py_getslot(method, 0);
    } else if(k_is_plain_method(method)) {
        *out = *method;
    } else {
        if(!py_getattr(cls, __new__)) return false;
        *out = *py_retval();
    }
    return true;
}

// Create an object: `__new__(cls, ...)`, then `__init__(self, ...)`.
// [type, NULL, args..., kwargs...] -> [], the result is the return value
static bool k_call_type(VM* self, py_StackRef p, uint16_t argc, uint16_t kwargc) {
    py_Type type = py_totype(p);
    if(type == tp_type) return k_call_type_of(self, p, argc, kwargc);
    py_Ref method = py_tpfindmagic(type, __new__);
    bool is_plain = method->type == tp_nativefunc && method->_cfunc == pk__object_new;
    size_t size = (char*)self->stack.sp - (char*)&p[2];
    if(is_plain) {
        // object.__new__() takes no arguments but the class
        if(!py_callcfunc(pk__object_new, 1, p)) return false;
    } else {
        py_StackRef call = self->stack.sp;
        if(!k_load_new(p, method, call)) return false;
        call[1] = *p;
        memcpy(&call[2], &p[2], size);
        self->stack.sp = (py_StackRef)((char*)&call[2] + size);
        if(VM__vectorcall(self, argc, kwargc, false) == RES_ERROR) return false;
    }
    method = py_tpfindmagic(type, __init__);
    if(method == NULL) {
        if(is_plain && (argc || kwargc)) return TypeError("%t() takes no arguments", type);
    } else if(py_isinstance(py_retval(), type)) {
        // [object, __init__, self, args..., kwargs...]: `__init__` may assign to its `self`
        memmove(&p[3], &p[2], size);
        self->stack.sp++;
        p[0] = self->last_retval;
        k_bind_special(method, &p[0], &p[1]);
        if(VM__vectorcall(self, argc, kwargc, false) == RES_ERROR) return false;
        if(!py_isnone(py_retval())) {
            return TypeError("__init__() should return None, not '%t'", py_retval()->type);
        }
        self->last_retval = p[0];
    }
    self->stack.sp = p;
    return true;
}

/************ calls with unpacked arguments ************/

static bool k_append_keyword(py_Ref key, py_Ref value, void* ctx) {
    if(!py_isstr(key)) return TypeError("keywords must be strings");
    py_TValue name;
    py_newint(&name, (py_i64)(uintptr_t)py_namev(py_tosv(key)));
    py_list_append(ctx, &name);
    py_list_append(ctx, value);
    return true;
}

// Call `callable` (with its receiver) with a copy of [list, dict]
static bool k_call_long_copy(VM* self, const py_TValue callable[2], py_Ref arguments) {
    py_StackRef p = self->stack.sp;
    p[0] = callable[0];
    p[1] = callable[1];
    self->stack.sp += 2;
    if(!py_tpcall(tp_list, 1, arguments)) return false;
    py_push(py_retval());
    py_push(&arguments[1]);
    return k_call_long(self, p);
}

// Call with an argument list of any length: native code reads the arguments from the list.
// [callable, NULL or self, list, dict] -> [], the result is the return value
static bool k_call_long(VM* self, py_StackRef p) {
    py_Ref list = &p[2];
    int keywords = py_dict_len(&p[3]);
    for(int depth = 0;; depth++) {
        if(!py_isnil(&p[1])) {
            // the receiver of a method call
            py_list_insert(list, 0, &p[1]);
            py_newnil(&p[1]);
        }
        switch(p->type) {
            case tp_boundmethod: {
                py_TValue* slots = PyObject__slots(p->_obj);
                p[0] = slots[1];
                p[1] = slots[0];
                continue;
            }
            case tp_staticmethod: p[0] = *py_getslot(p, 0); continue;
            case tp_nativefunc: {
                int count = py_list_len(list);
                if(keywords) {
                    if(!py_dict_apply(&p[3], k_append_keyword, list)) return false;
                    for(int i = 0; i < K_NATIVE_ARGUMENTS; i++) py_list_append(list, py_None());
                    py_Ref argv = py_list_data(list);
                    count = k_native_keywords(p->_cfunc, argv, argv + count, keywords);
                    if(count < 0) return false;
                }
                if(!pk__check_receiver(p->extra, count, py_list_data(list))) return false;
                if(!py_callcfunc(p->_cfunc, count, py_list_data(list))) return false;
                self->stack.sp = p;
                return true;
            }
            case tp_function: {
                Function* fn = py_touserdata(p);
                const CodeObject* co = &fn->decl->code;
                int count = py_list_len(list);
                if(!py_dict_apply(&p[3], k_append_keyword, list)) return false;
                py_Ref argv = py_list_data(list);
                if(!prepare_py_call(self->vectorcall_buffer, argv, argv + count, keywords, fn)) {
                    return false;
                }
                // [function, locals...]
                memcpy(&p[1], self->vectorcall_buffer, (size_t)co->nlocals * sizeof(py_TValue));
                self->stack.sp = &p[1] + co->nlocals;
                if(fn->cfunc) {
                    if(!pk__check_receiver(fn->receiver, co->nlocals, &p[1])) return false;
                    if(!py_callcfunc(fn->cfunc, co->nlocals, &p[1])) return false;
                    self->stack.sp = p;
                    return true;
                }
                py_Frame* frame = Frame__new(co, p, fn->module, &fn->globals, &p[1], false);
                if(fn->decl->type == FuncType_GENERATOR) {
                    pk_newgenerator(py_retval(), frame, p, self->stack.sp);
                    self->stack.sp = p;
                    return true;
                }
                VM__push_frame(self, frame);
                return VM__run_top_frame(self) != RES_ERROR;
            }
            case tp_type: {
                // as in k_call_type, but every call gets its own copy of the list
                py_Type type = py_totype(p);
                py_Ref method = py_tpfindmagic(type, __new__);
                bool is_plain = method->type == tp_nativefunc && method->_cfunc == pk__object_new;
                if(is_plain) {
                    if(!py_callcfunc(pk__object_new, 1, p)) return false;
                } else {
                    py_TValue call[2] = {*p, *p};
                    if(!k_load_new(p, method, call)) return false;
                    if(!k_call_long_copy(self, call, list)) return false;
                }
                method = py_tpfindmagic(type, __init__);
                if(method == NULL) {
                    if(is_plain) return TypeError("%t() takes no arguments", type);
                } else if(py_isinstance(py_retval(), type)) {
                    py_push(py_retval());
                    py_TValue call[2];
                    k_bind_special(method, py_peek(-1), call);
                    if(!k_call_long_copy(self, call, list)) return false;
                    if(!py_isnone(py_retval())) {
                        return TypeError("__init__() should return None, not '%t'",
                                         py_retval()->type);
                    }
                    self->last_retval = *py_peek(-1);
                }
                self->stack.sp = p;
                return true;
            }
            default: {
                if(depth >= self->max_recursion_depth) {
                    return k_recursion_error(self, " while calling a Python object");
                }
                if(p->type == self->tp_method_object) {
                    if(!k_bind_method_object(p, py_list_getitem(list, 0))) return false;
                    py_list_delitem(list, 0);
                } else if(!k_load_call(p)) {
                    return false;
                }
                continue;
            }
        }
    }
}

static bool k_list_extend(VM* self, py_Ref callable);

// Replace the iterable at sp[-2] with a new list of its items.
static bool k_unpack_star(VM* self) {
    py_StackRef sp = self->stack.sp;
    py_newlist(py_pushtmp());
    py_push(&sp[-2]);
    if(!k_list_extend(self, &sp[-4])) return false;
    sp[-2] = sp[0];
    self->stack.sp = sp;
    return true;
}

// [callable, NULL or self, list, dict]; `star` means any iterable in place of the list
static FrameResult k_call_ex(VM* self, bool star) {
    py_StackRef sp = self->stack.sp;
    py_TValue* items;
    int count = pk_arrayview(&sp[-2], &items);
    int keywords = py_dict_len(&sp[-1]);
    if(star && (count < 0 || count + keywords * 2 > K_STACK_ARGUMENTS)) {
        if(!k_unpack_star(self)) return RES_ERROR;
        count = pk_arrayview(&sp[-2], &items);
    }
    if(count + keywords * 2 > K_STACK_ARGUMENTS) {
        return k_call_long(self, sp - 4) ? RES_RETURN : RES_ERROR;
    }
    py_TValue dict = sp[-1];
    sp -= 2;
    if(count) memcpy(sp, items, (size_t)count * sizeof(py_TValue));
    sp += count;
    if(!py_dict_apply(&dict, unpack_dict_to_buffer, &sp)) return RES_ERROR;
    self->stack.sp = sp;
    return VM__vectorcall(self, (uint16_t)count, (uint16_t)keywords, true);
}

// The qualified name of a function. functools.wraps and dataclasses assign it.
static const char* k_function_qualname(const Function* fn) {
    if(fn->extra && !py_isnil(&fn->extra[KFN_QUALNAME])) return py_tostr(&fn->extra[KFN_QUALNAME]);
    return fn->decl->qualname ? fn->decl->qualname : fn->decl->code.name->data;
}

// The text that names a callable in an error message: "module.f()"
static void k_callable_name(py_Ref callable, char* out, size_t size) {
    if(callable->type == tp_boundmethod) callable = py_getslot(callable, 1);
    const char* name = NULL;
    py_Ref module = NULL;
    if(callable->type == tp_function) {
        Function* fn = py_touserdata(callable);
        module = fn->module;
        name = k_function_qualname(fn);
    } else if(callable->type == tp_type) {
        const py_TypeInfo* ti = py_touserdata(callable);
        module = ti->module;
        name = py_name2str(ti->qualname ? ti->qualname : ti->name);
    }
    if(name == NULL) {
        snprintf(out, size, "%s object", py_tpname(callable->type));
        return;
    }
    const char* prefix = "";
    if(module && module->type == tp_module) {
        prefix = ((py_ModuleInfo*)py_touserdata(module))->path->data;
        if(strcmp(prefix, "builtins") == 0) prefix = "";
    }
    snprintf(out, size, "%s%s%s()", prefix, prefix[0] ? "." : "", name);
}

typedef struct KKeywords {
    VM* self;
    py_StackRef call;  // [callable, NULL, list, dict, ...]
} KKeywords;

static bool k_merge_keyword(py_Ref key, py_Ref value, void* ctx) {
    KKeywords* k = ctx;
    char name[256];
    if(!py_isstr(key)) {
        k_callable_name(k->call, name, sizeof(name));
        return TypeError("keywords must be strings");
    }
    int found = py_dict_getitem(&k->call[3], key);
    if(found == -1) return false;
    if(found == 1) {
        k_callable_name(k->call, name, sizeof(name));
        return TypeError("%s got multiple values for keyword argument '%v'", name, py_tosv(key));
    }
    return py_dict_setitem(&k->call[3], key, value);
}

// One keyword: [callable, NULL, list, dict, key, value]; a mapping: [..., dict, mapping]
static bool k_dict_merge(VM* self, bool single) {
    py_StackRef sp = self->stack.sp;
    if(single) {
        KKeywords ctx = {self, sp - 6};
        if(!k_merge_keyword(&sp[-2], &sp[-1], &ctx)) return false;
        self->stack.sp = sp - 2;
        return true;
    }
    KKeywords ctx = {self, sp - 5};
    if(sp[-1].type != tp_dict) {
        // any mapping will do: copy it to a dict first
        if(py_tpfindname(sp[-1].type, py_name("keys")) == NULL) {
            char name[256];
            k_callable_name(ctx.call, name, sizeof(name));
            return TypeError("%s argument after ** must be a mapping, not %t", name, sp[-1].type);
        }
        py_StackRef copy = self->stack.sp++;
        py_newdict(copy);
        if(!pk_dict_update_from(copy, &sp[-1])) return false;
        sp[-1] = *copy;
        self->stack.sp--;
    }
    if(!py_dict_apply(&sp[-1], k_merge_keyword, &ctx)) return false;
    self->stack.sp = sp - 1;
    return true;
}

// [list, iterable] -> [list]; `call`: these are arguments: [callable, NULL, list, iterable]
static bool k_list_extend(VM* self, py_Ref callable) {
    py_StackRef sp = self->stack.sp;
    py_TValue* items;
    int count = pk_arrayview(&sp[-1], &items);
    if(count >= 0 && sp[-1]._obj != sp[-2]._obj) {
        for(int i = 0; i < count; i++)
            py_list_append(&sp[-2], &items[i]);
        self->stack.sp--;
        return true;
    }
    if(!py_iter(&sp[-1])) {
        bool iterable = py_tpfindmagic(sp[-1].type, __iter__) != NULL;
        if(iterable || !py_matchexc(tp_TypeError)) return false;
        py_clearexc(NULL);
        if(!callable) return TypeError("Value after * must be an iterable, not %t", sp[-1].type);
        char name[256];
        k_callable_name(callable, name, sizeof(name));
        return TypeError("%s argument after * must be an iterable, not %t", name, sp[-1].type);
    }
    sp[-1] = *py_retval();
    while(true) {
        int res = py_next(&sp[-1]);
        if(res == -1) return false;
        if(res == 0) break;
        py_list_append(&sp[-2], py_retval());
    }
    self->stack.sp--;
    return true;
}

// Add the values begin[0..count] to the set below them.
static bool k_set_add(VM* self, py_Ref set, py_Ref value) {
    (void)self;
    py_Ref add = py_tpfindname(set->type, py_name("add"));
    py_push(add);
    py_push(set);
    py_push(value);
    return py_vectorcall(1, 0);
}

/************ f-strings ************/

// [value] or [value, specification] -> [text]
static bool k_format_value(VM* self, int arg) {
    bool has_spec = arg & 4;
    py_Ref value = self->stack.sp - 1 - has_spec;
    switch(arg & 3) {
        case 1:
            if(!py_str(value)) return false;
            break;
        case 2:
            if(!py_repr(value)) return false;
            break;
        case 3:
            if(!k_ascii(value)) return false;
            break;
        default: break;
    }
    if(arg & 3) *value = self->last_retval;
    if(value->type != tp_str || has_spec) {
        c11_sv spec = has_spec ? py_tosv(self->stack.sp - 1) : (c11_sv){"", 0};
        if(!pk_format_object(self, value, spec)) return false;
        *value = self->last_retval;
    }
    self->stack.sp -= has_spec;
    return true;
}

/************ pattern matching ************/

// isinstance() as a program sees it: the abc module replaces the built-in function with one that
// knows virtual subclasses. Gives 1, 0, or -1 with an exception.
static int k_isinstance(py_Ref value, py_Ref cls) {
    if(k_issubclass(value->type, py_totype(cls))) return 1;
    py_Ref function = py_getbuiltin(py_name("isinstance"));
    if(function == NULL) return 0;
    py_TValue args[2] = {*value, *cls};
    if(!py_call(function, 2, args)) return -1;
    return py_bool(py_retval());
}

// The same for a class that a module defines. A program without that module has no instances.
static int k_is_kind(py_Ref value, const char* module_name, const char* name) {
    py_Ref module = py_getmodule(module_name);
    if(module == NULL) return 0;
    py_Ref cls = py_getdict(module, py_name(name));
    return cls != NULL && cls->type == tp_type ? k_isinstance(value, cls) : 0;
}

typedef struct KModuleClass {
    const char* module;
    const char* name;
} KModuleClass;

static int k_is_any_kind(py_Ref value, const KModuleClass* kinds, int count) {
    for(int i = 0; i < count; i++) {
        int found = k_is_kind(value, kinds[i].module, kinds[i].name);
        if(found) return found;
    }
    return 0;
}

// Whether a sequence pattern accepts the value: 1, 0, or -1 with an exception
static int k_is_sequence(py_Ref value) {
    py_Type type = value->type;
    if(type == tp_list || type == tp_tuple || type == tp_range) return 1;
    if(type == tp_str || type == tp_bytes || type == tp_dict || type < tp_object) return 0;
    if(py_issubclass(type, tp_list) || py_issubclass(type, tp_tuple)) return 1;
    // named tuples hold a tuple instead of being one
    py_Type held = pk_held_type(type);
    if(held) return held == tp_tuple;
    int is_bytes = k_is_kind(value, "builtins", "bytearray");
    if(is_bytes) return is_bytes < 0 ? -1 : 0;
    static const KModuleClass kinds[] = {
        {"collections.abc", "Sequence"},
        {"array", "array"},
        {"_structseq", "StructSequence"},
    };
    return k_is_any_kind(value, kinds, c11__count_array(kinds));
}

// The same for a mapping pattern
static int k_is_mapping(py_Ref value) {
    py_Type type = value->type;
    if(type == tp_dict || type == tp_namedict) return 1;
    if(type == tp_list || type == tp_tuple || type == tp_str || type < tp_object) return 0;
    if(py_issubclass(type, tp_dict)) return 1;
    static const KModuleClass kinds[] = {
        {"collections.abc", "Mapping"},
        {"types", "MappingProxyType"},
        {"os", "_Environ"},
    };
    return k_is_any_kind(value, kinds, c11__count_array(kinds));
}

// Whether `case type(x)` matches the whole value, as for the classes that CPython marks so
static bool k_matches_itself(py_Type type) {
    static const py_Type plain[] = {tp_bool, tp_bytes, tp_dict, tp_float,
                                    tp_int,  tp_list,  tp_str,  tp_tuple};
    for(size_t i = 0; i < sizeof(plain) / sizeof(plain[0]); i++) {
        if(py_issubclass(type, plain[i])) return true;
    }
    static const char* const names[] = {"bytearray", "frozenset", "set"};
    for(size_t i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        py_Ref cls = py_getbuiltin(py_name(names[i]));
        if(cls && cls->type == tp_type && py_issubclass(type, py_totype(cls))) return true;
    }
    return false;
}

// The number of items of `value`, or -1 with an exception
static int k_length(py_Ref value) {
    py_TValue* items;
    int length = pk_arrayview(value, &items);
    if(length >= 0) return length;
    if(!py_len(value)) return -1;
    return k_clamp_index(py_toint(py_retval()));
}

// Whether the value is a mapping with at least `keys` items: 1, 0, or -1 with an exception
static int k_match_mapping(py_Ref value, int keys) {
    int ok = k_is_mapping(value);
    if(ok <= 0 || keys == 0) return ok;
    int length = k_length(value);
    return length < 0 ? -1 : length >= keys;
}

// [value] -> [value, matches]
static bool k_match_sequence(VM* self, int arg) {
    py_Ref value = self->stack.sp - 1;
    int ok = k_is_sequence(value);
    if(ok < 0) return false;
    if(ok) {
        int length = k_length(value);
        if(length < 0) return false;
        ok = arg & 1 ? length >= arg >> 1 : length == arg >> 1;
    }
    py_newbool(self->stack.sp++, ok);
    return true;
}

// [value] -> [value, items]
static bool k_match_star(VM* self, int before, int after) {
    py_Ref value = self->stack.sp - 1;
    int length = k_length(value);
    if(length < 0) return false;
    py_StackRef list = self->stack.sp++;
    py_newlist(list);
    for(int i = before; i < length - after; i++) {
        py_TValue* items;
        if(pk_arrayview(value, &items) >= 0) {
            py_list_append(list, &items[i]);
            continue;
        }
        py_TValue index;
        py_newint(&index, i);
        if(!py_getitem(value, &index)) return false;
        py_list_append(list, py_retval());
    }
    return true;
}

// Look up `key`: 1 found, 0 missing, -1 error
static int k_mapping_get(py_Ref mapping, py_Ref key) {
    if(mapping->type == tp_dict) return py_dict_getitem(mapping, key);
    if(mapping->type == tp_namedict) {
        py_TValue args[2] = {*mapping, *key};
        if(!py_call(py_tpfindmagic(tp_namedict, __contains__), 2, args)) return -1;
        int found = py_bool(py_retval());
        if(found <= 0) return found;
        return py_getitem(mapping, key) ? 1 : -1;
    }
    // get() with a default that no mapping contains
    py_StackRef missing = py_pushtmp();
    py_newobject(missing, tp_object, 0, 0);
    if(!py_getattr(mapping, py_name("get"))) return -1;
    py_push(py_retval());
    py_pushnil();
    py_push(key);
    py_push(missing);
    if(!py_vectorcall(2, 0)) return -1;
    int found = !py_isidentical(py_retval(), missing);
    py_pop();
    return found;
}

// [value, key] -> [value, item, found]
static bool k_match_key(VM* self) {
    py_StackRef sp = self->stack.sp;
    int found = k_mapping_get(&sp[-2], &sp[-1]);
    if(found == -1) return false;
    if(found) sp[-1] = self->last_retval;
    else py_newnone(&sp[-1]);
    py_newbool(self->stack.sp++, found);
    return true;
}

// [value, keys...] -> [dict of the other items]
static bool k_match_rest(VM* self, int count) {
    py_StackRef keys = self->stack.sp - count;
    py_StackRef rest = self->stack.sp++;
    py_newdict(rest);
    if(!pk_dict_update_from(rest, &keys[-1])) return false;
    for(int i = 0; i < count; i++) {
        if(py_dict_delitem(rest, &keys[i]) == -1) return false;
    }
    keys[-1] = *rest;
    self->stack.sp = keys;
    return true;
}

static bool k_match_attribute(VM* self, py_Ref value, py_Name name, py_Ref out, bool* found) {
    *found = py_getattr(value, name);
    if(*found) {
        *out = self->last_retval;
        return true;
    }
    if(!py_matchexc(tp_AttributeError)) return false;
    py_clearexc(NULL);
    return true;
}

// [value, class, keyword names...] -> [attributes, matches]
static bool k_match_class(VM* self, int positional, int keywords) {
    py_StackRef names = self->stack.sp - keywords;
    py_Ref value = &names[-2];
    py_Ref cls = &names[-1];
    if(cls->type != tp_type) return TypeError("called match pattern must be a class");
    py_Type type = py_totype(cls);
    int accepted = k_isinstance(value, cls);
    if(accepted < 0) return false;
    bool ok = accepted;
    py_StackRef attributes = self->stack.sp++;
    py_newnone(attributes);
    if(ok) {
        py_newtuple(attributes, positional + keywords);
        for(int i = 0; i < positional + keywords; i++)
            py_newnone(py_tuple_getitem(attributes, i));
        int first = 0;
        py_Ref args = positional ? py_tpfindname(type, py_name("__match_args__")) : NULL;
        if(positional && args == NULL) {
            accepted = k_matches_itself(type);
            if(positional > accepted) {
                return TypeError("%t() accepts %d positional sub-pattern%s (%d given)", type, accepted,
                                 accepted == 1 ? "" : "s", positional);
            }
            *py_tuple_getitem(attributes, 0) = *value;
            first = 1;
        } else if(positional) {
            py_push(args);
            args = self->stack.sp - 1;
            if(args->type != tp_tuple) {
                return TypeError("%t.__match_args__ must be a tuple (got %t)", type, args->type);
            }
            if(positional > py_tuple_len(args)) {
                accepted = py_tuple_len(args);
                return TypeError("%t() accepts %d positional sub-pattern%s (%d given)", type, accepted,
                                 accepted == 1 ? "" : "s", positional);
            }
        }
        for(int i = first; ok && i < positional + keywords; i++) {
            py_Ref text = i < positional ? py_tuple_getitem(args, i) : &names[i - positional];
            if(!py_isstr(text)) {
                return TypeError("__match_args__ elements must be strings (got %t)", text->type);
            }
            py_Name name = py_namev(py_tosv(text));
            for(int j = i < positional ? 0 : i; j < i; j++) {
                if(py_namev(py_tosv(py_tuple_getitem(args, j))) == name) {
                    return TypeError("%t() got multiple sub-patterns for attribute '%n'", type, name);
                }
            }
            for(int j = 0; i >= positional && args && j < positional; j++) {
                if(py_namev(py_tosv(py_tuple_getitem(args, j))) == name) {
                    return TypeError("%t() got multiple sub-patterns for attribute '%n'", type, name);
                }
            }
            py_TValue found;
            if(!k_match_attribute(self, value, name, &found, &ok)) return false;
            if(ok) *py_tuple_getitem(attributes, i) = found;
        }
    }
    names[-2] = *attributes;
    self->stack.sp = names - 1;
    py_newbool(self->stack.sp++, ok);
    return true;
}
