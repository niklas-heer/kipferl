// list.sort(). Included by vendor/pocketpy.c.
//
// The list is empty while it is sorted, like in CPython. A key function or a comparison may then
// change the list without freeing the items that the sort still uses.

typedef struct KSortPair {
    py_TValue key;
    py_TValue value;
} KSortPair;

// The key comes first in a pair, so this compares plain items and pairs.
static int k_sort_less(const void* a, const void* b, void* extra) {
    (void)extra;
    return py_less((py_Ref)a, (py_Ref)b);
}

// Sort `values` by key(value). Both lists are on the stack, so the garbage collector sees them.
// Sorting the reversed list keeps the order of equal items in a descending sort.
static bool k_sort_keyed(List* values, List* keys, py_Ref key, bool reverse) {
    int length = values->length;
    for(int i = 0; i < length; i++) {
        if(!py_call(key, 1, c11__at(py_TValue, values, i))) return false;
        c11_vector__push(py_TValue, keys, *py_retval());
    }
    KSortPair* pairs = PK_MALLOC((size_t)length * sizeof(KSortPair));
    for(int i = 0; i < length; i++) {
        int from = reverse ? length - 1 - i : i;
        pairs[i].key = c11__getitem(py_TValue, keys, from);
        pairs[i].value = c11__getitem(py_TValue, values, from);
    }
    bool ok = c11__stable_sort(pairs, length, sizeof(KSortPair), k_sort_less, NULL);
    for(int i = 0; ok && i < length; i++)
        c11__setitem(py_TValue, values, reverse ? length - 1 - i : i, pairs[i].value);
    PK_FREE(pairs);
    return ok;
}

// list.sort(self, key=None, reverse=False)
static bool list_sort(int argc, py_Ref argv) {
    PY_CHECK_ARGC(3);
    int reverse = py_bool(&argv[2]);
    if(reverse == -1) return false;
    List* self = py_touserdata(&argv[0]);
    py_StackRef rooted = py_pushtmp();
    py_newlist(rooted);
    py_StackRef keys = py_pushtmp();
    py_newlist(keys);
    List* values = py_touserdata(rooted);

    List empty = *values;
    *values = *self;
    *self = empty;

    bool ok;
    if(py_isnone(&argv[1])) {
        if(reverse) c11__reverse(py_TValue, values);
        ok = c11__stable_sort(values->data, values->length, sizeof(py_TValue), k_sort_less, NULL);
        if(reverse) c11__reverse(py_TValue, values);
    } else {
        ok = k_sort_keyed(values, py_touserdata(keys), &argv[1], reverse);
    }

    bool changed = self->length != 0;
    List other = *self;
    *self = *values;
    *values = other;
    if(!ok) return false;
    if(changed) return ValueError("list modified during sort");
    py_shrink(2);
    py_newnone(py_retval());
    return true;
}
