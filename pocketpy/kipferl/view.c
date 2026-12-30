// `dict.keys()`, `dict.values()` and `dict.items()`: views that follow the changes of the dict.
// Included by vendor/pocketpy.c.

typedef enum { K_KEYS, K_VALUES, K_ITEMS } k_view_kind;

// The slot of a view is the dict
static void k_new_view(py_Ref dict, k_view_kind kind) {
    py_newobject(py_retval(), pk_current_vm->tp_dict_views[kind], 1, 0);
    py_setslot(py_retval(), 0, dict);
}

static bool dict_keys(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_new_view(argv, K_KEYS);
    return true;
}

static bool dict_values(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_new_view(argv, K_VALUES);
    return true;
}

static bool dict_items(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_new_view(argv, K_ITEMS);
    return true;
}

static void k_new_dict_iterator(py_Ref dict, k_view_kind kind) {
    DictIterator* ud = py_newobject(py_retval(), tp_dict_iterator, 1, sizeof(DictIterator));
    DictIterator__ctor(ud, py_touserdata(dict), kind);
    py_setslot(py_retval(), 0, dict);  // keeps the dict alive
}

static bool dict__iter__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_new_dict_iterator(argv, K_KEYS);
    return true;
}

static k_view_kind k_kind_of_view(py_Ref view) {
    return (k_view_kind)(view->type - pk_current_vm->tp_dict_views[K_KEYS]);
}

static bool view__iter__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_new_dict_iterator(py_getslot(argv, 0), k_kind_of_view(argv));
    return true;
}

static py_i64 k_view_length(py_Ref view) {
    return ((Dict*)py_touserdata(py_getslot(view, 0)))->length;
}

static bool view__len__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_newint(py_retval(), k_view_length(argv));
    return true;
}

// Replace the view or iterable at the top of the stack by a list of its items
static bool k_push_list(py_Ref items) {
    if(!py_tpcall(tp_list, 1, items)) return false;
    py_push(py_retval());
    return true;
}

static bool view__reversed__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    if(!k_push_list(argv)) return false;
    List* list = py_touserdata(py_peek(-1));
    c11__reverse(py_TValue, list);
    if(!py_iter(py_peek(-1))) return false;
    py_pop();
    return true;
}

// 1: `item` is in the view, 0: it is not, -1: error
static int k_view_contains(py_Ref view, py_Ref item) {
    Dict* dict = py_touserdata(py_getslot(view, 0));
    DictEntry* entry;
    switch(k_kind_of_view(view)) {
        case K_KEYS:
            if(!Dict__try_get(dict, item, &entry)) return -1;
            return entry != NULL;
        case K_ITEMS: {
            if(!py_istype(item, tp_tuple) || py_tuple_len(item) != 2) return 0;
            if(!Dict__try_get(dict, py_tuple_getitem(item, 0), &entry)) return -1;
            if(entry == NULL) return 0;
            // the comparison can change the dict, so the value has to be on the stack
            py_push(&entry->val);
            int result = py_equal(py_peek(-1), py_tuple_getitem(item, 1));
            if(result >= 0) py_pop();
            return result;
        }
        case K_VALUES: break;  // `in` compares the items of the iterator
    }
    c11__unreachable();
}

static bool view__contains__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    int result = k_view_contains(&argv[0], &argv[1]);
    if(result < 0) return false;
    py_newbool(py_retval(), result);
    return true;
}

static bool k_write_view(c11_sbuf* buf, py_Ref self) {
    if(!k_repr_enter(buf, self->_obj, "...")) return true;
    if(!k_push_list(self)) return false;
    pk_sprintf(buf, "%t(", self->type);
    bool ok = k_repr_append(buf, py_peek(-1));
    k_repr_leave(self->_obj);
    if(!ok) return false;
    py_pop();
    c11_sbuf__write_char(buf, ')');
    return true;
}

static bool view__repr__(int argc, py_Ref argv) { return k_repr_method(argc, argv, k_write_view); }

// Comparisons and set operators of keys and items

static bool k_is_set(py_Ref value) {
    static const char* const names[] = {"set", "frozenset"};
    for(int i = 0; i < 2; i++) {
        py_Ref type = py_getbuiltin(py_name(names[i]));
        if(type && py_istype(type, tp_type) && py_isinstance(value, py_totype(type))) return true;
    }
    return false;
}

static bool k_is_set_view(py_Ref value) {
    const py_Type* views = pk_current_vm->tp_dict_views;
    return value->type == views[K_KEYS] || value->type == views[K_ITEMS];
}

// `item in container` for a view or an object with `__contains__`
static int k_is_in(py_Ref item, py_Ref container) {
    if(k_is_set_view(container)) return k_view_contains(container, item);
    if(!py_binaryop(container, item, __contains__, 0)) return -1;
    return py_bool(py_retval());
}

// Are all items of `items` in `container`?
static int k_all_in(py_Ref items, py_Ref container) {
    if(!py_iter(items)) return -1;
    py_push(py_retval());
    int found, result = 1;
    while(result == 1 && (found = py_next(py_peek(-1))) != 0) {
        if(found < 0) return -1;
        py_push(py_retval());
        result = k_is_in(py_peek(-1), container);
        if(result < 0) return -1;
        py_pop();
    }
    py_pop();
    return result;
}

static bool k_compare_view(int argc, py_Ref argv, py_Name op) {
    PY_CHECK_ARGC(2);
    py_Ref left = &argv[0], right = &argv[1];
    if(!k_is_set_view(right) && !k_is_set(right)) {
        py_newnotimplemented(py_retval());
        return true;
    }
    if(!py_len(right)) return false;
    py_i64 own = k_view_length(left), other = py_toint(py_retval());
    int result;
    if(op == __lt__) result = own < other;
    else if(op == __le__) result = own <= other;
    else if(op == __gt__) result = own > other;
    else if(op == __ge__) result = own >= other;
    else result = own == other;
    if(result) {
        bool is_superset = op == __gt__ || op == __ge__;
        result = is_superset ? k_all_in(right, left) : k_all_in(left, right);
        if(result < 0) return false;
    }
    py_newbool(py_retval(), op == __ne__ ? !result : result);
    return true;
}

#define K_VIEW_COMPARISON(op)                                                                      \
    static bool view##op(int argc, py_Ref argv) { return k_compare_view(argc, argv, op); }

K_VIEW_COMPARISON(__eq__)
K_VIEW_COMPARISON(__ne__)
K_VIEW_COMPARISON(__lt__)
K_VIEW_COMPARISON(__le__)
K_VIEW_COMPARISON(__gt__)
K_VIEW_COMPARISON(__ge__)

static bool k_push_set(int argc, py_Ref argv) {
    if(!py_call(py_getbuiltin(py_name("set")), argc, argv)) return false;
    py_push(py_retval());
    return true;
}

// Call a method of the set at the top of the stack
static bool k_call_set_method(const char* name, py_Ref argument) {
    if(!py_getattr(py_peek(-1), py_name(name))) return false;
    py_push(py_retval());
    if(!py_call(py_peek(-1), 1, argument)) return false;
    py_pop();
    return true;
}

// Every operand can be any iterable, as long as one of them is a view
static bool k_view_union(py_Ref left, py_Ref right) {
    if(!k_push_set(1, left) || !k_call_set_method("update", right)) return false;
    *py_retval() = *py_peek(-1);
    py_pop();
    return true;
}

static bool k_view_method_of_set(const char* name, py_Ref left, py_Ref right) {
    if(!k_push_set(1, left) || !k_call_set_method(name, right)) return false;
    py_pop();
    return true;
}

static bool k_view_difference(py_Ref left, py_Ref right) {
    return k_view_method_of_set("difference", left, right);
}

// Add the items that are in `view`, or those that are not, to the set at the top of the stack.
// Only these are hashed, since the values of an items view may be unhashable.
static bool k_add_items(py_Ref items, py_Ref view, bool wanted) {
    if(!py_iter(items)) return false;
    py_push(py_retval());
    int found;
    while((found = py_next(py_peek(-1))) == 1) {
        py_push(py_retval());
        int is_in = k_view_contains(view, py_peek(-1));
        if(is_in < 0) return false;
        // [set, iterator, item] -> [set, iterator, item, set]
        if((is_in == 1) == wanted) {
            py_push(py_peek(-3));
            if(!k_call_set_method("add", py_peek(-2))) return false;
            py_pop();
        }
        py_pop();
    }
    if(found < 0) return false;
    py_pop();
    return true;
}

static bool k_view_intersection(py_Ref left, py_Ref right) {
    // look up the items of the smaller operand in the view, so that only results are hashed
    py_Ref view = k_is_set_view(left) ? left : right;
    py_Ref other = view == left ? right : left;
    if(k_is_set_view(other) && k_view_length(other) > k_view_length(view)) {
        py_Ref smaller = view;
        view = other;
        other = smaller;
    }
    if(!k_push_set(0, NULL) || !k_add_items(other, view, true)) return false;
    *py_retval() = *py_peek(-1);
    py_pop();
    return true;
}

static bool k_view_symmetric_difference(py_Ref left, py_Ref right) {
    if(!k_is_set_view(left) || !k_is_set_view(right))
        return k_view_method_of_set("symmetric_difference", left, right);
    if(!k_push_set(0, NULL) || !k_add_items(left, right, false) || !k_add_items(right, left, false))
        return false;
    *py_retval() = *py_peek(-1);
    py_pop();
    return true;
}

#define K_VIEW_OPERATOR(op, reflected, function)                                                   \
    static bool view##op(int argc, py_Ref argv) {                                                  \
        PY_CHECK_ARGC(2);                                                                          \
        return function(&argv[0], &argv[1]);                                                       \
    }                                                                                              \
    static bool view##reflected(int argc, py_Ref argv) {                                           \
        PY_CHECK_ARGC(2);                                                                          \
        return function(&argv[1], &argv[0]);                                                       \
    }

K_VIEW_OPERATOR(__or__, __ror__, k_view_union)
K_VIEW_OPERATOR(__and__, __rand__, k_view_intersection)
K_VIEW_OPERATOR(__sub__, __rsub__, k_view_difference)
K_VIEW_OPERATOR(__xor__, __rxor__, k_view_symmetric_difference)

static bool view_isdisjoint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_iter(&argv[1])) return false;
    py_push(py_retval());
    int found, is_in = 0;
    while(!is_in && (found = py_next(py_peek(-1))) != 0) {
        if(found < 0) return false;
        py_push(py_retval());
        is_in = k_view_contains(argv, py_peek(-1));
        if(is_in < 0) return false;
        py_pop();
    }
    py_pop();
    py_newbool(py_retval(), !is_in);
    return true;
}

static bool view__new__(int argc, py_Ref argv) {
    (void)argc;
    return TypeError("cannot create '%n' instances", pk_typeinfo(py_totype(argv))->name);
}

static bool view__copy__(int argc, py_Ref argv) {
    (void)argc;
    return TypeError("cannot pickle '%t' object", argv->type);
}

static void k_views_register(void) {
    static const char* const names[] = {"dict_keys", "dict_values", "dict_items"};
    static const struct {
        const char* name;
        py_CFunction function;
    } set_methods[] = {
        {"__eq__", view__eq__}, {"__ne__", view__ne__}, {"__lt__", view__lt__},
        {"__le__", view__le__}, {"__gt__", view__gt__}, {"__ge__", view__ge__},
        {"__or__", view__or__}, {"__ror__", view__ror__}, {"__and__", view__and__},
        {"__rand__", view__rand__}, {"__sub__", view__sub__}, {"__rsub__", view__rsub__},
        {"__xor__", view__xor__}, {"__rxor__", view__rxor__}, {"isdisjoint", view_isdisjoint},
    };
    for(int kind = K_KEYS; kind <= K_ITEMS; kind++) {
        py_Type type = pk_newtype(names[kind], tp_object, NULL, NULL, false, true);
        pk_current_vm->tp_dict_views[kind] = type;
        py_bindmagic(type, __new__, view__new__);
        py_bindmagic(type, __iter__, view__iter__);
        py_bindmagic(type, __len__, view__len__);
        py_bindmagic(type, __repr__, view__repr__);
        py_bindmethod(type, "__reversed__", view__reversed__);
        py_bindmethod(type, "__copy__", view__copy__);
        py_bindmethod(type, "__deepcopy__", view__copy__);
        if(kind == K_VALUES) continue;
        py_bindmagic(type, __contains__, view__contains__);
        for(int i = 0; i < (int)(sizeof(set_methods) / sizeof(set_methods[0])); i++)
            py_bindmagic(type, py_name(set_methods[i].name), set_methods[i].function);
        py_setdict(py_tpobject(type), __hash__, py_None());
    }
}
