// Positions in text. Strings are stored as UTF-8, but Python counts characters (code points), so
// every position and width that a program sees is converted here. Included by vendor/pocketpy.c.

#include <limits.h>

// Text of a program that C code reads. It may contain the character NUL, which strchr() finds in
// every set of characters and strcmp() takes for the end.

static bool k_is_one_of(char c, const char* characters) { return c && strchr(characters, c); }

static bool k_has_nul(py_Ref text) {
    c11_sv sv = py_tosv(text);
    return memchr(sv.data, 0, (size_t)sv.size) != NULL;
}

static bool k_check_no_nul(py_Ref text) {
    return !k_has_nul(text) || ValueError("embedded null character");
}

static bool k_check_source(py_Ref text) {
    if(!k_has_nul(text)) return true;
    return py_exception(tp_SyntaxError, "source code string cannot contain null bytes");
}

// Numbers that say where: indexes, slice bounds, widths and counts

// The number in `value`, which may be an int, a bool or an object with `__index__`. Gives 1, 0 if
// `value` is not such a number (nothing is raised), or -1 if `__index__` raised.
static int k_to_index(py_Ref value, py_i64* index) {
    if(value->type == tp_int) {
        *index = value->_i64;
        return 1;
    }
    if(value->type == tp_bool) {
        *index = py_tobool(value);
        return 1;
    }
    py_Ref method = py_tpfindmagic(value->type, py_name("__index__"));
    if(!method) return 0;
    if(!py_call(method, 1, value)) return -1;
    if(!py_istype(py_retval(), tp_int) && !py_istype(py_retval(), tp_bool)) {
        TypeError("__index__ returned non-int (type %t)", py_retval()->type);
        return -1;
    }
    return k_to_index(py_retval(), index);
}

// A width or count argument
static bool k_check_index(py_Ref value, py_i64* index) {
    int found = k_to_index(value, index);
    if(found == 0) TypeError("'%t' object cannot be interpreted as an integer", value->type);
    return found == 1;
}

// Lengths fit an int. A number beyond that means "past the end" on its side: INT_MIN stays
// negative when a length is added.
static int k_clamp_index(py_i64 index) {
    if(index > INT_MAX) return INT_MAX;
    if(index < INT_MIN) return INT_MIN;
    return (int)index;
}

// The subscript of `kind[value]`
static bool k_check_subscript(py_Ref value, const char* kind, int* index) {
    py_i64 number;
    int found = k_to_index(value, &number);
    if(found == 0) TypeError("%s indices must be integers or slices, not %t", kind, value->type);
    if(found != 1) return false;
    *index = k_clamp_index(number);
    return true;
}

// The numbers of a slice in the order in which CPython asks for them. A bound that is not given is
// the end where the slice starts or stops.
static bool k_slice_numbers(py_Ref slice, py_i64* start, py_i64* stop, py_i64* step) {
    py_i64* numbers[3] = {start, stop, step};
    static const int order[3] = {2, 0, 1};
    *step = 1;
    for(int i = 0; i < 3; i++) {
        py_Ref bound = py_getslot(slice, order[i]);
        if(!py_isnone(bound)) {
            int found = k_to_index(bound, numbers[order[i]]);
            if(found == 0) {
                TypeError("slice indices must be integers or None or have an __index__ method");
            }
            if(found != 1) return false;
        } else if(i > 0) {
            // INT64_MIN stays negative when a length is added
            bool low = (order[i] == 0) == (*step > 0);
            *numbers[order[i]] = !low ? INT64_MAX : *step > 0 ? 0 : INT64_MIN;
        }
        if(*step == 0) return ValueError("slice step cannot be zero");
    }
    return true;
}

// The bounds of a slice before the length is known, because `__index__` may change a list
static bool k_slice_unpack(py_Ref slice, int* start, int* stop, int* step) {
    py_i64 numbers[3];
    if(!k_slice_numbers(slice, &numbers[0], &numbers[1], &numbers[2])) return false;
    *start = k_clamp_index(numbers[0]);
    *stop = k_clamp_index(numbers[1]);
    *step = k_clamp_index(numbers[2]);
    return true;
}

static void k_slice_adjust(int length, int* start, int* stop, int* step) {
    int lowest = *step > 0 ? 0 : -1;
    int highest = *step > 0 ? length : length - 1;
    int* bounds[2] = {start, stop};
    for(int i = 0; i < 2; i++) {
        if(*bounds[i] < 0) *bounds[i] += length;
        if(*bounds[i] < lowest) *bounds[i] = lowest;
        if(*bounds[i] > highest) *bounds[i] = highest;
    }
    // a step over everything ends the loop, and cannot overflow when it is added
    int most = c11__max(length, 1);
    if(*step > most) *step = most;
    if(*step < -most) *step = -most;
}

// UTF-8

static inline bool k_utf8_continues(char byte) { return (byte & 0xC0) == 0x80; }

// The number of characters that start in these eight bytes
static inline int k_utf8_count8(const char* data) {
    const uint64_t ones = 0x0101010101010101ULL;
    uint64_t word;
    memcpy(&word, data, 8);
    uint64_t continues = (word >> 7) & (~word >> 6) & ones;  // bytes of the form 10xxxxxx
    return 8 - (int)((continues * ones) >> 56);
}

static int k_utf8_count(const char* data, int size) {
    int count = 0, i = 0;
    for(; size - i >= 8; i += 8)
        count += k_utf8_count8(data + i);
    for(; i < size; i++)
        count += !k_utf8_continues(data[i]);
    return count;
}

// The byte where character `index` starts. The end counts as a position; -1 is beyond it.
static int k_utf8_offset(const char* data, int size, int index) {
    int i = 0;
    while(size - i >= 8) {
        int count = k_utf8_count8(data + i);
        if(index < count) break;
        index -= count;
        i += 8;
    }
    for(; i < size; i++) {
        if(!k_utf8_continues(data[i]) && index-- == 0) return i;
    }
    return index == 0 ? size : -1;
}

// The size of the character at the start of `data`, also when the text is not valid UTF-8
static int k_utf8_size(const char* data, int size) {
    int length = 1;
    while(length < size && k_utf8_continues(data[length]))
        length++;
    return length;
}

static bool k_str_getitem(py_Ref self, py_Ref key) {
    c11_sv text = py_tosv(self);
    if(key->type != tp_slice) {
        py_i64 number;
        int found = k_to_index(key, &number);
        if(found == 0) TypeError("string indices must be integers, not '%t'", key->type);
        if(found != 1) return false;
        int index = k_clamp_index(number);
        if(index < 0) index += k_utf8_count(text.data, text.size);
        int start = index < 0 ? -1 : k_utf8_offset(text.data, text.size, index);
        if(start < 0 || start == text.size) return IndexError("string index out of range");
        int size = k_utf8_size(text.data + start, text.size - start);
        py_newstrv(py_retval(), (c11_sv){text.data + start, size});
        return true;
    }

    int start, stop, step;
    if(!k_slice_unpack(key, &start, &stop, &step)) return false;
    int length = k_utf8_count(text.data, text.size);
    k_slice_adjust(length, &start, &stop, &step);
    if(step > 0 ? start >= stop : start <= stop) {
        py_newstr(py_retval(), "");
        return true;
    }
    bool ascii = length == text.size;
    int i = ascii ? start : k_utf8_offset(text.data, text.size, start);
    if(step == 1) {
        const char* data = text.data + i;
        int size = ascii ? stop - start : k_utf8_offset(data, text.size - i, stop - start);
        if(size == text.size) py_assign(py_retval(), self);
        else py_newstrv(py_retval(), (c11_sv){data, size});
        return true;
    }
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    for(int64_t index = start; step > 0 ? index < stop : index > stop; index += step) {
        int size = ascii ? 1 : k_utf8_size(text.data + i, text.size - i);
        c11_sbuf__write_sv(&buf, (c11_sv){text.data + i, size});
        if(ascii) {
            i += step;
        } else if(step > 0) {
            int next = k_utf8_offset(text.data + i, text.size - i, step);
            if(next < 0) break;
            i += next;
        } else {
            for(int left = -step; left > 0 && i > 0; left--) {
                i--;
                while(i > 0 && k_utf8_continues(text.data[i]))
                    i--;
            }
        }
    }
    return c11_sbuf__py_submit(&buf, py_retval());
}

// Searching

// The first byte position of `part` in text[start:stop], or -1
static int k_find_bytes(c11_sv text, c11_sv part, int start, int stop) {
    if(part.size == 0) return start;
    while(stop - start >= part.size) {
        const char* found = memchr(text.data + start, part.data[0], stop - start - part.size + 1);
        if(!found) return -1;
        start = (int)(found - text.data);
        if(memcmp(found, part.data, part.size) == 0) return start;
        start++;
    }
    return -1;
}

static int k_rfind_bytes(c11_sv text, c11_sv part, int start, int stop) {
    for(int i = stop - part.size; i >= start; i--) {
        if(memcmp(text.data + i, part.data, part.size) == 0) return i;
    }
    return -1;
}

// The bytes of text[start:stop] for the optional arguments argv[2] and argv[3]. `first` is the
// number of the first character. Without such a part (start is past stop or the end), found is
// false: not even the empty string is there.
typedef struct {
    int first, start, stop;
    bool found;
} k_TextRange;

static bool k_text_range(c11_sv text, int argc, py_Ref argv, k_TextRange* range) {
    py_i64 bounds[2] = {0, INT_MAX};
    for(int i = 2; i < argc; i++) {
        if(py_isnone(&argv[i])) continue;
        int found = k_to_index(&argv[i], &bounds[i - 2]);
        if(found == 0) {
            TypeError("slice indices must be integers or None or have an __index__ method");
        }
        if(found != 1) return false;
    }
    int start = k_clamp_index(bounds[0]), stop = k_clamp_index(bounds[1]);
    if(start < 0 || stop < 0) {
        int length = k_utf8_count(text.data, text.size);
        if(start < 0) start = c11__max(start + length, 0);
        if(stop < 0) stop = c11__max(stop + length, 0);
    }
    range->first = start;
    range->start = k_utf8_offset(text.data, text.size, start);
    range->stop = stop >= text.size ? text.size : k_utf8_offset(text.data, text.size, stop);
    if(range->stop < 0) range->stop = text.size;
    range->found = range->start >= 0 && range->start <= range->stop;
    return true;
}

static bool k_check_search(const char* name, int argc) {
    if(argc < 2) return TypeError("%s() takes at least 1 argument (0 given)", name);
    if(argc > 4) return TypeError("%s() takes at most 3 arguments (%d given)", name, argc - 1);
    return true;
}

static bool k_str_search(const char* name, bool last, bool required, int argc, py_Ref argv) {
    if(!k_check_search(name, argc)) return false;
    if(!py_istype(&argv[1], tp_str)) return TypeError("must be str, not %t", argv[1].type);
    c11_sv text = py_tosv(argv), part = py_tosv(&argv[1]);
    k_TextRange range;
    if(!k_text_range(text, argc, argv, &range)) return false;
    int found = -1;
    if(range.found) {
        found = (last ? k_rfind_bytes : k_find_bytes)(text, part, range.start, range.stop);
    }
    if(found < 0 && required) return ValueError("substring not found");
    if(found >= 0) found = range.first + k_utf8_count(text.data + range.start, found - range.start);
    py_newint(py_retval(), found);
    return true;
}

static bool str_find(int argc, py_Ref argv) {
    return k_str_search("find", false, false, argc, argv);
}

static bool str_rfind(int argc, py_Ref argv) {
    return k_str_search("rfind", true, false, argc, argv);
}

static bool str_index(int argc, py_Ref argv) {
    return k_str_search("index", false, true, argc, argv);
}

static bool str_rindex(int argc, py_Ref argv) {
    return k_str_search("rindex", true, true, argc, argv);
}

static bool str_count(int argc, py_Ref argv) {
    if(!k_check_search("count", argc)) return false;
    if(!py_istype(&argv[1], tp_str)) return TypeError("must be str, not %t", argv[1].type);
    c11_sv text = py_tosv(argv), part = py_tosv(&argv[1]);
    k_TextRange range;
    if(!k_text_range(text, argc, argv, &range)) return false;
    int count = 0;
    if(range.found && part.size == 0) {
        count = k_utf8_count(text.data + range.start, range.stop - range.start) + 1;
    } else if(range.found) {
        int start = range.start;
        while((start = k_find_bytes(text, part, start, range.stop)) >= 0) {
            count++;
            start += part.size;
        }
    }
    py_newint(py_retval(), count);
    return true;
}

static bool k_str_affix(const char* name, bool at_end, int argc, py_Ref argv) {
    if(!k_check_search(name, argc)) return false;
    c11_sv text = py_tosv(argv);
    k_TextRange range;
    if(!k_text_range(text, argc, argv, &range)) return false;
    bool is_tuple = py_istype(&argv[1], tp_tuple);
    if(!is_tuple && !py_istype(&argv[1], tp_str)) {
        return TypeError("%s first arg must be str or a tuple of str, not %t", name, argv[1].type);
    }
    int count = is_tuple ? py_tuple_len(&argv[1]) : 1;
    bool found = false;
    for(int i = 0; i < count && !found; i++) {
        py_Ref item = is_tuple ? py_tuple_getitem(&argv[1], i) : &argv[1];
        if(!py_istype(item, tp_str)) {
            return TypeError("tuple for %s must only contain str, not %t", name, item->type);
        }
        c11_sv part = py_tosv(item);
        if(!range.found || part.size > range.stop - range.start) continue;
        int start = at_end ? range.stop - part.size : range.start;
        found = memcmp(text.data + start, part.data, part.size) == 0;
    }
    py_newbool(py_retval(), found);
    return true;
}

static bool str_startswith(int argc, py_Ref argv) {
    return k_str_affix("startswith", false, argc, argv);
}

static bool str_endswith(int argc, py_Ref argv) {
    return k_str_affix("endswith", true, argc, argv);
}

// Padding

// Ask for a lot of memory before it is needed: the allocator ends the process when it gets none
static bool k_check_memory(int64_t size, const char* what) {
    if(size < 64 * 1024 * 1024) return true;
    void* memory = PK_MALLOC((size_t)size);
    if(memory == NULL) {
        py_Type type = py_totype(py_getbuiltin(py_name("MemoryError")));
        return py_exception(type, "%s is too long", what);
    }
    PK_FREE(memory);
    return true;
}

// Check the size of a new str or bytes object of `count` equal parts
static bool k_check_size(int64_t count, int64_t part, const char* what) {
    if(count > (PK_OBJ_MAX_UDSIZE(0) - (int64_t)sizeof(c11_string) - 1) / part) {
        return ValueError("%s is too long", what);
    }
    return k_check_memory(count * part, what);
}

static bool k_check_list_size(int64_t count, int length) {
    if(count > INT_MAX / length) return ValueError("repeated list is too long");
    return k_check_memory(count * length * (int64_t)sizeof(py_TValue), "repeated list");
}

static bool k_str_pad(const char* name, char side, int argc, py_Ref argv) {
    if(argc < 2) return TypeError("%s expected at least 1 argument, got 0", name);
    if(argc > 3) return TypeError("%s expected at most 2 arguments, got %d", name, argc - 1);
    py_i64 width;
    if(!k_check_index(&argv[1], &width)) return false;
    c11_sv fill = {" ", 1};
    if(argc == 3) {
        if(!py_istype(&argv[2], tp_str)) {
            return TypeError("The fill character must be a unicode character, not %t",
                             argv[2].type);
        }
        fill = py_tosv(&argv[2]);
        if(k_utf8_count(fill.data, fill.size) != 1) {
            return TypeError("The fill character must be exactly one character long");
        }
    }
    c11_sv text = py_tosv(argv);
    py_i64 padding = width - k_utf8_count(text.data, text.size);
    if(width <= 0 || padding <= 0) {
        py_assign(py_retval(), argv);
        return true;
    }
    if(!k_check_size(padding, fill.size, "padded string") ||
       !k_check_size(text.size + padding * fill.size, 1, "padded string")) {
        return false;
    }
    py_i64 left = side == '<' ? 0 : padding;
    if(side == '^') left = padding / 2 + (padding & width & 1);
    char* out = py_newstrn(py_retval(), (int)(text.size + padding * fill.size));
    for(py_i64 i = 0; i < padding; i++) {
        if(i == left) {
            memcpy(out, text.data, text.size);
            out += text.size;
        }
        memcpy(out, fill.data, fill.size);
        out += fill.size;
    }
    if(left == padding) memcpy(out, text.data, text.size);
    return true;
}

static bool str_ljust(int argc, py_Ref argv) { return k_str_pad("ljust", '<', argc, argv); }

static bool str_rjust(int argc, py_Ref argv) { return k_str_pad("rjust", '>', argc, argv); }

static bool str_center(int argc, py_Ref argv) { return k_str_pad("center", '^', argc, argv); }

static bool str_zfill(int argc, py_Ref argv) {
    if(argc != 2) return TypeError("str.zfill() takes exactly one argument (%d given)", argc - 1);
    py_i64 width;
    if(!k_check_index(&argv[1], &width)) return false;
    c11_sv text = py_tosv(argv);
    py_i64 padding = width - k_utf8_count(text.data, text.size);
    if(width <= 0 || padding <= 0) {
        py_assign(py_retval(), argv);
        return true;
    }
    if(!k_check_size(padding, 1, "padded string") ||
       !k_check_size(text.size + padding, 1, "padded string")) {
        return false;
    }
    char* out = py_newstrn(py_retval(), (int)(text.size + padding));
    // a leading sign is kept in front; the padding goes after it
    int sign = text.size > 0 && (text.data[0] == '+' || text.data[0] == '-');
    if(sign) out[0] = text.data[0];
    memset(out + sign, '0', padding);
    memcpy(out + sign + padding, text.data + sign, text.size - sign);
    return true;
}

// Stripping

// what str.isspace() is true for
#define K_WHITE_SPACE                                                                              \
    " \t\n\r\v\f\x1c\x1d\x1e\x1f\xc2\x85\u00a0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006"      \
    "\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000"

static bool k_str_strip(const char* name, bool left, bool right, int argc, py_Ref argv) {
    if(argc > 2) return TypeError("%s expected at most 1 argument, got %d", name, argc - 1);
    c11_sv text = py_tosv(argv);
    c11_sv characters = {K_WHITE_SPACE, sizeof(K_WHITE_SPACE) - 1};
    if(argc == 2 && !py_isnone(&argv[1])) {
        if(!py_istype(&argv[1], tp_str)) return TypeError("%s arg must be None or str", name);
        characters = py_tosv(&argv[1]);
    }
    int start = 0, stop = text.size;
    while(left && start < stop) {
        c11_sv first = {text.data + start, k_utf8_size(text.data + start, stop - start)};
        if(k_find_bytes(characters, first, 0, characters.size) < 0) break;
        start += first.size;
    }
    while(right && start < stop) {
        int last = stop - 1;
        while(last > start && k_utf8_continues(text.data[last]))
            last--;
        c11_sv character = {text.data + last, stop - last};
        if(k_find_bytes(characters, character, 0, characters.size) < 0) break;
        stop = last;
    }
    if(stop - start == text.size) py_assign(py_retval(), argv);
    else py_newstrv(py_retval(), (c11_sv){text.data + start, stop - start});
    return true;
}

static bool str_strip(int argc, py_Ref argv) {
    return k_str_strip("strip", true, true, argc, argv);
}

static bool str_lstrip(int argc, py_Ref argv) {
    return k_str_strip("lstrip", true, false, argc, argv);
}

static bool str_rstrip(int argc, py_Ref argv) {
    return k_str_strip("rstrip", false, true, argc, argv);
}

// bytes

static bool k_append_byte(c11_vector* bytes, py_Ref item) {
    py_i64 number;
    if(!k_check_index(item, &number)) return false;
    if(number < 0 || number > 255) return ValueError("bytes must be in range(0, 256)");
    c11_vector__push(unsigned char, bytes, (unsigned char)number);
    return true;
}

static bool k_bytes_from_iterable(py_Ref source) {
    if(!py_iter(source)) return false;
    py_push(py_retval());
    c11_vector bytes;
    c11_vector__ctor(&bytes, sizeof(unsigned char));
    int found;
    while((found = py_next(py_peek(-1))) == 1) {
        py_TValue item = *py_retval();
        py_push(&item);  // `__index__` runs Python code
        bool ok = k_append_byte(&bytes, py_peek(-1));
        if(!ok) {
            found = -1;
            break;
        }
        py_pop();
    }
    if(found == 0) {
        unsigned char* data = py_newbytes(py_retval(), bytes.length);
        if(bytes.length) memcpy(data, bytes.data, bytes.length);
        py_pop();
    }
    c11_vector__dtor(&bytes);
    return found == 0;
}

// bytes(source=b'', encoding=None, errors=None)
static bool bytes__new__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(4);
    py_Ref source = &argv[1];
    bool encoded = !py_isnone(&argv[2]);
    if(source->type == tp_str) {
        if(!encoded) return TypeError("string argument without an encoding");
        return py_call(py_tpfindname(tp_str, py_name("encode")), 3, source);
    }
    if(encoded) return TypeError("encoding without a string argument");
    if(!py_isnone(&argv[3])) return TypeError("errors without a string argument");
    if(source->type == tp_bytes) {
        py_assign(py_retval(), source);
        return true;
    }
    if(source->type == tp_list || source->type == tp_tuple) return k_bytes_from_iterable(source);
    // The types that share their memory with bytes have one of these methods here
    py_Ref method = py_tpfindmagic(source->type, py_name("__bytes__"));
    if(!method) method = py_tpfindname(source->type, py_name("tobytes"));
    if(method) {
        if(!py_call(method, 1, source)) return false;
        if(py_istype(py_retval(), tp_bytes)) return true;
        return TypeError("__bytes__ returned non-bytes (type %t)", py_retval()->type);
    }
    py_i64 count;
    int found = k_to_index(source, &count);
    if(found < 0) return false;
    if(found == 1) {
        if(count < 0) return ValueError("negative count");
        if(!k_check_size(count, 1, "bytes object")) return false;
        unsigned char* data = py_newbytes(py_retval(), (int)count);
        if(count) memset(data, 0, (size_t)count);
        return true;
    }
    if(!py_tpfindmagic(source->type, __iter__)) {
        return TypeError("cannot convert '%t' object to bytes", source->type);
    }
    return k_bytes_from_iterable(source);
}

static bool bytes__contains__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    int size;
    const char* data = (const char*)py_tobytes(argv, &size);
    if(argv[1].type == tp_bytes) {
        int part_size;
        const char* part = (const char*)py_tobytes(&argv[1], &part_size);
        c11_sv text = {data, size};
        py_newbool(py_retval(), k_find_bytes(text, (c11_sv){part, part_size}, 0, size) >= 0);
        return true;
    }
    py_i64 number;
    int found = k_to_index(&argv[1], &number);
    if(found == 0) TypeError("a bytes-like object is required, not '%t'", argv[1].type);
    if(found != 1) return false;
    if(number < 0 || number > 255) return ValueError("byte must be in range(0, 256)");
    data = (const char*)py_tobytes(argv, &size);
    py_newbool(py_retval(), size > 0 && memchr(data, (int)number, size) != NULL);
    return true;
}

// repr() with every character beyond ASCII escaped
static bool k_ascii(py_Ref value) {
    if(!py_repr(value)) return false;
    c11_sv text = py_tosv(py_retval());
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    for(int i = 0; i < text.size;) {
        unsigned char c = (unsigned char)text.data[i];
        if(c < 0x80) {
            c11_sbuf__write_char(&buf, (char)c);
            i++;
            continue;
        }
        int size = c11__u8_header(c, true);
        if(size <= 0) size = 1;
        int code = c11__u8_value(size, text.data + i);
        char escape[16];
        snprintf(escape, sizeof(escape),
                 code < 0x100 ? "\\x%02x" : code < 0x10000 ? "\\u%04x" : "\\U%08x", code);
        c11_sbuf__write_cstr(&buf, escape);
        i += size;
    }
    return c11_sbuf__py_submit(&buf, py_retval());
}

static bool builtins_ascii(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    return k_ascii(argv);
}

/************ named tuples ************/

// The tuple in a value: the tuple itself, or the one that a named tuple holds. NULL if there is none.
static py_Ref k_held_tuple(py_Ref value) {
    if(value->type == tp_tuple) return value;
    if(value->type < tp_object || !value->is_ptr || value->_obj->slots != -1) return NULL;
    py_Ref base = py_tpfindname(value->type, py_name("_kipferl_base"));
    if(!base || base->type != tp_type || py_totype(base) != tp_tuple) return NULL;
    py_Ref held = py_getdict(value, py_name("_kipferl_native"));
    return held && held->type == tp_tuple ? held : NULL;
}
