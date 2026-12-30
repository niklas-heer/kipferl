// The type of `int | str`, and of `Union[...]` and `Optional[...]` in the typing module.
// Included by vendor/pocketpy.c.

// The slot of a union is a tuple of its members, the bytes are a bool: made by the typing module?

static bool k_is_union(const py_TValue* value) {
    return value->type == pk_current_vm->tp_union;
}

static py_Ref k_union_members(py_Ref value) { return py_getslot(value, 0); }

static bool k_is_typing_union(py_Ref value) {
    return k_is_union(value) && *(bool*)py_touserdata(value);
}

// The name of a type as in its repr: with the module, unless the type is built in
static void k_write_type_name(c11_sbuf* buf, py_TypeInfo* ti) {
    if(ti->module && !py_isnil(ti->module) && ti->module->_obj != pk_current_vm->builtins->_obj) {
        py_ModuleInfo* mi = py_touserdata(ti->module);
        c11_sbuf__write_sv(buf, c11_string__sv(mi->path));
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

// Add `value` to the list at the top of the stack, unless it is there
static bool k_add_to_union(py_Ref value) {
    if(k_is_union(value)) {
        py_Ref members = k_union_members(value);
        for(int i = 0; i < py_tuple_len(members); i++)
            if(!k_add_to_union(py_tuple_getitem(members, i))) return false;
        return true;
    }
    if(py_isnone(value)) value = py_tpobject(tp_NoneType);
    for(int i = 0; i < py_list_len(py_peek(-1)); i++) {
        int is_equal = py_equal(py_list_getitem(py_peek(-1), i), value);
        if(is_equal != 0) return is_equal > 0;
    }
    py_list_append(py_peek(-1), value);
    return true;
}

// The union of all values. A union of one type is the type itself.
static bool k_new_union(py_Ref values, int count, bool is_typing) {
    py_newlist(py_pushtmp());
    for(int i = 0; i < count; i++)
        if(!k_add_to_union(&values[i])) return false;
    int length = py_list_len(py_peek(-1));
    if(length == 1) {
        *py_retval() = *py_list_getitem(py_peek(-1), 0);
    } else {
        bool* flag = py_newobject(py_retval(), pk_current_vm->tp_union, 1, sizeof(bool));
        *flag = is_typing;
        py_newnil(k_union_members(py_retval()));
        py_Ref members = py_newtuple(py_pushtmp(), length);
        for(int i = 0; i < length; i++)
            members[i] = *py_list_getitem(py_peek(-2), i);
        py_setslot(py_retval(), 0, py_peek(-1));
        py_pop();
    }
    py_pop();
    return true;
}

// `left | right` for types, None and unions
static bool type__or__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    bool is_typing = false;
    for(int i = 0; i < 2; i++) {
        if(!py_isnone(&argv[i]) && !py_istype(&argv[i], tp_type) && !k_is_union(&argv[i])) {
            // the objects of the typing module have their own operator
            py_newnotimplemented(py_retval());
            return true;
        }
        is_typing = is_typing || k_is_typing_union(&argv[i]);
    }
    return k_new_union(argv, 2, is_typing);
}

static bool type__ror__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_TValue swapped[2] = {argv[1], argv[0]};
    return type__or__(2, swapped);
}

// The typing module calls this with the tuple of members, and a bool: made by the typing module?
static bool union__from_typing(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    PY_CHECK_ARG_TYPE(0, tp_tuple);
    PY_CHECK_ARG_TYPE(1, tp_bool);
    return k_new_union(py_tuple_data(argv), py_tuple_len(argv), py_tobool(&argv[1]));
}

static bool union__new__(int argc, py_Ref argv) {
    (void)argc;
    (void)argv;
    return TypeError("cannot create 'types.UnionType' instances");
}

static bool union__args__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    *py_retval() = *k_union_members(argv);
    return true;
}

// A union cannot change, so a copy of it is the union itself
static bool union__copy(int argc, py_Ref argv) {
    (void)argc;
    *py_retval() = argv[0];
    return true;
}

static int k_union_equal(py_Ref left, py_Ref right) {
    int length = py_tuple_len(left);
    if(length != py_tuple_len(right)) return 0;
    // no member is in a union twice
    for(int i = 0; i < length; i++) {
        int found = 0;
        for(int j = 0; j < length && found == 0; j++)
            found = py_equal(py_tuple_getitem(left, i), py_tuple_getitem(right, j));
        if(found <= 0) return found;
    }
    return 1;
}

static bool union__eq__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!k_is_union(&argv[1])) {
        py_newnotimplemented(py_retval());
        return true;
    }
    int result = k_union_equal(k_union_members(&argv[0]), k_union_members(&argv[1]));
    if(result < 0) return false;
    py_newbool(py_retval(), result);
    return true;
}

static bool union__ne__(int argc, py_Ref argv) {
    if(!union__eq__(argc, argv)) return false;
    if(py_isbool(py_retval())) py_newbool(py_retval(), !py_tobool(py_retval()));
    return true;
}

static bool union__hash__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref members = k_union_members(argv);
    uint64_t result = 0x5bd1e995;
    for(int i = 0; i < py_tuple_len(members); i++) {
        py_i64 hash;
        if(!py_hash(py_tuple_getitem(members, i), &hash)) return false;
        result += (uint64_t)hash * 0x9e3779b97f4a7c15;  // in any order
    }
    py_newint(py_retval(), (py_i64)(result >> 2));
    return true;
}

static bool k_write_union_member(c11_sbuf* buf, py_Ref member, bool is_typing) {
    if(!py_istype(member, tp_type)) {
        if(!py_repr(member)) return false;
        c11_sbuf__write_sv(buf, py_tosv(py_retval()));
    } else if(!is_typing && py_totype(member) == tp_NoneType) {
        c11_sbuf__write_cstr(buf, "None");
    } else {
        k_write_type_name(buf, py_touserdata(member));
    }
    return true;
}

static bool union__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref members = k_union_members(argv);
    int length = py_tuple_len(members);
    bool is_typing = k_is_typing_union(argv);
    int none = -1;  // the position of None in an Optional
    for(int i = 0; i < length && is_typing && length == 2; i++) {
        py_Ref member = py_tuple_getitem(members, i);
        if(py_istype(member, tp_type) && py_totype(member) == tp_NoneType) none = i;
    }
    if(!py_enterrecursion(1, 0, " while getting the repr of an object")) return false;
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    if(is_typing) c11_sbuf__write_cstr(&buf, none >= 0 ? "typing.Optional[" : "typing.Union[");
    bool ok = true;
    if(none >= 0) {
        ok = k_write_union_member(&buf, py_tuple_getitem(members, 1 - none), true);
    } else {
        for(int i = 0; i < length && ok; i++) {
            if(i > 0) c11_sbuf__write_cstr(&buf, is_typing ? ", " : " | ");
            ok = k_write_union_member(&buf, py_tuple_getitem(members, i), is_typing);
        }
    }
    py_leaverecursion(1, 0);
    if(!ok) {
        c11_sbuf__dtor(&buf);
        return false;
    }
    if(is_typing) c11_sbuf__write_char(&buf, ']');
    return c11_sbuf__py_submit(&buf, py_retval());
}

static void k_union_register(void) {
    py_Type type = pk_newtype("types.UnionType", tp_object, NULL, NULL, false, true);
    pk_current_vm->tp_union = type;
    py_bindmagic(type, __new__, union__new__);
    py_bindmagic(type, __eq__, union__eq__);
    py_bindmagic(type, __ne__, union__ne__);
    py_bindmagic(type, __hash__, union__hash__);
    py_bindmagic(type, __repr__, union__repr__);
    py_bindproperty(type, "__args__", union__args__, NULL);
    py_bindmethod(type, "__copy__", union__copy);
    py_bindmethod(type, "__deepcopy__", union__copy);
    py_bindstaticmethod(type, "_from_typing", union__from_typing);
    py_Type operands[] = {tp_type, type};
    for(int i = 0; i < 2; i++) {
        py_bindmagic(operands[i], __or__, type__or__);
        py_bindmagic(operands[i], py_name("__ror__"), type__ror__);
    }
}
