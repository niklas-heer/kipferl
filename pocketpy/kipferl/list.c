// Slices of a list that are assigned or deleted. Included by vendor/pocketpy.c.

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
