// Exceptions with their cause and context, traceback objects and the text of a traceback. Included
// by pocketpy.c.
//
// An exception stores its frames in a plain vector, so raising creates no objects for them. The
// first program that reads `__traceback__` moves the vector into an object of the type `_frames`.
// Traceback, frame and code objects refer to that object and name a frame by its index, counted
// from the innermost one. An index stays valid when the exception passes through more frames. None
// of them refers to the variables of a function.

// CPython stops at the recursion limit. A program can raise the limit, so there is one here too.
#define K_MAX_FRAMES 4096
// Equal frames are written this many times before a line that counts the others
#define K_SHOWN_REPEATS 3

static c11_vector* k_frames(BaseException* self) {
    return py_isnil(&self->frames) ? &self->stacktrace : py_touserdata(&self->frames);
}

static void k_delete_frames(c11_vector* frames) {
    c11__foreach(BaseExceptionFrame, frames, it) {
        PK_DECREF(it->src);
    }
    c11_vector__dtor(frames);
}

static void k_frames_dtor(void* ud) { k_delete_frames(ud); }

static bool k_is_name(py_Name known, const c11_string* name) {
    return known && name ? strcmp(py_name2str(known), name->data) == 0 : !known && !name;
}

void py_BaseException__stpush(py_Frame* frame, py_Ref self, SourceData_ src, int lineno,
                              const c11_string* name) {
    c11_vector* frames = k_frames(py_touserdata(self));
    bool debugging = py_debugger_status() == 1;
    if(frames->length > 0 && !debugging) {
        BaseExceptionFrame* last = &c11_vector__back(BaseExceptionFrame, frames);
        if(last->lineno == lineno && last->src == src && k_is_name(last->name, name)) {
            last->count++;
            return;
        }
    }
    // these built-in functions are written in Python, but a program should not see that
    if(strcmp(src->filename->data, "<builtins>") == 0) return;
    if(frames->length == K_MAX_FRAMES) {
        // the outermost frame takes the place of the one before
        PK_DECREF(c11_vector__back(BaseExceptionFrame, frames).src);
        frames->length--;
    }
    BaseExceptionFrame* added = c11_vector__emplace(frames);
    PK_INCREF(src);
    added->src = src;
    added->lineno = lineno;
    added->count = 1;
    added->name = name ? py_namev((c11_sv){name->data, name->size}) : NULL;
    // the collector marks these fields
    py_newnil(&added->locals);
    py_newnil(&added->globals);
    if(debugging) {
        if(frame != NULL) {
            py_Frame_newlocals(frame, &added->locals);
            py_Frame_newglobals(frame, &added->globals);
        } else {
            py_newdict(&added->locals);
            py_newdict(&added->globals);
        }
    }
}

// ---------------------------------------------------------------------------
// Cause and context
// ---------------------------------------------------------------------------

static bool k_is_exception(py_Ref value, py_Ref other) { return value->_obj == other->_obj; }

// Record the exception that is being handled while `exc` is raised, without making a cycle
static void k_set_context(py_Ref exc) {
    py_Ref handled = k_handled_exception(pk_current_vm->top_frame);
    if(!handled || k_is_exception(handled, exc)) return;
    py_TValue link = *handled;
    py_TValue slow = link;
    for(bool step = false;; step = !step) {
        BaseException* ud = py_touserdata(&link);
        if(py_isnil(&ud->context)) break;
        if(k_is_exception(&ud->context, exc)) {
            py_newnil(&ud->context);
            break;
        }
        link = ud->context;
        // a program can build a cycle without `exc` in it
        if(step) slow = ((BaseException*)py_touserdata(&slow))->context;
        if(k_is_exception(&link, &slow)) break;
    }
    ((BaseException*)py_touserdata(exc))->context = *handled;
}

static bool k_get_linked(py_Ref out, py_TValue* link) {
    if(py_isnil(link)) py_newnone(out);
    else *out = *link;
    return true;
}

static bool k_set_linked(py_TValue* link, py_Ref value, const char* name) {
    if(py_isnone(value)) {
        py_newnil(link);
    } else if(py_isinstance(value, tp_BaseException)) {
        *link = *value;
    } else {
        return TypeError("exception %s must be None or derive from BaseException", name);
    }
    py_newnone(py_retval());
    return true;
}

static bool BaseException__cause(int argc, py_Ref argv) {
    return k_get_linked(py_retval(), &((BaseException*)py_touserdata(argv))->cause);
}

static bool BaseException__set_cause(int argc, py_Ref argv) {
    BaseException* ud = py_touserdata(argv);
    if(!k_set_linked(&ud->cause, &argv[1], "cause")) return false;
    ud->suppress_context = true;
    return true;
}

static bool BaseException__context(int argc, py_Ref argv) {
    return k_get_linked(py_retval(), &((BaseException*)py_touserdata(argv))->context);
}

static bool BaseException__set_context(int argc, py_Ref argv) {
    return k_set_linked(&((BaseException*)py_touserdata(argv))->context, &argv[1], "context");
}

static bool BaseException__suppress_context(int argc, py_Ref argv) {
    py_newbool(py_retval(), ((BaseException*)py_touserdata(argv))->suppress_context);
    return true;
}

static bool BaseException__set_suppress_context(int argc, py_Ref argv) {
    if(!py_istype(&argv[1], tp_bool)) return TypeError("attribute value type must be bool");
    ((BaseException*)py_touserdata(argv))->suppress_context = py_tobool(&argv[1]);
    py_newnone(py_retval());
    return true;
}

// ---------------------------------------------------------------------------
// Traceback, frame and code objects
// ---------------------------------------------------------------------------

typedef struct KFrameRef {
    int index;  // into the frames, 0 is the innermost
    int left;   // how many of the equal frames of this entry follow
} KFrameRef;

static void k_new_frame_ref(py_OutRef out, py_Type type, py_TValue frames, KFrameRef ref) {
    KFrameRef* ud = py_newobject(out, type, 1, sizeof(KFrameRef));
    *ud = ref;
    py_setslot(out, 0, &frames);
}

static BaseExceptionFrame* k_referenced_frame(py_Ref self) {
    c11_vector* frames = py_touserdata(py_getslot(self, 0));
    return c11__at(BaseExceptionFrame, frames, ((KFrameRef*)py_touserdata(self))->index);
}

// Write the traceback of `exc`, or None when it was never raised. The same object comes back until
// the exception passes through another frame.
static void k_new_traceback(py_OutRef out, py_Ref exc) {
    VM* vm = pk_current_vm;
    BaseException* ud = py_touserdata(exc);
    c11_vector* frames = k_frames(ud);
    if(frames->length == 0) {
        py_newnone(out);
        return;
    }
    if(py_isnil(&ud->frames)) {
        py_TValue owner;
        c11_vector* moved = py_newobject(&owner, vm->tp_frames, 1, sizeof(c11_vector));
        *moved = ud->stacktrace;
        c11_vector__ctor(&ud->stacktrace, sizeof(BaseExceptionFrame));
        ud->frames = owner;
        frames = moved;
    }
    KFrameRef ref = {.index = frames->length - 1};
    ref.left = c11__at(BaseExceptionFrame, frames, ref.index)->count - 1;
    py_TValue last = *py_getslot(&ud->frames, 0);
    if(!py_isnil(&last)) {
        KFrameRef* known = py_touserdata(&last);
        if(known->index == ref.index && known->left == ref.left) {
            *out = last;
            return;
        }
    }
    k_new_frame_ref(&last, vm->tp_traceback, ud->frames, ref);
    py_setslot(&ud->frames, 0, &last);
    *out = last;
}

static bool BaseException__traceback(int argc, py_Ref argv) {
    k_new_traceback(py_retval(), argv);
    return true;
}

// Give an exception the frames from `traceback` on. It gets a copy, because each of two exceptions
// goes its own way afterwards.
static bool k_assign_traceback(py_Ref exc, py_Ref traceback) {
    BaseException* ud = py_touserdata(exc);
    c11_vector copy;
    c11_vector__ctor(&copy, sizeof(BaseExceptionFrame));
    if(traceback->type == pk_current_vm->tp_traceback) {
        KFrameRef* ref = py_touserdata(traceback);
        c11_vector* frames = py_touserdata(py_getslot(traceback, 0));
        for(int i = 0; i <= ref->index; i++) {
            BaseExceptionFrame* added = c11_vector__emplace(&copy);
            *added = *c11__at(BaseExceptionFrame, frames, i);
            PK_INCREF(added->src);
            if(i == ref->index) added->count = ref->left + 1;
        }
    } else if(!py_isnone(traceback)) {
        return TypeError("__traceback__ must be a traceback or None");
    }
    k_delete_frames(&ud->stacktrace);
    ud->stacktrace = copy;
    py_newnil(&ud->frames);
    return true;
}

static bool BaseException__set_traceback(int argc, py_Ref argv) {
    if(!k_assign_traceback(argv, &argv[1])) return false;
    py_newnone(py_retval());
    return true;
}

static bool BaseException_with_traceback(int argc, py_Ref argv) {
    PY_CHECK_ARGC(2);
    if(!k_assign_traceback(argv, &argv[1])) return false;
    *py_retval() = *argv;
    return true;
}

static bool k_traceback_lineno(int argc, py_Ref argv) {
    py_newint(py_retval(), k_referenced_frame(argv)->lineno);
    return true;
}

static bool k_traceback_next(int argc, py_Ref argv) {
    KFrameRef ref = *(KFrameRef*)py_touserdata(argv);
    py_TValue owner = *py_getslot(argv, 0);
    c11_vector* frames = py_touserdata(&owner);
    if(ref.left > 0) {
        ref.left--;
    } else if(ref.index > 0) {
        ref.index--;
        ref.left = c11__at(BaseExceptionFrame, frames, ref.index)->count - 1;
    } else {
        py_newnone(py_retval());
        return true;
    }
    k_new_frame_ref(py_retval(), argv->type, owner, ref);
    return true;
}

static bool k_traceback_frame(int argc, py_Ref argv) {
    KFrameRef ref = *(KFrameRef*)py_touserdata(argv);
    k_new_frame_ref(py_retval(), pk_current_vm->tp_frame, *py_getslot(argv, 0), ref);
    return true;
}

static bool k_frame_code(int argc, py_Ref argv) {
    KFrameRef ref = *(KFrameRef*)py_touserdata(argv);
    k_new_frame_ref(py_retval(), pk_current_vm->tp_frame_code, *py_getslot(argv, 0), ref);
    return true;
}

static bool k_code_filename(int argc, py_Ref argv) {
    py_newstrv(py_retval(), c11_string__sv(k_referenced_frame(argv)->src->filename));
    return true;
}

static bool k_code_name(int argc, py_Ref argv) {
    py_Name name = k_referenced_frame(argv)->name;
    if(name) *py_retval() = *py_name2ref(name);
    else py_newstr(py_retval(), "<module>");
    return true;
}

static py_Type k_view_type(const char* name) {
    return pk_newtype(name, tp_object, NULL, NULL, false, true);
}

static void k_traceback_register(void) {
    VM* vm = pk_current_vm;
    vm->tp_frames = pk_newtype("_frames", tp_object, NULL, k_frames_dtor, false, true);
    vm->tp_traceback = k_view_type("traceback");
    py_bindproperty(vm->tp_traceback, "tb_lineno", k_traceback_lineno, NULL);
    py_bindproperty(vm->tp_traceback, "tb_next", k_traceback_next, NULL);
    py_bindproperty(vm->tp_traceback, "tb_frame", k_traceback_frame, NULL);
    vm->tp_frame = k_view_type("frame");
    py_bindproperty(vm->tp_frame, "f_lineno", k_traceback_lineno, NULL);
    py_bindproperty(vm->tp_frame, "f_code", k_frame_code, NULL);
    vm->tp_frame_code = k_view_type("code");
    py_bindproperty(vm->tp_frame_code, "co_filename", k_code_filename, NULL);
    py_bindproperty(vm->tp_frame_code, "co_name", k_code_name, NULL);
}

static void k_bind_exception_links(py_Type type) {
    py_bindproperty(type, "__cause__", BaseException__cause, BaseException__set_cause);
    py_bindproperty(type, "__context__", BaseException__context, BaseException__set_context);
    py_bindproperty(type, "__suppress_context__", BaseException__suppress_context,
                    BaseException__set_suppress_context);
    py_bindproperty(type, "__traceback__", BaseException__traceback, BaseException__set_traceback);
    py_bindmethod(type, "with_traceback", BaseException_with_traceback);
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

// Text in pieces, as traceback.format_exception() returns it
typedef struct KReport {
    c11_sbuf text;
    c11_vector /*T=int*/ ends;  // where the pieces end
    int limit;                  // how many frames to write, negative for the innermost ones
    bool chain;
} KReport;

static void k_report_begin(KReport* self, int limit, bool chain) {
    c11_sbuf__ctor(&self->text);
    c11_vector__ctor(&self->ends, sizeof(int));
    self->limit = limit;
    self->chain = chain;
}

static void k_report_cut(KReport* self) { c11_vector__push(int, &self->ends, self->text.data.length); }

static bool k_report_list(KReport* self, py_OutRef out) {
    if(self->text.is_too_long) {
        c11_vector__dtor(&self->ends);
        return c11_sbuf__py_submit(&self->text, out);
    }
    // the buffer begins with the header of a string
    int start = sizeof(c11_string);
    py_newlistn(out, self->ends.length);
    for(int i = 0; i < self->ends.length; i++) {
        int end = c11__getitem(int, &self->ends, i);
        py_TValue piece;
        py_newstrv(&piece, (c11_sv){(char*)self->text.data.data + start, end - start});
        py_list_setitem(out, i, &piece);
        start = end;
    }
    c11_vector__dtor(&self->ends);
    c11_sbuf__dtor(&self->text);
    return true;
}

// The line of a frame without the space around it. The source of a string has no file to read.
static c11_sv k_source_line(SourceData_ src, int lineno) {
    c11_sv name = c11_string__sv(src->filename);
    const char *start, *end;
    if(name.size > 1 && name.data[0] == '<' && name.data[name.size - 1] == '>') return (c11_sv){"", 0};
    if(!SourceData__get_line(src, lineno, &start, &end)) return (c11_sv){"", 0};
    while(start < end && isspace((unsigned char)*start)) start++;
    while(start < end && isspace((unsigned char)end[-1])) end--;
    return (c11_sv){start, (int)(end - start)};
}

static void k_write_frame(c11_sbuf* buf, const BaseExceptionFrame* frame) {
    pk_sprintf(buf, "  File \"%v\", line %d, in %s\n", c11_string__sv(frame->src->filename),
               frame->lineno, frame->name ? py_name2str(frame->name) : "<module>");
    c11_sv line = k_source_line(frame->src, frame->lineno);
    if(line.size > 0) pk_sprintf(buf, "    %v\n", line);
}

static void k_write_repeats(KReport* self, int count) {
    if(count <= K_SHOWN_REPEATS) return;
    count -= K_SHOWN_REPEATS;
    pk_sprintf(&self->text, "  [Previous line repeated %d more time%s]\n", count,
               count == 1 ? "" : "s");
    k_report_cut(self);
}

// Write the frames from the outermost one of `last` on
static void k_write_frames(KReport* self, c11_vector* frames, KFrameRef last) {
    int total = 0;
    for(int i = 0; i <= last.index; i++) {
        total += i == last.index ? last.left + 1 : c11__at(BaseExceptionFrame, frames, i)->count;
    }
    int skip = self->limit < 0 && total > -self->limit ? total + self->limit : 0;
    int left = self->limit >= 0 && total > self->limit ? self->limit : total - skip;
    for(int i = last.index; i >= 0 && left > 0; i--) {
        BaseExceptionFrame* frame = c11__at(BaseExceptionFrame, frames, i);
        int count = i == last.index ? last.left + 1 : frame->count;
        int skipped = count < skip ? count : skip;
        skip -= skipped;
        count -= skipped;
        if(count > left) count = left;
        left -= count;
        for(int j = 0; j < count && j < K_SHOWN_REPEATS; j++) {
            k_write_frame(&self->text, frame);
            k_report_cut(self);
        }
        k_write_repeats(self, count);
    }
}

static py_Ref k_syntax_detail(py_Ref exc, int field, py_Type type) {
    py_Ref value = k_field(exc, field);
    return value->type == type ? value : NULL;
}

// The place in the source that a SyntaxError names
static void k_write_syntax_error_place(KReport* self, py_Ref exc) {
    c11_sbuf* buf = &self->text;
    py_Ref line = k_syntax_detail(exc, K_LINENO, tp_int);
    if(!line) return;
    py_Ref file = k_syntax_detail(exc, K_FILENAME, tp_str);
    pk_sprintf(buf, "  File \"%s\", line %i\n", file ? py_tostr(file) : "<string>", py_toint(line));
    k_report_cut(self);
    py_Ref text = k_syntax_detail(exc, K_TEXT, tp_str);
    if(!text) return;
    c11_sv all = py_tosv(text);
    while(all.size > 0 && all.data[all.size - 1] == '\n') all.size--;
    c11_sv shown = all;
    while(shown.size > 0 && strchr(" \n\f", shown.data[0]) && shown.data[0]) {
        shown.data++;
        shown.size--;
    }
    pk_sprintf(buf, "    %v\n", shown);
    k_report_cut(self);
    py_Ref offset = k_syntax_detail(exc, K_OFFSET, tp_int);
    if(!offset) return;
    py_Ref end = k_syntax_detail(exc, K_END_OFFSET, tp_int);
    py_i64 from = py_toint(offset);
    py_i64 to = end && py_toint(end) > 0 ? py_toint(end) : from;
    // a program can set any number
    if(from < 1) return;
    if(from > INT32_MAX) from = INT32_MAX;
    if(to > INT32_MAX) to = INT32_MAX;
    if(to == from) to++;
    from -= 1 + all.size - shown.size;
    to -= 1 + all.size - shown.size;
    if(from < 0) return;
    if(to > from + shown.size + 1) to = from + shown.size + 1;
    c11_sbuf__write_cstr(buf, "    ");
    // positions count characters, and a tab stays a tab
    const char* p = shown.data;
    for(py_i64 i = 0; i < from && p < shown.data + shown.size; i++) {
        c11_sbuf__write_char(buf, *p == '\t' ? '\t' : ' ');
        p += c11__u8_header((unsigned char)*p, true);
    }
    for(py_i64 i = from; i < to; i++) c11_sbuf__write_char(buf, '^');
    c11_sbuf__write_char(buf, '\n');
    k_report_cut(self);
}

// The texts of add_note() follow the message
static void k_write_note(KReport* self, py_Ref note, bool (*convert)(py_Ref), const char* message) {
    c11_string* text = k_safe_text(note, convert, message);
    const char* end = text->data + text->size;
    const char* line = text->data;
    for(const char* p = line;; p++) {
        if(p != end && *p != '\n') continue;
        pk_sprintf(&self->text, "%v\n", (c11_sv){line, (int)(p - line)});
        k_report_cut(self);
        line = p + 1;
        if(p == end) break;
    }
    c11_string__delete(text);
}

static void k_write_notes(KReport* self, py_Ref exc) {
    py_Ref notes = py_getdict(exc, py_name("__notes__"));
    if(!notes || py_isnone(notes)) return;
    py_TValue list = *notes;
    py_TValue* items;
    if(pk_arrayview(&list, &items) == -1) {
        k_write_note(self, &list, py_repr, "<__notes__ repr() failed>");
        return;
    }
    // str() of a note may change the list
    for(int i = 0; i < pk_arrayview(&list, &items); i++) {
        k_write_note(self, &items[i], py_str, "<note str() failed>");
    }
}

static void k_write_exception_only(KReport* self, py_Ref exc) {
    c11_sbuf* buf = &self->text;
    c11_string* message = NULL;
    if(py_isinstance(exc, py_totype(py_getbuiltin(py_name("SyntaxError"))))) {
        k_write_syntax_error_place(self, exc);
        py_Ref given = k_syntax_detail(exc, K_MSG, tp_str);
        if(given) message = c11_string__copy(pk_tostr(given));
        else message = safe_stringify_exception(exc);
        if(message->size == 0) {
            c11_string__delete(message);
            message = c11_string__new("<no detail available>");
        }
    } else {
        message = safe_stringify_exception(exc);
    }
    k_write_type_name(buf, pk_typeinfo(exc->type), true);
    if(message->size > 0) {
        c11_sbuf__write_cstr(buf, ": ");
        c11_sbuf__write_sv(buf, c11_string__sv(message));
    }
    c11_string__delete(message);
    c11_sbuf__write_char(buf, '\n');
    k_report_cut(self);
    k_write_notes(self, exc);
}

// Write one exception. `traceback` replaces its own one unless it is NULL.
static void k_write_exception_report(KReport* self, py_Ref exc, py_Ref traceback) {
    c11_vector* frames = k_frames(py_touserdata(exc));
    KFrameRef last = {.index = frames->length - 1};
    if(traceback) {
        last.index = -1;
        if(traceback->type == pk_current_vm->tp_traceback) {
            frames = py_touserdata(py_getslot(traceback, 0));
            last = *(KFrameRef*)py_touserdata(traceback);
        }
    } else if(last.index >= 0) {
        last.left = c11__at(BaseExceptionFrame, frames, last.index)->count - 1;
    }
    if(last.index >= 0 && self->limit != 0) {
        c11_sbuf__write_cstr(&self->text, "Traceback (most recent call last):\n");
        k_report_cut(self);
        k_write_frames(self, frames, last);
    }
    k_write_exception_only(self, exc);
}

// The exception that comes before `exc` in a report, if any. `message` says how they belong together.
static py_TValue* k_previous_exception(py_Ref exc, const char** message) {
    BaseException* ud = py_touserdata(exc);
    if(!py_isnil(&ud->cause)) {
        *message = "\nThe above exception was the direct cause of the following exception:\n\n";
        return &ud->cause;
    }
    if(!py_isnil(&ud->context) && !ud->suppress_context) {
        *message = "\nDuring handling of the above exception, another exception occurred:\n\n";
        return &ud->context;
    }
    return NULL;
}

// Write `exc` after the exceptions that led to it
static void k_write_report(KReport* self, py_Ref exc, py_Ref traceback) {
    // each exception is on the stack, because str() of a message may drop the last reference
    py_StackRef first = py_pushtmp();
    *first = *exc;
    int count = 1;
    const char* message;
    while(self->chain) {
        py_Ref previous = k_previous_exception(py_peek(-1), &message);
        if(!previous || pk_current_vm->stack.sp + 16 >= pk_current_vm->stack.end) break;
        bool is_known = false;
        for(int i = 0; i < count && !is_known; i++) is_known = k_is_exception(&first[i], previous);
        if(is_known) break;
        py_push(previous);
        count++;
    }
    for(int i = count - 1; i >= 0; i--) {
        k_write_exception_report(self, &first[i], i == 0 ? traceback : NULL);
        if(i > 0 && k_previous_exception(&first[i - 1], &message)) {
            c11_sbuf__write_cstr(&self->text, message);
            k_report_cut(self);
        }
    }
    py_shrink(count);
}

// A report without a line break at the end. It may contain NUL, so `length` gets its size.
static char* k_exception_text(py_Ref exc, bool chain, int* length) {
    c11__rtassert(exc != NULL);
    c11__rtassert(py_issubclass(exc->type, tp_BaseException));
    KReport report;
    k_report_begin(&report, INT32_MAX, chain);
    k_write_report(&report, exc, NULL);
    c11_vector__dtor(&report.ends);
    c11_string* text = c11_sbuf__submit(&report.text);
    int size = text->size - 1;
    char* copy = PK_MALLOC((size_t)size + 1);
    memcpy(copy, text->data, (size_t)size);
    copy[size] = '\0';
    c11_string__delete(text);
    if(length) *length = size;
    return copy;
}

char* formatexc_internal(py_Ref exc) { return k_exception_text(exc, true, NULL); }

// The report for the current exception, or NULL. The caller frees it.
PK_API char* pk_formatexc(int* length) {
    py_Ref exc = &pk_current_vm->unhandled_exc;
    return py_isnil(exc) ? NULL : k_exception_text(exc, true, length);
}

// ---------------------------------------------------------------------------
// The module traceback
// ---------------------------------------------------------------------------

static bool k_begin_report_from(KReport* self, py_Ref limit, py_Ref chain) {
    int count = INT32_MAX;
    if(!py_isnone(limit)) {
        if(!py_checktype(limit, tp_int)) return false;
        py_i64 given = py_toint(limit);
        count = given > INT32_MAX ? INT32_MAX : given < -INT32_MAX ? -INT32_MAX : (int)given;
    }
    int chained = chain ? py_bool(chain) : 1;
    if(chained < 0) return false;
    k_report_begin(self, count, chained);
    return true;
}

// Write the text of py_retval(), a list of pieces, to `file` or sys.stderr
static bool k_print_pieces(py_Ref file) {
    py_push(py_retval());
    py_push(file);
    if(py_isnone(file)) {
        if(py_import("sys") != 1 || !py_getattr(py_retval(), py_name("stderr"))) return false;
        *py_peek(-1) = *py_retval();
    }
    for(int i = 0; i < py_list_len(py_peek(-2)); i++) {
        py_push(py_peek(-1));
        if(!k_push_attribute(py_name("write"))) return false;
        // [pieces, file, write, file]
        py_push(py_list_getitem(py_peek(-4), i));
        if(!py_vectorcall(1, 0)) return false;
    }
    py_shrink(2);
    py_newnone(py_retval());
    return true;
}

// Begin `report` and write what format_exception(exc, value, tb, limit, chain) returns.
// `...` stands for an argument that is not given.
static bool k_report_exception(KReport* report, py_Ref exc, py_Ref value, py_Ref traceback,
                               py_Ref limit, py_Ref chain) {
    bool has_value = !py_istype(value, tp_ellipsis);
    if(has_value != !py_istype(traceback, tp_ellipsis)) {
        return ValueError("Both or neither of value and tb must be given");
    }
    if(has_value) exc = value;
    else traceback = NULL;
    if(!py_isnone(exc) && !py_isinstance(exc, tp_BaseException)) {
        return TypeError("Exception expected for value, %t found", exc->type);
    }
    if(!k_begin_report_from(report, limit, chain)) return false;
    if(!py_isnone(exc)) {
        k_write_report(report, exc, traceback);
    } else {
        c11_sbuf__write_cstr(&report->text, "NoneType: None\n");
        k_report_cut(report);
    }
    return true;
}

static bool k_format_exception(py_Ref exc, py_Ref value, py_Ref traceback, py_Ref limit,
                               py_Ref chain) {
    KReport report;
    if(!k_report_exception(&report, exc, value, traceback, limit, chain)) return false;
    return k_report_list(&report, py_retval());
}

static bool k_report_handled(KReport* report, py_Ref limit, py_Ref chain) {
    py_TValue absent;
    py_newellipsis(&absent);
    py_Ref handled = k_handled_exception(pk_current_vm->top_frame);
    py_TValue exc = handled ? *handled : *py_None();
    return k_report_exception(report, &exc, &absent, &absent, limit, chain);
}

static bool traceback_format_exc(int argc, py_Ref argv) {
    KReport report;
    if(!k_report_handled(&report, &argv[0], &argv[1])) return false;
    c11_vector__dtor(&report.ends);
    return c11_sbuf__py_submit(&report.text, py_retval());
}

static bool traceback_print_exc(int argc, py_Ref argv) {
    KReport report;
    if(!k_report_handled(&report, &argv[0], &argv[2])) return false;
    return k_report_list(&report, py_retval()) && k_print_pieces(&argv[1]);
}

static bool traceback_format_exception(int argc, py_Ref argv) {
    return k_format_exception(&argv[0], &argv[1], &argv[2], &argv[3], &argv[4]);
}

static bool traceback_print_exception(int argc, py_Ref argv) {
    if(!k_format_exception(&argv[0], &argv[1], &argv[2], &argv[3], &argv[5])) return false;
    return k_print_pieces(&argv[4]);
}

static bool traceback_format_exception_only(int argc, py_Ref argv) {
    py_Ref exc = py_istype(&argv[1], tp_ellipsis) ? &argv[0] : &argv[1];
    if(!py_isinstance(exc, tp_BaseException)) {
        return TypeError("Exception expected for value, %t found", exc->type);
    }
    KReport report;
    k_report_begin(&report, INT32_MAX, false);
    k_write_exception_only(&report, exc);
    return k_report_list(&report, py_retval());
}

static bool traceback_format_tb(int argc, py_Ref argv) {
    KReport report;
    if(!k_begin_report_from(&report, &argv[1], NULL)) return false;
    bool is_traceback = argv->type == pk_current_vm->tp_traceback;
    if(is_traceback) {
        k_write_frames(&report, py_touserdata(py_getslot(argv, 0)),
                       *(KFrameRef*)py_touserdata(argv));
    }
    if(!k_report_list(&report, py_retval())) return false;
    if(is_traceback || py_isnone(argv)) return true;
    return TypeError("expected a traceback or None, got '%t'", argv->type);
}

static bool traceback_print_tb(int argc, py_Ref argv) {
    return traceback_format_tb(2, argv) && k_print_pieces(&argv[2]);
}

void pk__add_module_traceback() {
    py_Ref mod = py_newmodule("traceback");
    py_bind(mod, "format_exc(limit=None, chain=True)", traceback_format_exc);
    py_bind(mod, "print_exc(limit=None, file=None, chain=True)", traceback_print_exc);
    py_bind(mod, "format_exception(exc, value=..., tb=..., limit=None, chain=True)",
            traceback_format_exception);
    py_bind(mod, "print_exception(exc, value=..., tb=..., limit=None, file=None, chain=True)",
            traceback_print_exception);
    py_bind(mod, "format_exception_only(exc, value=...)", traceback_format_exception_only);
    py_bind(mod, "format_tb(tb, limit=None)", traceback_format_tb);
    py_bind(mod, "print_tb(tb, limit=None, file=None)", traceback_print_tb);
}
