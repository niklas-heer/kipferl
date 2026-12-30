// Limits that turn recursion which is too deep into a RecursionError. The recursion limit of
// Python counts Python calls only. A nested list, or a method written in C that calls itself
// through a Python object, uses up the C stack or the value stack instead. Included by
// vendor/pocketpy.c.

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
static bool k_stack_error(VM* self) {
    const char* c_stack_limit = self->c_stack_limit;
    py_StackRef value_stack_limit = self->value_stack_limit;
    self->c_stack_limit = NULL;
    self->value_stack_limit = self->stack.end + PK_MAX_CO_VARNAMES;
    py_exception(tp_RecursionError, "maximum recursion depth exceeded");
    self->c_stack_limit = c_stack_limit;
    self->value_stack_limit = value_stack_limit;
    return false;
}

bool py_checkstack(void) {
    VM* vm = pk_current_vm;
    return k_stack_low(vm) ? k_stack_error(vm) : true;
}

// A container that is being printed is marked, so that it prints as `text` inside itself.
#define K_REPR_MARK 0b100

static bool k_repr_enter(PyObject* object, const char* text) {
    if(object->gc_marked & K_REPR_MARK) {
        py_newstr(py_retval(), text);
        return false;
    }
    object->gc_marked |= K_REPR_MARK;
    return true;
}

static void k_repr_leave(PyObject* object) { object->gc_marked &= (uint8_t)~K_REPR_MARK; }

// Append repr(*value). The code it runs may change the container, so the value is kept alive here.
static bool k_repr_append(c11_sbuf* buf, py_Ref value) {
    py_push(value);
    bool ok = py_repr(py_peek(-1));
    py_pop();
    if(ok) c11_sbuf__write_sv(buf, py_tosv(py_retval()));
    return ok;
}
