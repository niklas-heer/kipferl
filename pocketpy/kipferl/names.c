// `__dict__`, vars() and globals(): a view of the names of an object that behaves like a dict.
// Included by vendor/pocketpy.c.

static void k_names_to_dict(py_Ref names, py_Ref out) {
    const NameDict* dict = PyObject__dict(py_getslot(names, 0)->_obj);
    py_TValue copy;
    py_newdict(&copy);
    for(int i = 0; i < dict->used; i++) {
        NameDict_KV* kv = &dict->items[i];
        if(kv->key == NULL) continue;
        if(!py_dict_setitem(&copy, py_name2ref(kv->key), &kv->value)) c11__unreachable();
    }
    *out = copy;
}

static bool namedict__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_Ref object = py_getslot(argv, 0);
    // an object that holds its own names prints them once
    if(object->_obj->gc_marked & 0b100) {
        py_newstr(py_retval(), "{...}");
        return true;
    }
    py_StackRef dict = py_pushtmp();
    k_names_to_dict(argv, dict);
    object->_obj->gc_marked |= 0b100;
    bool ok = py_repr(dict);
    object->_obj->gc_marked &= (uint8_t)~0b100;
    if(!ok) return false;
    py_pop();
    if(object->type == tp_type) {
        py_TValue text = *py_retval();
        py_push(&text);
        py_newfstr(py_retval(), "mappingproxy(%v)", py_tosv(&text));
        py_pop();
    }
    return true;
}

static bool namedict__eq__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(argv[1].type != tp_namedict && !py_isdict(&argv[1])) {
        py_newnotimplemented(py_retval());
        return true;
    }
    py_StackRef own = py_pushtmp();
    k_names_to_dict(&argv[0], own);
    py_StackRef other = py_pushtmp();
    if(argv[1].type == tp_namedict) {
        k_names_to_dict(&argv[1], other);
    } else {
        *other = argv[1];
    }
    if(!py_eq(own, other)) return false;
    py_shrink(2);
    return true;
}

static bool namedict_copy(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    k_names_to_dict(argv, py_retval());
    return true;
}

static bool namedict__or__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(argv[1].type != tp_namedict && !py_isdict(&argv[1])) {
        py_newnotimplemented(py_retval());
        return true;
    }
    py_StackRef dict = py_pushtmp();
    k_names_to_dict(argv, dict);
    if(!pk_dict_update_from(dict, &argv[1])) return false;
    *py_retval() = *dict;
    py_pop();
    return true;
}

// The names of a class are a mappingproxy, which has no methods that change it
static bool k_is_dict_of_names(py_Ref names, const char* method) {
    if(py_getslot(names, 0)->type != tp_type) return true;
    return py_exception(tp_AttributeError, "'mappingproxy' object has no attribute '%s'", method);
}

static bool namedict_pop(int argc, py_Ref argv) {
    if(!k_is_dict_of_names(argv, "pop")) return false;
    if(argc < 2) return TypeError("pop expected at least 1 argument, got 0");
    if(argc > 3) return TypeError("pop expected at most 2 arguments, got %d", argc - 1);
    py_Ref object = py_getslot(argv, 0);
    py_Ref found = py_isstr(&argv[1]) ? py_getdict(object, py_namev(py_tosv(&argv[1]))) : NULL;
    if(found == NULL) {
        if(argc == 2) return KeyError(&argv[1]);
        *py_retval() = argv[2];
        return true;
    }
    *py_retval() = *found;
    py_deldict(object, py_namev(py_tosv(&argv[1])));
    return true;
}

static bool namedict_setdefault(int argc, py_Ref argv) {
    if(!k_is_dict_of_names(argv, "setdefault")) return false;
    if(argc < 2 || argc > 3) return TypeError("setdefault expected 1 or 2 arguments, got %d", argc - 1);
    PY_CHECK_ARG_TYPE(1, tp_str);
    py_Ref object = py_getslot(argv, 0);
    py_Name name = py_namev(py_tosv(&argv[1]));
    py_Ref found = py_getdict(object, name);
    *py_retval() = found ? *found : argc == 3 ? argv[2] : *py_None();
    if(!found) {
        py_TValue value = *py_retval();
        py_setdict(object, name, &value);
    }
    return true;
}

static bool k_names_set(py_Ref key, py_Ref value, void* object) {
    if(!py_isstr(key)) return TypeError("attribute names must be strings, not '%t'", key->type);
    py_setdict(object, py_namev(py_tosv(key)), value);
    return true;
}

// update(self, *args, **kwargs)
static bool namedict_update(int argc, py_Ref argv) {
    if(!k_is_dict_of_names(argv, "update")) return false;
    int count = py_tuple_len(&argv[1]);
    if(count > 1) return TypeError("update expected at most 1 argument, got %d", count);
    py_StackRef added = py_pushtmp();
    py_newdict(added);
    if(count == 1 && !pk_dict_update_from(added, py_tuple_getitem(&argv[1], 0))) return false;
    if(!pk_dict_update_from(added, &argv[2])) return false;
    if(!py_dict_apply(added, k_names_set, py_getslot(argv, 0))) return false;
    py_pop();
    py_newnone(py_retval());
    return true;
}

static void k_names_register(py_Type type) {
    py_bindmagic(type, __repr__, namedict__repr__);
    py_bindmagic(type, __eq__, namedict__eq__);
    py_bindmagic(type, __or__, namedict__or__);
    py_bindmethod(type, "copy", namedict_copy);
    py_bindmethod(type, "pop", namedict_pop);
    py_bindmethod(type, "setdefault", namedict_setdefault);
}
