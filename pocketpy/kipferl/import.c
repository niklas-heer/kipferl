// Where imports look for source files.
//
// Built-in modules come first (py_import handles them), then the folders in `sys.path`, or in
// the `__path__` of the parent package. The current folder counts only if one of these lists
// names it.
//
// A packed program (`kipferl build` and `kipferl run`) contains its own modules. They stand for
// the folder that the program came from: a folder that the program puts before its own one wins
// over them, and they win over every folder after it. The own folder itself is not searched, so
// what is missing in the package stays missing, wherever the user starts the program.

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

typedef struct {
    c11_string* filename;
    c11_string* folder;  // of a package, else NULL
    char* text;          // from PK_MALLOC
    int size;            // of the text
    bool is_packed;
} k_Source;

static void k_source_free(k_Source* self) {
    if(self->filename) c11_string__delete(self->filename);
    if(self->folder) c11_string__delete(self->folder);
    if(self->text) PK_FREE(self->text);
}

// The content of a regular file, or NULL. Folders, pipes and devices are not modules.
static char* k_read_source(const char* path, int* length) {
    int file = open(path, O_RDONLY | O_NONBLOCK);
    if(file < 0) return NULL;
    struct stat info;
    char* text = NULL;
    if(fstat(file, &info) == 0 && S_ISREG(info.st_mode) && info.st_size < INT32_MAX) {
        size_t size = (size_t)info.st_size, used = 0;
        text = PK_MALLOC(size + 1);
        while(text && used < size) {
            ssize_t count = read(file, text + used, size - used);
            if(count < 0 && errno == EINTR) continue;
            if(count < 0) {
                PK_FREE(text);
                text = NULL;
            }
            if(count <= 0) break;
            used += (size_t)count;
        }
        if(text) text[used] = '\0';
        *length = (int)used;
    }
    close(file);
    return text;
}

// Look for `name` (with slashes) in one folder. A package wins over a module.
static bool k_find_in_folder(c11_sv folder, const char* name, k_Source* source) {
    char current[4096];
    const char *start = "", *middle = "";
    if(folder.size == 0 || folder.data[0] != '/') {
        // As CPython: `./` and a final slash disappear, `..` stays.
        if(!platform_getcwd(current, sizeof(current))) return false;
        while(folder.size >= 2 && folder.data[0] == '.' && folder.data[1] == '/')
            folder = c11_sv__slice(folder, 2);
        if(folder.size == 1 && folder.data[0] == '.') folder.size = 0;
        start = current;
        if(folder.size > 0 && strcmp(current, "/") != 0) middle = "/";
    }
    while(folder.size > 0 && folder.data[folder.size - 1] == '/')
        folder.size--;
    if(folder.size == 0 && strcmp(start, "/") == 0) start = "";

    c11_string* package = c11_string__new3("%s%s%v/%s", start, middle, folder, name);
    source->filename = c11_string__new3("%s/__init__.py", package->data);
    source->text = k_read_source(source->filename->data, &source->size);
    if(source->text) {
        source->folder = package;
        return true;
    }
    c11_string__delete(source->filename);
    source->filename = c11_string__new3("%s.py", package->data);
    c11_string__delete(package);
    source->text = k_read_source(source->filename->data, &source->size);
    if(source->text) return true;
    c11_string__delete(source->filename);
    source->filename = NULL;
    return false;
}

// Look for `name` in the packed modules: those in memory, then those in the private folders of
// a program that was built as one Python file.
static bool k_find_packed(const char* name, k_Source* source) {
    VM* vm = pk_current_vm;
    source->is_packed = true;
    if(vm->callbacks.importfile) {
        const char* endings[] = {"/__init__.py", ".py"};
        for(int i = 0; i < 2; i++) {
            source->filename = c11_string__new3("%s%s", name, endings[i]);
            source->text = vm->callbacks.importfile(source->filename->data, &source->size);
            if(source->text) {
                if(i == 0) source->folder = c11_string__new(name);
                return true;
            }
            c11_string__delete(source->filename);
            source->filename = NULL;
        }
    }
    for(int i = 0; i < vm->packed_folders.length; i++) {
        c11_string* folder = c11__getitem(c11_string*, &vm->packed_folders, i);
        if(k_find_in_folder(c11_string__sv(folder), name, source)) return true;
    }
    source->is_packed = false;
    return false;
}

// Look for `name` in a list of folders. The packed modules, which know the module as `packed`,
// have the position of the folder `own`. They come last if the list does not name that folder.
// Returns 1 if it is there, 0 if not, and -1 for an exception.
static int k_find_in_list(py_Ref folders,
                          const char* name,
                          const c11_sv* own,
                          const char* packed,
                          k_Source* source) {
    py_TValue* items;
    int count;
    if(py_islist(folders)) {
        items = py_list_data(folders);
        count = py_list_len(folders);
    } else if(py_istuple(folders)) {
        items = py_tuple_data(folders);
        count = py_tuple_len(folders);
    } else {
        return TypeError("'%t' object is not iterable", folders->type), -1;
    }
    for(int i = 0; i < count; i++) {
        if(!py_isstr(&items[i])) continue;  // as CPython
        c11_sv folder = py_tosv(&items[i]);
        if(memchr(folder.data, 0, (size_t)folder.size)) continue;  // no such folder
        if(own && c11__sveq(folder, *own)) {
            if(packed && k_find_packed(packed, source)) return 1;
            packed = NULL;
        } else if(k_find_in_folder(folder, name, source)) {
            return 1;
        }
    }
    return packed && k_find_packed(packed, source);
}

// Find the source of the module `path`, which is not a built-in one.
static int k_find_source(c11_sv path, py_Ref parent, k_Source* source) {
    VM* vm = pk_current_vm;
    memset(source, 0, sizeof(k_Source));
    // `__import__("folder/module")` is not a way to reach other folders.
    if(memchr(path.data, '/', path.size)) return 0;
    c11_string* slashed = c11_sv__replace(path, '.', '/');
    const char *name = slashed->data, *packed = slashed->data;
    c11_sv own = {0};
    bool has_own = false;
    py_Ref folders;
    int found = 0;
    if(parent) {
        py_ModuleInfo* info = py_touserdata(parent);
        folders = py_getdict(parent, py_name("__path__"));
        name += c11_sv__rindex(path, '.') + 1;
        py_Ref file = py_getdict(parent, py_name("__file__"));
        if(info->is_packed) {
            if(file && py_isstr(file)) {
                own = py_tosv(file);
                int slash = c11_sv__rindex(own, '/');
                own.size = slash < 0 ? 0 : slash;
                has_own = true;
            }
        } else if(file) {
            packed = NULL;  // a package from a folder has no packed parts
        }
    } else {
        py_Ref sys = py_getmodule("sys");
        folders = sys ? py_getdict(sys, py_name("path")) : NULL;
        if(!folders) {
            AttributeError(sys, py_name("path"));
            found = -1;
        } else if(vm->program_folder) {
            own = c11_string__sv(vm->program_folder);
            has_own = true;
        }
    }
    if(folders) found = k_find_in_list(folders, name, has_own ? &own : NULL, packed, source);
    c11_string__delete(slashed);
    return found;
}

// Run the source of a module. The compiler reads up to a NUL, so there must be none.
static bool k_run_source(const k_Source* source, enum py_CompileMode mode, py_Ref module) {
    if(memchr(source->text, 0, (size_t)source->size)) {
        return py_exception(tp_SyntaxError, "source code string cannot contain null bytes");
    }
    return py_exec(source->text, source->filename->data, mode, module);
}

// Start `sys.path` with the folder of the program. An empty text is the current folder of a
// program that is not packed.
void py_set_program_folder(const char* folder, bool is_packed) {
    VM* vm = pk_current_vm;
    py_Ref folders = py_getdict(py_getmodule("sys"), py_name("path"));
    py_newlist(folders);
    py_newstr(py_list_emplace(folders), folder);
    if(vm->program_folder) c11_string__delete(vm->program_folder);
    vm->program_folder = is_packed ? c11_string__new(folder) : NULL;
}

// Look for packed modules in this folder too. It must be private to this process.
void py_add_packed_folder(const char* folder) {
    c11_vector__push(c11_string*, &pk_current_vm->packed_folders, c11_string__new(folder));
}

static void k_program_free(VM* vm) {
    if(vm->program_folder) c11_string__delete(vm->program_folder);
    for(int i = 0; i < vm->packed_folders.length; i++)
        c11_string__delete(c11__getitem(c11_string*, &vm->packed_folders, i));
    c11_vector__dtor(&vm->packed_folders);
}
