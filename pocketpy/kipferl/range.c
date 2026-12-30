// What a range prints, equals and contains. Included by vendor/pocketpy.c.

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

/************ a range as a sequence ************/

static bool k_range_overflow(void) {
    return py_exception(pk_current_vm->tp_OverflowError,
                        "Python int too large to convert to C ssize_t");
}

static bool k_range_signed_length(const Range* self, py_i64* length) {
    uint64_t count = k_range_length(self);
    if(count > INT64_MAX) return k_range_overflow();
    *length = (py_i64)count;
    return true;
}

static bool range__len__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_i64 length = 0;
    if(!k_range_signed_length(py_touserdata(argv), &length)) return false;
    py_newint(py_retval(), length);
    return true;
}

static bool range__bool__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_newbool(py_retval(), k_range_length(py_touserdata(argv)) > 0);
    return true;
}

// The number at `index`, which is inside the range or one step beyond an end
static bool k_range_number(const Range* self, py_i64 index, py_i64* number) {
    py_i64 distance;
    if(!__builtin_mul_overflow(index, self->step, &distance) &&
       !__builtin_add_overflow(self->start, distance, number)) {
        return true;
    }
    // an end that no 64-bit number can name; the range stops before it
    *number = (index < 0) == (self->step < 0) ? INT64_MAX : INT64_MIN;
    return false;
}

static void k_new_range(py_Ref out, py_i64 start, py_i64 stop, py_i64 step) {
    Range* range = py_newobject(out, tp_range, 0, sizeof(Range));
    *range = (Range){start, stop, step};
}

static bool range__getitem__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    const Range self = *(Range*)py_touserdata(argv);
    py_i64 length = 0, index;
    if(argv[1].type == tp_slice) {
        py_i64 start, stop, step;
        if(!k_slice_numbers(&argv[1], &start, &stop, &step)) return false;
        if(!k_range_signed_length(&self, &length)) return false;
        py_i64* bounds[2] = {&start, &stop};
        for(int i = 0; i < 2; i++) {
            if(*bounds[i] < 0) *bounds[i] = c11__max(*bounds[i] + length, step > 0 ? 0 : -1);
            *bounds[i] = c11__min(*bounds[i], step > 0 ? length : length - 1);
        }
        py_i64 first, last, by;
        k_range_number(&self, start, &first);
        k_range_number(&self, stop, &last);
        if(__builtin_mul_overflow(self.step, step, &by)) {
            return k_range_overflow();
        }
        k_new_range(py_retval(), first, last, by);
        return true;
    }
    int found = k_to_index(&argv[1], &index);
    if(found == 0) {
        return TypeError("range indices must be integers or slices, not %t", argv[1].type);
    }
    if(found != 1) return false;
    if(!k_range_signed_length(&self, &length)) return false;
    if(index < 0) index += length;
    if(index < 0 || index >= length) return IndexError("range object index out of range");
    k_range_number(&self, index, &index);
    py_newint(py_retval(), index);
    return true;
}

// The position of a whole number, or -1
static py_i64 k_range_position(const Range* self, py_i64 number) {
    uint64_t distance, step;
    if(self->step > 0) {
        if(number < self->start || number >= self->stop) return -1;
        distance = (uint64_t)number - (uint64_t)self->start;
        step = (uint64_t)self->step;
    } else {
        if(number > self->start || number <= self->stop) return -1;
        distance = (uint64_t)self->start - (uint64_t)number;
        step = 0 - (uint64_t)self->step;
    }
    return distance % step == 0 ? (py_i64)(distance / step) : -1;
}

// Look for a value of any type. Gives the first position, or how often it occurs.
static bool k_range_search(py_Ref range, py_Ref value, bool count, py_i64* result) {
    const Range self = *(Range*)py_touserdata(range);
    *result = count ? 0 : -1;
    if(value->type == tp_int || value->type == tp_bool) {
        py_i64 number = value->type == tp_int ? value->_i64 : py_tobool(value);
        py_i64 position = k_range_position(&self, number);
        *result = count ? position >= 0 : position;
        return true;
    }
    uint64_t length = k_range_length(&self);
    for(uint64_t i = 0; i < length; i++) {
        py_TValue number;
        py_newint(&number, self.start + (py_i64)i * self.step);
        int equal = py_equal(&number, value);
        if(equal < 0) return false;
        if(!equal) continue;
        if(!count) {
            *result = (py_i64)i;
            return true;
        }
        ++*result;
    }
    return true;
}

static bool range__contains__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_i64 position;
    if(!k_range_search(&argv[0], &argv[1], false, &position)) return false;
    py_newbool(py_retval(), position >= 0);
    return true;
}

static bool range_index(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_i64 position;
    if(!k_range_search(&argv[0], &argv[1], false, &position)) return false;
    if(position < 0) {
        if(argv[1].type == tp_int) return ValueError("%i is not in range", argv[1]._i64);
        if(argv[1].type == tp_bool) {
            return ValueError("%s is not in range", py_tobool(&argv[1]) ? "True" : "False");
        }
        return ValueError("sequence.index(x): x not in sequence");
    }
    py_newint(py_retval(), position);
    return true;
}

static bool range_count(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    py_i64 count;
    if(!k_range_search(&argv[0], &argv[1], true, &count)) return false;
    py_newint(py_retval(), count);
    return true;
}

static bool range__reversed__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    const Range self = *(Range*)py_touserdata(argv);
    uint64_t length = k_range_length(&self);
    py_StackRef range = py_pushtmp();
    if(length == 0) {
        k_new_range(range, 0, 0, 1);
    } else if(self.step == INT64_MIN) {
        k_new_range(range, self.start, self.start + 1, 1);  // the step allows one number only
    } else {
        py_i64 last = (py_i64)((uint64_t)self.start + (length - 1) * (uint64_t)self.step);
        py_i64 end;
        if(__builtin_sub_overflow(self.start, self.step, &end)) {
            end = self.step > 0 ? INT64_MIN : INT64_MAX;
        }
        k_new_range(range, last, end, -self.step);
    }
    bool ok = py_tpcall(tp_range_iterator, 1, range);
    if(ok) py_pop();
    return ok;
}

static bool range_start(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_newint(py_retval(), ((Range*)py_touserdata(argv))->start);
    return true;
}

static bool range_stop(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_newint(py_retval(), ((Range*)py_touserdata(argv))->stop);
    return true;
}

static bool range_step(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_newint(py_retval(), ((Range*)py_touserdata(argv))->step);
    return true;
}

static void k_range_register(py_Type type) {
    py_bindmagic(type, __repr__, range__repr__);
    py_bindmagic(type, __eq__, range__eq__);
    py_bindmagic(type, __hash__, range__hash__);
    py_bindmagic(type, __len__, range__len__);
    py_bindmagic(type, __bool__, range__bool__);
    py_bindmagic(type, __getitem__, range__getitem__);
    py_bindmagic(type, __contains__, range__contains__);
    py_bindmethod(type, "__reversed__", range__reversed__);
    py_bindmethod(type, "index", range_index);
    py_bindmethod(type, "count", range_count);
    py_bindproperty(type, "start", range_start, NULL);
    py_bindproperty(type, "stop", range_stop, NULL);
    py_bindproperty(type, "step", range_step, NULL);
}
