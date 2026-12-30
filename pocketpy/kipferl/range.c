// What a range prints and equals. Included by vendor/pocketpy.c.

#include <inttypes.h>

static uint64_t k_range_length(const Range* self) {
    uint64_t start = (uint64_t)self->start, stop = (uint64_t)self->stop;
    if(self->step > 0) {
        return self->start < self->stop ? (stop - 1 - start) / (uint64_t)self->step + 1 : 0;
    }
    return self->start > self->stop ? (start - 1 - stop) / (0 - (uint64_t)self->step) + 1 : 0;
}

static bool range__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Range* self = py_touserdata(argv);
    char text[80];
    if(self->step == 1) {
        snprintf(text, sizeof(text), "range(%" PRId64 ", %" PRId64 ")", self->start, self->stop);
    } else {
        snprintf(text, sizeof(text), "range(%" PRId64 ", %" PRId64 ", %" PRId64 ")", self->start,
                 self->stop, self->step);
    }
    py_newstr(py_retval(), text);
    return true;
}

// Two ranges are equal if they give the same numbers
static bool range__eq__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!py_istype(&argv[1], tp_range)) {
        py_newnotimplemented(py_retval());
        return true;
    }
    Range* a = py_touserdata(&argv[0]);
    Range* b = py_touserdata(&argv[1]);
    uint64_t length = k_range_length(a);
    bool equal = length == k_range_length(b);
    if(equal && length > 0) equal = a->start == b->start && (length == 1 || a->step == b->step);
    py_newbool(py_retval(), equal);
    return true;
}

static bool range__hash__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    Range* self = py_touserdata(argv);
    uint64_t length = k_range_length(self);
    py_Ref key = py_newtuple(py_pushtmp(), 3);
    py_newint(&key[0], (py_i64)length);
    if(length > 0) py_newint(&key[1], self->start);
    else py_newnone(&key[1]);
    if(length > 1) py_newint(&key[2], self->step);
    else py_newnone(&key[2]);
    int64_t hash;
    bool ok = py_hash(py_peek(-1), &hash);
    py_pop();
    if(ok) py_newint(py_retval(), hash);
    return ok;
}

static void k_range_register(py_Type type) {
    py_bindmagic(type, __repr__, range__repr__);
    py_bindmagic(type, __eq__, range__eq__);
    py_bindmagic(type, __hash__, range__hash__);
}
