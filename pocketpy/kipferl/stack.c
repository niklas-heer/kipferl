// Limits that turn recursion which is too deep into a RecursionError. The recursion limit of
// Python counts Python calls only. A nested list, or a method written in C that calls itself
// through a Python object, uses up the C stack or the value stack instead. CPython 3.12 counts
// such calls too, and allows 10000 whatever sys.setrecursionlimit() says. So does this file. The
// check of both stacks remains for threads with a small stack. Included by vendor/pocketpy.c.

#ifdef __linux__
#include <pthread.h>
#include <sys/auxv.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/types.h>
#include <unistd.h>
// glibc and musl have these, but declare them only with feature macros
extern long syscall(long number, ...);
extern int pthread_getattr_np(pthread_t thread, pthread_attr_t* attributes);
extern int pthread_attr_getstack(const pthread_attr_t* attributes, void** bottom, size_t* size);
#elif defined(__APPLE__)
#include <pthread.h>
#endif

#define K_MAX_C_CALLS 10000  // C_RECURSION_LIMIT of CPython 3.12
#define K_FIRST_C_CALLS 2    // CPython counts two for the main script

#define K_STACK_RESERVE ((size_t)256 * 1024)      // for whatever runs between two checks
#define K_STACK_DEFAULT ((size_t)8 * 1024 * 1024)
#define K_STACK_MOST ((size_t)64 * 1024 * 1024)

// The lowest address the C stack of this thread may reach, or NULL if it is unknown
static const char* k_stack_limit(void) {
    const char* top = NULL;  // the end of the stack, which grows down
    size_t size = 0;
#if defined(__linux__)
    if(getpid() == (pid_t)syscall(SYS_gettid)) {
        // The main thread. Its stack grows up to the resource limit. The arguments and the
        // environment are part of it, and the name of the program comes first.
        struct rlimit limit;
        size = K_STACK_DEFAULT;
        if(getrlimit(RLIMIT_STACK, &limit) == 0 && limit.rlim_cur != RLIM_INFINITY) {
            size = (size_t)limit.rlim_cur;
        }
        top = (const char*)getauxval(AT_EXECFN);
        if(top == NULL) top = (const char*)__builtin_frame_address(0);
    } else {
        pthread_attr_t attributes;
        void* bottom = NULL;
        if(pthread_getattr_np(pthread_self(), &attributes) != 0) return NULL;
        if(pthread_attr_getstack(&attributes, &bottom, &size) == 0) top = (const char*)bottom + size;
        pthread_attr_destroy(&attributes);
    }
#elif defined(__APPLE__)
    top = (const char*)pthread_get_stackaddr_np(pthread_self());
    size = pthread_get_stacksize_np(pthread_self());
#endif
    if(top == NULL || size == 0) return NULL;
    size = c11__min(size, K_STACK_MOST);
    return top - size + c11__min(K_STACK_RESERVE, size / 4);
}

static void k_stack_init(VM* self) {
    self->c_stack_limit = k_stack_limit();
    self->value_stack_limit = self->stack.end;
}

static inline bool k_stack_low(const VM* self) {
    return (const char*)__builtin_frame_address(0) < self->c_stack_limit ||
           self->stack.sp >= self->value_stack_limit;
}

// Raise RecursionError. Making the exception needs calls too, so they may use the reserve.
static bool k_recursion_error(VM* self, const char* activity) {
    const char* c_stack_limit = self->c_stack_limit;
    py_StackRef value_stack_limit = self->value_stack_limit;
    int c_calls = self->c_calls;
    self->c_stack_limit = NULL;
    self->value_stack_limit = self->stack.end + PK_MAX_CO_VARNAMES;
    self->c_calls = K_FIRST_C_CALLS;
    py_exception(tp_RecursionError, "maximum recursion depth exceeded%s", activity);
    self->c_stack_limit = c_stack_limit;
    self->value_stack_limit = value_stack_limit;
    self->c_calls = c_calls;
    return false;
}

// Count one nested C call. Every success needs a k_leave_call().
static inline bool k_enter_call(VM* self, const char* activity) {
    if(self->c_calls >= K_MAX_C_CALLS || k_stack_low(self)) {
        return k_recursion_error(self, activity);
    }
    self->c_calls++;
    return true;
}

static inline void k_leave_call(VM* self) { self->c_calls--; }

bool py_enterrecursion(int calls, int frames, const char* activity) {
    VM* self = pk_current_vm;
    if(self->c_calls + calls > K_MAX_C_CALLS || k_stack_low(self) ||
       self->recursion_depth + frames > self->max_recursion_depth) {
        return k_recursion_error(self, activity);
    }
    self->c_calls += calls;
    self->recursion_depth += frames;
    return true;
}

void py_leaverecursion(int calls, int frames) {
    pk_current_vm->c_calls -= calls;
    pk_current_vm->recursion_depth -= frames;
}

// py_call() for a caller that has counted the call
static bool k_call_counted(py_Ref method, int argc, py_Ref argv) {
    if(method->type != tp_nativefunc) return py_call(method, argc, argv);
    if(!pk__check_receiver(method->extra, argc, argv)) return false;
    return py_callcfunc(method->_cfunc, argc, argv);
}

// A container that is being printed is marked, so that it prints as `text` inside itself.
#define K_REPR_MARK 0b100

static bool k_repr_enter(c11_sbuf* buf, PyObject* object, const char* text) {
    if(object->gc_marked & K_REPR_MARK) {
        c11_sbuf__write_cstr(buf, text);
        return false;
    }
    object->gc_marked |= K_REPR_MARK;
    return true;
}

static void k_repr_leave(PyObject* object) { object->gc_marked &= (uint8_t)~K_REPR_MARK; }

// The repr of a container. These functions write to one buffer for all levels. A string for each
// level would stay in memory until the outermost call ends, because nothing is collected inside
// C code, and memory would grow with the square of the depth.
typedef bool (*k_ReprWriter)(c11_sbuf* buf, py_Ref self);

static bool k_repr_method(int argc, py_Ref argv, k_ReprWriter write) {
    PY_CHECK_ARGC(1);
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    if(!write(&buf, argv)) {
        c11_sbuf__dtor(&buf);
        return false;
    }
    return c11_sbuf__py_submit(&buf, py_retval());
}

static k_ReprWriter k_repr_writer(py_Ref method);

static const char k_getting_repr[] = " while getting the repr of an object";

// Append repr(*value). The code it runs may change the container, so the value is kept alive here.
static bool k_repr_append(c11_sbuf* buf, py_Ref value) {
    VM* vm = pk_current_vm;
    py_push(value);
    py_Ref method = py_tpfindmagic(value->type, __repr__);
    k_ReprWriter write = method ? k_repr_writer(method) : NULL;
    bool ok;
    if(write) {
        ok = k_enter_call(vm, k_getting_repr);
        if(ok) {
            ok = write(buf, py_peek(-1));
            k_leave_call(vm);
        }
    } else {
        ok = py_repr(py_peek(-1));
        if(ok) c11_sbuf__write_sv(buf, py_tosv(py_retval()));
    }
    if(ok) py_pop();
    return ok;
}

#ifdef K_CHECK_ARGUMENTS
// Put values behind the arguments that no function can use: they have no type, and their address is
// invalid. A function that reads more arguments than it got ends the process at once. In other
// builds it would read what an earlier call left on the stack.
static bool k_call_checked(py_CFunction f, int argc, py_Ref argv) {
    ValueStack* stack = &pk_current_vm->stack;
    if(argv + argc == stack->sp) {
        for(int i = 0; i < 6; i++)
            stack->sp[i] = (py_TValue){.type = K_NO_ARGUMENT, .is_ptr = true, ._obj = (void*)16};
    }
    return f(argc, argv);
}
#endif
