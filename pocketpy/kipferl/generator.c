// Generators: iteration, send(), throw() and close(). Included by vendor/pocketpy.c.
//
// A suspended generator owns its frame, and slot 0 of the object holds the frame's part of the
// value stack. Slots 1 and 2 hold `__name__` and `__qualname__` if a program assigned them, to the
// function before the call or to the generator, and are nil otherwise. The generator keeps only the
// declaration of its function for the names. The function itself would keep its closure alive, and
// with it files and other generators, after the generator is done.

enum {
    KG_CREATED,
    KG_SUSPENDED,
    KG_FINISHED,
    KG_RUNNING,
};

enum { KG_SLOT_STACK, KG_SLOT_NAME, KG_SLOT_QUALNAME, KG_SLOT__COUNT };

void pk_newgenerator(py_Ref out, py_Frame* frame, py_TValue* begin, py_TValue* end) {
    // `out` may be a register that creating the list below would overwrite
    py_TValue generator;
    Generator* ud = py_newobject(&generator, tp_generator, KG_SLOT__COUNT, sizeof(Generator));
    ud->frame = frame;
    ud->state = KG_CREATED;
    ud->is_registered = false;
    ud->is_finalized = false;
    // a new name of the function does not change its generators
    const Function* fn = py_touserdata(begin);
    ud->decl = fn->decl;
    PK_INCREF(ud->decl);
    if(fn->extra) {
        py_setslot(&generator, KG_SLOT_NAME, &fn->extra[KFN_NAME]);
        py_setslot(&generator, KG_SLOT_QUALNAME, &fn->extra[KFN_QUALNAME]);
    }
    py_Ref stack = py_getslot(&generator, KG_SLOT_STACK);
    py_newlist(stack);
    for(py_TValue* p = begin; p != end; p++)
        py_list_append(stack, p);
    *out = generator;
}

static const char* k_generator_qualname(py_Ref self) {
    py_Ref assigned = py_getslot(self, KG_SLOT_QUALNAME);
    if(!py_isnil(assigned)) return py_tostr(assigned);
    const FuncDecl* decl = ((Generator*)py_touserdata(self))->decl;
    return decl->qualname ? decl->qualname : decl->code.name->data;
}

void Generator__dtor(Generator* ud) {
    if(ud->frame) Frame__delete(ud->frame);
    PK_DECREF(ud->decl);
}

// Whether close() has to run a `finally` or `with` block
static inline bool k_needs_close(const Generator* ud) {
    return ud->state == KG_SUSPENDED && ud->frame->exc_stack.length > 0 && !ud->is_finalized;
}

typedef enum KResume { KR_ERROR, KR_YIELDED, KR_RETURNED } KResume;

// Run the generator until it yields or returns; the value is the return value. `sent` becomes the
// result of the `yield` it waits at; if it is NULL, the current exception is raised there instead.
static KResume k_generator_resume(py_Ref self, py_Ref sent, bool skip_yield_from) {
    VM* vm = pk_current_vm;
    Generator* ud = py_touserdata(self);
    py_Frame* frame = ud->frame;
    py_TValue raised = vm->unhandled_exc;
    py_newnil(&vm->unhandled_exc);

    // the frame moves to the top of the value stack
    py_Ref backup = py_getslot(self, KG_SLOT_STACK);
    int length = py_list_len(backup);
    if(vm->stack.sp + length + PK_MAX_CO_VARNAMES > vm->stack.end + PK_MAX_CO_VARNAMES) {
        return py_exception(tp_RecursionError, "maximum recursion depth exceeded"), KR_ERROR;
    }
    ptrdiff_t locals = frame->locals - frame->p0;
    frame->p0 = vm->stack.sp;
    frame->locals = frame->p0 + locals;
    memcpy(vm->stack.sp, py_list_data(backup), (size_t)length * sizeof(py_TValue));
    vm->stack.sp += length;
    py_list_clear(backup);
    if(skip_yield_from) {
        // the sub-iterator is done: `sent` replaces it as the value of `yield from`
        vm->stack.sp[-1] = *sent;
        frame->ip++;
    } else if(sent && ud->state == KG_SUSPENDED) {
        py_push(sent);
    }

    VM__push_frame(vm, frame);
    ud->frame = NULL;
    ud->state = KG_RUNNING;
    if(sent == NULL) vm->unhandled_exc = raised;
    FrameResult res = VM__run_top_frame(vm);

    if(res == RES_YIELD) {
        ud->frame = vm->top_frame;
        for(py_StackRef p = ud->frame->p0; p != vm->stack.sp; p++)
            py_list_append(backup, p);
        vm->stack.sp = ud->frame->p0;
        vm->top_frame = vm->top_frame->f_back;
        vm->recursion_depth--;
        ud->state = KG_SUSPENDED;
        if(!ud->is_registered && k_needs_close(ud)) {
            c11_vector__push(PyObject*, &vm->suspended_generators, self->_obj);
            ud->is_registered = true;
        }
        return KR_YIELDED;
    }
    ud->state = KG_FINISHED;
    if(ud->is_registered) {
        // mostly the last one, such as the generator of a context manager
        c11_vector* suspended = &vm->suspended_generators;
        if(c11_vector__back(PyObject*, suspended) == self->_obj) {
            c11_vector__pop(suspended);
            ud->is_registered = false;
        }
    }
    if(res == RES_RETURN) return KR_RETURNED;
    if(py_matchexc(tp_StopIteration)) {
        // PEP 479: it would end the loop around the generator without a trace
        py_StackRef cause = py_pushtmp();
        *cause = vm->unhandled_exc;
        py_newnil(&vm->unhandled_exc);
        RuntimeError("generator raised StopIteration");
        BaseException* error = py_touserdata(&vm->unhandled_exc);
        error->context = *cause;
        error->cause = *cause;
        error->suppress_context = true;
        py_pop();
    }
    return KR_ERROR;
}

// The iterator that the generator delegates to with `yield from`, or NULL
static py_Ref k_generator_delegate(py_Ref self) {
    Generator* ud = py_touserdata(self);
    if(ud->state != KG_SUSPENDED) return NULL;
    const Bytecode* next = c11__at(Bytecode, &ud->frame->co->codes, ud->frame->ip + 1);
    if(next->op != OP_YIELD_FROM) return NULL;
    py_Ref backup = py_getslot(self, KG_SLOT_STACK);
    return py_list_getitem(backup, py_list_len(backup) - 1);
}

static bool k_generator_deliver(KResume result) {
    if(result == KR_YIELDED) return true;
    if(result == KR_ERROR) return false;
    // return value -> StopIteration(value)
    py_TValue value = *py_retval();
    if(!py_tpcall(tp_StopIteration, py_isnone(&value) ? 0 : 1, &value)) return false;
    return py_raise(py_retval());
}

static bool k_generator_check(py_Ref self) {
    Generator* ud = py_touserdata(self);
    if(ud->state == KG_RUNNING) return ValueError("generator already executing");
    return true;
}

bool generator__next__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Generator* ud = py_touserdata(argv);
    if(ud->state == KG_FINISHED) return StopIteration();
    if(!k_generator_check(argv)) return false;
    return k_generator_deliver(k_generator_resume(argv, py_None(), false));
}

static bool generator_send(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    Generator* ud = py_touserdata(argv);
    if(ud->state == KG_FINISHED) return StopIteration();
    if(!k_generator_check(argv)) return false;
    if(ud->state == KG_CREATED && !py_isnone(&argv[1])) {
        return TypeError("can't send non-None value to a just-started generator");
    }
    return k_generator_deliver(k_generator_resume(argv, &argv[1], false));
}

// Turn the arguments of throw() into an exception instance in `out`.
static bool k_thrown_exception(int argc, py_Ref argv, py_Ref out) {
    if(argc < 1 || argc > 3) return TypeError("throw expected at least 1 argument, got %d", argc);
    if(argv->type == tp_type && py_issubclass(py_totype(argv), tp_BaseException)) {
        if(argc > 1 && py_isinstance(&argv[1], py_totype(argv))) {
            *out = argv[1];
            return true;
        }
        bool has_value = argc > 1 && !py_isnone(&argv[1]);
        if(!py_tpcall(py_totype(argv), has_value, &argv[1])) return false;
        *out = *py_retval();
        return true;
    }
    if(!py_isinstance(argv, tp_BaseException)) {
        return TypeError("exceptions must be classes or instances deriving from BaseException, not %t",
                         argv->type);
    }
    *out = *argv;
    return true;
}

static KResume k_generator_throw(py_Ref self, py_Ref exception) {
    VM* vm = pk_current_vm;
    Generator* ud = py_touserdata(self);
    py_Ref delegate = k_generator_delegate(self);
    bool is_exit = k_name_is(pk_typeinfo(exception->type)->name, "GeneratorExit");
    py_Name method = is_exit ? py_name("close") : py_name("throw");
    if(delegate && py_tpfindname(delegate->type, method)) {
        // the sub-iterator sees the exception first
        py_StackRef base = vm->stack.sp;
        py_push(delegate);
        ud->state = KG_RUNNING;
        bool ok = k_push_attribute(method);
        if(ok) {
            if(!is_exit) py_push(exception);
            ok = py_vectorcall(is_exit ? 0 : 1, 0);
        }
        ud->state = KG_SUSPENDED;
        if(ok && !is_exit) return KR_YIELDED;
        if(!ok) {
            if(!py_matchexc(tp_StopIteration)) return k_generator_resume(self, NULL, false);
            BaseException* stop = py_touserdata(&vm->unhandled_exc);
            py_TValue value = *k_stop_value(stop);
            py_clearexc(base);
            py_push(&value);
            KResume result = k_generator_resume(self, base, true);
            vm->stack.sp = base;
            return result;
        }
    }
    vm->unhandled_exc = *exception;
    if(ud->state == KG_CREATED) {
        // nothing in the body can catch it
        ud->state = KG_FINISHED;
        Frame__delete(ud->frame);
        ud->frame = NULL;
        py_list_clear(py_getslot(self, KG_SLOT_STACK));
    }
    if(ud->state == KG_FINISHED) return KR_ERROR;
    return k_generator_resume(self, NULL, false);
}

static bool generator_throw(int argc, py_Ref argv) {
    if(argc < 1) return TypeError("throw() takes an exception");
    if(!k_generator_check(argv)) return false;
    py_StackRef exception = py_pushtmp();
    if(!k_thrown_exception(argc - 1, argv + 1, exception)) return false;
    bool ok = k_generator_deliver(k_generator_throw(argv, exception));
    if(ok) py_pop();
    return ok;
}

static bool generator_close(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    if(!k_generator_check(argv)) return false;
    Generator* ud = py_touserdata(argv);
    py_newnone(py_retval());
    if(ud->state == KG_FINISHED) return true;
    py_StackRef base = py_peek(0);
    if(!py_call(py_getbuiltin(py_name("GeneratorExit")), 0, NULL)) return false;
    py_push(py_retval());
    KResume result = k_generator_throw(argv, base);
    if(result == KR_YIELDED) return RuntimeError("generator ignored GeneratorExit");
    if(result == KR_ERROR) {
        if(!k_name_is(pk_typeinfo(pk_current_vm->unhandled_exc.type)->name, "GeneratorExit") &&
           !py_matchexc(tp_StopIteration)) {
            return false;
        }
        py_clearexc(base);
    }
    pk_current_vm->stack.sp = base;
    py_newnone(py_retval());
    return true;
}

/************ generators that nobody finishes ************/

// CPython closes a generator when the last reference to it goes away. Here a collection finds out
// that it is unreachable, see k_mark_generators(), and the end of the program closes the rest.

// Print the current exception like CPython does for errors in a finalizer.
static void k_report_ignored(py_StackRef base, c11_string* name) {
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    pk_sprintf(&buf, "Exception ignored in: %v\n", c11_string__sv(name));
    int length;
    char* report = k_exception_text(&pk_current_vm->unhandled_exc, false, &length);
    pk_sprintf(&buf, "%v\n", (c11_sv){report, length});
    PK_FREE(report);
    py_clearexc(base);
    py_StackRef text = py_pushtmp();
    c11_sbuf__py_submit(&buf, text);
    py_GlobalRef sys = py_getmodule("sys");
    bool ok = sys != NULL && py_getattr(sys, py_name("stderr"));
    if(ok && !py_isnone(py_retval())) {
        py_push(py_retval());
        ok = k_push_attribute(py_name("write"));
        if(ok) {
            py_push(text);
            ok = py_vectorcall(1, 0);
        }
    }
    if(!ok) {
        c11_sv sv = py_tosv(text);
        fwrite(sv.data, 1, (size_t)sv.size, stderr);
        fflush(stderr);
    }
    py_clearexc(base);
}

// Close a generator that nobody can reach. Errors have no caller to go to.
static void k_finalize_generator(PyObject* object) {
    VM* vm = pk_current_vm;
    py_StackRef base = vm->stack.sp;
    py_TValue* values = base;
    vm->stack.sp += 3;
    values[0] = vm->last_retval;
    values[1] = vm->unhandled_exc;
    values[2] = (py_TValue){.type = tp_generator, .is_ptr = true, ._obj = object};
    py_newnil(&vm->unhandled_exc);

    char address[32];
    snprintf(address, sizeof(address), "%p", (void*)object);
    Generator* ud = PyObject__userdata(object);
    ud->is_finalized = true;
    c11_string* name = NULL;
    if(ud->frame) {
        c11_sbuf buf;
        c11_sbuf__ctor(&buf);
        pk_sprintf(&buf, "<generator object %s at %s>", k_generator_qualname(&values[2]), address);
        name = c11_sbuf__submit(&buf);
    }
    if(!generator_close(1, &values[2]) && name) k_report_ignored(base + 3, name);
    if(name) c11_string__delete(name);

    vm->last_retval = values[0];
    vm->unhandled_exc = values[1];
    vm->stack.sp = base;
}

// Close what the last collection has found; false if there was nothing.
static bool k_close_dying_generators(void) {
    VM* vm = pk_current_vm;
    if(vm->dying_generators.length == 0 || vm->is_closing_generators) return false;
    // the blocks need room to run, so close to a limit they wait for the next collection
    if(k_stack_low(vm) || vm->recursion_depth + 20 > vm->max_recursion_depth) return false;
    vm->is_closing_generators = true;
    while(vm->dying_generators.length > 0) {
        PyObject* object = c11_vector__back(PyObject*, &vm->dying_generators);
        c11_vector__pop(&vm->dying_generators);
        k_finalize_generator(object);
    }
    vm->is_closing_generators = false;
    return true;
}

// The blocks of a generator may leave new ones behind.
#define K_CLOSING_ROUNDS 1000

static int k_collect_all(ManagedHeap* heap) {
    int freed = ManagedHeap__collect(heap);
    for(int i = 0; i < K_CLOSING_ROUNDS && k_close_dying_generators(); i++)
        freed += ManagedHeap__collect(heap);
    return freed;
}

// Whether a suspended generator of `batch` has this one among its variables or loops
static bool k_is_held(const PyObject* object, py_Ref batch) {
    for(int i = 0; i < py_list_len(batch); i++) {
        py_Ref other = py_list_getitem(batch, i);
        if(other->_obj == object || !k_needs_close(py_touserdata(other))) continue;
        py_Ref values = py_getslot(other, KG_SLOT_STACK);
        for(int j = 0; j < py_list_len(values); j++) {
            py_Ref value = py_list_getitem(values, j);
            if(value->type == tp_generator && value->_obj == object) return true;
        }
    }
    return false;
}

void py_closegenerators(void) {
    VM* vm = pk_current_vm;
    c11_vector* suspended = &vm->suspended_generators;
    if(suspended->length + vm->dying_generators.length == 0) return;
    k_collect_all(&vm->heap);
    vm->is_closing_generators = true;
    for(int round = 0; round < K_CLOSING_ROUNDS && suspended->length > 0; round++) {
        // the entries move to the value stack, as they are only weak references
        py_StackRef base = vm->stack.sp;
        py_StackRef batch = py_pushtmp();
        py_newlist(batch);
        c11__foreach(PyObject*, suspended, it) {
            Generator* ud = PyObject__userdata(*it);
            ud->is_registered = false;
            if(!k_needs_close(ud)) continue;
            py_TValue generator = {.type = tp_generator, .is_ptr = true, ._obj = *it};
            py_list_append(batch, &generator);
        }
        suspended->length = 0;
        int count = py_list_len(batch);
        // a generator that holds another one closes first: [batch, held]
        py_StackRef held = py_pushtmp();
        py_newlist(held);
        for(int i = 0; i < count; i++) {
            PyObject* object = py_list_getitem(batch, i)->_obj;
            if(k_is_held(object, batch)) {
                py_list_append(held, py_list_getitem(batch, i));
            } else {
                k_finalize_generator(object);
            }
        }
        bool is_circle = py_list_len(held) == count;
        for(int i = 0; i < py_list_len(held); i++) {
            PyObject* object = py_list_getitem(held, i)->_obj;
            Generator* ud = PyObject__userdata(object);
            if(is_circle && i == 0) {
                k_finalize_generator(object);
            } else if(k_needs_close(ud) && !ud->is_registered) {
                c11_vector__push(PyObject*, suspended, object);
                ud->is_registered = true;
            }
        }
        vm->stack.sp = base;
    }
    vm->is_closing_generators = false;
}

// `yield from`: [iterator, sent] -> the yielded value, or [result] when the iterator is done
static KResume k_yield_from(VM* self) {
    py_StackRef sp = self->stack.sp;
    py_StackRef iterator = &sp[-2];
    bool ok;
    if(py_isnone(&sp[-1])) {
        int res = py_next(iterator);
        if(res == -1) return KR_ERROR;
        ok = res == 1;
    } else {
        py_TValue args[2] = {sp[-2], sp[-1]};
        if(iterator->type == tp_generator) {
            ok = generator_send(2, args);
        } else {
            py_push(iterator);
            if(!k_push_attribute(py_name("send"))) return KR_ERROR;
            py_push(&args[1]);
            ok = py_vectorcall(1, 0);
        }
        if(!ok) {
            if(!py_matchexc(tp_StopIteration)) return KR_ERROR;
            self->last_retval = self->unhandled_exc;
            py_newnil(&self->unhandled_exc);
        }
    }
    if(ok) {
        self->stack.sp = sp - 1;
        return KR_YIELDED;
    }
    BaseException* stop = py_touserdata(&self->last_retval);
    *iterator = *k_stop_value(stop);
    self->stack.sp = sp - 1;
    return KR_RETURNED;
}

static bool generator__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_newfstr(py_retval(), "<generator object %s at %p>", k_generator_qualname(argv), argv->_obj);
    return true;
}

static bool generator__name__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref assigned = py_getslot(argv, KG_SLOT_NAME);
    if(!py_isnil(assigned)) {
        py_assign(py_retval(), assigned);
        return true;
    }
    const Generator* ud = py_touserdata(argv);
    py_newstr(py_retval(), ud->decl->code.name->data);
    return true;
}

static bool generator__name__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_isstr(&argv[1])) return TypeError("__name__ must be set to a string object");
    py_setslot(argv, KG_SLOT_NAME, &argv[1]);
    py_newnone(py_retval());
    return true;
}

static bool generator__qualname__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref assigned = py_getslot(argv, KG_SLOT_QUALNAME);
    if(!py_isnil(assigned)) py_assign(py_retval(), assigned);
    else py_newstr(py_retval(), k_generator_qualname(argv));
    return true;
}

static bool generator__qualname__set(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_isstr(&argv[1])) return TypeError("__qualname__ must be set to a string object");
    py_setslot(argv, KG_SLOT_QUALNAME, &argv[1]);
    py_newnone(py_retval());
    return true;
}

py_Type pk_generator__register() {
    py_Type type = pk_newtype("generator", tp_object, NULL, (py_Dtor)Generator__dtor, false, true);
    py_bindmagic(type, __iter__, pk_wrapper__self);
    py_bindmagic(type, __next__, generator__next__);
    py_bindmagic(type, __repr__, generator__repr__);
    py_bindproperty(type, "__name__", generator__name__, generator__name__set);
    py_bindproperty(type, "__qualname__", generator__qualname__, generator__qualname__set);
    py_bindmethod(type, "send", generator_send);
    py_bindmethod(type, "throw", generator_throw);
    py_bindmethod(type, "close", generator_close);
    return type;
}
