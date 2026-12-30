// Slices of a list that are assigned or deleted, and what lists and tuples have in common.
// Included by vendor/pocketpy.c.

// How many items a slice covers, after k_slice_adjust()
static int k_slice_count(int start, int stop, int step) {
    if(step > 0) return start < stop ? (stop - start - 1) / step + 1 : 0;
    return start > stop ? (start - stop - 1) / -step + 1 : 0;
}

// Put `count` items in place of those from `start` to `stop`. `items` must not be this list.
static void k_list_replace(List* self, int start, int stop, const py_TValue* items, int count) {
    if(count > INT32_MAX - self->length) c11__abort("a list has too many items");
    int length = self->length - (stop - start) + count;
    c11_vector__reserve(self, length);
    py_TValue* data = self->data;
    memmove(&data[start + count], &data[stop], (size_t)(self->length - stop) * sizeof(py_TValue));
    if(count) memcpy(&data[start], items, (size_t)count * sizeof(py_TValue));
    self->length = length;
}

// list[slice] = value
static bool k_list_assign_slice(py_Ref list, py_Ref slice, py_Ref value) {
    List* self = py_touserdata(list);
    int start, stop, step;
    if(!k_slice_unpack(slice, &start, &stop, &step)) return false;

    // a copy of the items, because making it may run code and the list may be its own source
    py_StackRef items = py_pushtmp();
    if(!py_tpcall(tp_list, 1, value)) {
        if(py_tpfindmagic(value->type, __iter__) || !py_matchexc(tp_TypeError)) return false;
        py_clearexc(NULL);
        return TypeError("must assign iterable to extended slice");
    }
    *items = *py_retval();
    int count = py_list_len(items);

    bool is_plain = step == 1;
    k_slice_adjust(self->length, &start, &stop, &step);
    if(is_plain) {
        k_list_replace(self, start, c11__max(start, stop), py_list_data(items), count);
    } else {
        int wanted = k_slice_count(start, stop, step);
        if(count != wanted) {
            return ValueError("attempt to assign sequence of size %d to extended slice of size %d",
                              count,
                              wanted);
        }
        for(int i = 0; i < count; i++)
            c11__setitem(py_TValue, self, start + i * step, *py_list_getitem(items, i));
    }
    py_pop();
    return true;
}

// del list[slice]
static bool k_list_delete_slice(py_Ref list, py_Ref slice) {
    List* self = py_touserdata(list);
    int start, stop, step;
    if(!k_slice_unpack(slice, &start, &stop, &step)) return false;
    k_slice_adjust(self->length, &start, &stop, &step);
    int count = k_slice_count(start, stop, step);
    if(count == 0) return true;
    if(step < 0) {
        start += (count - 1) * step;
        step = -step;
    }
    py_TValue* data = self->data;
    int kept = start;
    for(int i = start, next = start; i < self->length; i++) {
        if(i == next && count > 0) {
            count--;
            next += step;
        } else {
            data[kept++] = data[i];
        }
    }
    self->length = kept;
    return true;
}

/************ lists and tuples ************/

// The items of a list or tuple
static py_TValue* k_sequence_items(py_Ref self, int* length) {
    if(self->type == tp_list) {
        *length = py_list_len(self);
        return py_list_data(self);
    }
    *length = py_tuple_len(self);
    return py_tuple_data(self);
}

// A new list or tuple with `length` items to fill in, as the return value
static py_TValue* k_new_sequence(py_Type type, int length) {
    if(type == tp_tuple) return py_newtuple(py_retval(), length);
    py_newlistn(py_retval(), length);
    return py_list_data(py_retval());
}

static bool k_tuple__add__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(argv[1].type != tp_tuple) {
        py_newnotimplemented(py_retval());
        return true;
    }
    int left = py_tuple_len(&argv[0]), right = py_tuple_len(&argv[1]);
    if(left == 0 || right == 0) {
        py_assign(py_retval(), left == 0 ? &argv[1] : &argv[0]);
        return true;
    }
    if(!k_check_memory(((int64_t)left + right) * (int64_t)sizeof(py_TValue), "joined tuple")) {
        return false;
    }
    py_TValue* items = k_new_sequence(tp_tuple, left + right);
    memcpy(items, py_tuple_data(&argv[0]), (size_t)left * sizeof(py_TValue));
    memcpy(items + left, py_tuple_data(&argv[1]), (size_t)right * sizeof(py_TValue));
    return true;
}

static bool k_sequence__mul__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_i64 count;
    int found = k_to_index(&argv[1], &count);
    if(found < 0) return false;
    if(found == 0) {
        py_newnotimplemented(py_retval());
        return true;
    }
    int length;
    k_sequence_items(argv, &length);
    if(count <= 0 || length == 0) count = 0;
    else if(!k_check_list_size(count, length)) return false;
    py_TValue* items = k_new_sequence(argv->type, (int)count * length);
    const py_TValue* source = k_sequence_items(argv, &length);
    for(int i = 0; i < count; i++)
        memcpy(items + i * length, source, (size_t)length * sizeof(py_TValue));
    return true;
}

// A position argument of index(), clamped to the items
static bool k_list_position(py_Ref value, int length, int* out) {
    py_i64 position;
    int found = k_to_index(value, &position);
    if(found == 0) {
        return TypeError("slice indices must be integers or have an __index__ method");
    }
    if(found < 0) return false;
    if(position < 0) position += length;
    *out = position < 0 ? 0 : k_clamp_index(position);
    return true;
}

// Comparing two items may change the list, so its length is read again for each of them.
static bool k_list_index(int argc, py_Ref argv) {
    if(argc < 2) return TypeError("index expected at least 1 argument, got 0");
    if(argc > 4) return TypeError("index expected at most 3 arguments, got %d", argc - 1);
    int start = 0, stop = INT_MAX;
    if(argc > 2 && !k_list_position(&argv[2], py_list_len(argv), &start)) return false;
    if(argc > 3 && !k_list_position(&argv[3], py_list_len(argv), &stop)) return false;
    for(int i = start; i < stop && i < py_list_len(argv); i++) {
        int res = py_equal(py_list_getitem(argv, i), &argv[1]);
        if(res < 0) return false;
        if(res) {
            py_newint(py_retval(), i);
            return true;
        }
    }
    if(!py_repr(&argv[1])) return false;
    return ValueError("%v is not in list", py_tosv(py_retval()));
}

static bool k_list_count(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    int count = 0;
    for(int i = 0; i < py_list_len(argv); i++) {
        int res = py_equal(py_list_getitem(argv, i), &argv[1]);
        if(res < 0) return false;
        count += res;
    }
    py_newint(py_retval(), count);
    return true;
}

/************ reversed(list) ************/

// It reads the list at every step, and the end is final.
static bool list_reverseiterator__next__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    list_iterator* self = py_touserdata(argv);
    if(self->index < 0 || self->index >= self->vec->length) {
        self->index = -1;
        return StopIteration();
    }
    *py_retval() = *c11__at(py_TValue, self->vec, self->index);
    self->index--;
    return true;
}

static bool list__reversed__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    list_iterator* self = py_newobject(py_retval(),
                                       pk_current_vm->tp_list_reverseiterator,
                                       1,
                                       sizeof(list_iterator));
    self->vec = py_touserdata(argv);
    self->index = self->vec->length - 1;
    py_setslot(py_retval(), 0, argv);  // keep a reference to the list
    return true;
}

/************ __length_hint__ of the iterators ************/

static bool k_give_length(py_i64 length) {
    py_newint(py_retval(), length > 0 ? length : 0);
    return true;
}

static bool k_list_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    list_iterator* self = py_touserdata(argv);
    return k_give_length((py_i64)self->vec->length - self->index);
}

static bool k_list_reverse_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    list_iterator* self = py_touserdata(argv);
    return k_give_length(self->index < self->vec->length ? (py_i64)self->index + 1 : 0);
}

static bool k_tuple_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    tuple_iterator* self = py_touserdata(argv);
    return k_give_length(self->length - self->index);
}

static bool k_str_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    int size, count = 0;
    const char* data = py_tostrn(py_getslot(argv, 0), &size);
    for(int i = *(int*)py_touserdata(argv); i < size; i += k_utf8_size(data + i, size - i)) count++;
    return k_give_length(count);
}

static bool k_bytes_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    int size;
    py_tobytes(py_getslot(argv, 0), &size);
    return k_give_length(size - *(int*)py_touserdata(argv));
}

static bool k_range_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    RangeIterator* self = py_touserdata(argv);
    Range rest = self->range;
    rest.start = self->current;
    return k_give_length(k_range_length(&rest));
}

static bool k_dict_hint(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    DictIterator rest = *(DictIterator*)py_touserdata(argv);
    int count = 0;
    if(rest.dict != NULL && !DictIterator__modified(&rest)) {
        while(DictIterator__next(&rest)) count++;
    }
    return k_give_length(count);
}

static void k_bind_length_hints(void) {
    py_bindmethod(tp_list_iterator, "__length_hint__", k_list_hint);
    py_bindmethod(tp_tuple_iterator, "__length_hint__", k_tuple_hint);
    py_bindmethod(tp_str_iterator, "__length_hint__", k_str_hint);
    py_bindmethod(tp_bytes_iterator, "__length_hint__", k_bytes_hint);
    py_bindmethod(tp_range_iterator, "__length_hint__", k_range_hint);
    py_bindmethod(tp_dict_iterator, "__length_hint__", k_dict_hint);
}

static void k_list_reverseiterator_register(void) {
    py_Type type = pk_newtype("list_reverseiterator", tp_object, NULL, NULL, false, true);
    pk_current_vm->tp_list_reverseiterator = type;
    py_bindmagic(type, __iter__, pk_wrapper__self);
    py_bindmagic(type, __next__, list_reverseiterator__next__);
    py_bindmethod(type, "__length_hint__", k_list_reverse_hint);
    k_bind_length_hints();
}
