// Where imports look for source files, and what `sys.modules` decides (second part).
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

// Find the source of the module `path`, which is not a built-in one. A module in a package has
// the engine's own module of that package, or NULL, and the `__path__` that counts now.
static int k_find_source(c11_sv path, py_Ref parent, py_Ref folders, k_Source* source) {
    VM* vm = pk_current_vm;
    memset(source, 0, sizeof(k_Source));
    // `__import__("folder/module")` is not a way to reach other folders.
    if(memchr(path.data, '/', path.size)) return 0;
    c11_string* slashed = c11_sv__replace(path, '.', '/');
    const char *name = slashed->data, *packed = slashed->data;
    c11_sv own = {0};
    bool has_own = false;
    int found = 0;
    if(folders) {
        name += c11_sv__rindex(path, '.') + 1;
        py_ModuleInfo* info = parent ? py_touserdata(parent) : NULL;
        py_Ref file = parent ? py_getdict(parent, py_name("__file__")) : NULL;
        if(info && info->is_packed) {
            if(file && py_isstr(file)) {
                own = py_tosv(file);
                int slash = c11_sv__rindex(own, '/');
                own.size = slash < 0 ? 0 : slash;
                has_own = true;
            }
        } else if(file || !info) {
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

/************ sys.modules ************/

// The engine keeps its own list of modules, `vm->modules`. Native code asks that list with
// py_getmodule() and py_import(), so nothing that a program puts in `sys.modules` reaches it. An
// import of the program asks `sys.modules` first, see pk_import().

// Look for a module in `sys.modules`. Returns 1 with the value, 0, or -1 for an exception.
static int k_get_loaded(const char* path) {
    VM* vm = pk_current_vm;
    py_Ref modules = pk_sys_modules();
    if(!modules) return 0;
    int found = py_dict_getitem_by_str(&vm->loaded, path);
    if(found == 0 && modules->_obj != vm->loaded._obj) {
        found = py_dict_getitem_by_str(pk_sys_modules(), path);
    }
    return found;
}

// Remove a module whose code failed. The exception stays.
static void k_forget_module(const char* path, py_Ref module) {
    py_Ref slot = BinTree__try_get(&pk_current_vm->modules, (void*)path);
    if(slot && slot->type == tp_module && slot->_obj == module->_obj) py_newnil(slot);
    py_Ref modules = pk_sys_modules();
    if(modules) py_dict_delitem_by_str(modules, path);
}

// The attribute of a module, or of what a program put in its place. Returns 1, 0 or -1.
static int k_module_attribute(py_Ref module, const char* name) {
    if(module->type == tp_module) {
        py_Ref value = py_getdict(module, py_name(name));
        if(value) return py_assign(py_retval(), value), 1;
        if(!py_getdict(module, __getattr__)) return 0;
    }
    if(py_getattr(module, py_name(name))) return 1;
    if(!py_matchexc(tp_AttributeError)) return -1;
    py_clearexc(NULL);
    return 0;
}

static bool k_set_name_of_error(const char* path) {
    py_StackRef name = py_pushtmp();
    py_newstr(name, path);
    py_setdict(&pk_current_vm->unhandled_exc, py_name("name"), name);
    py_pop();
    return false;
}

static int k_import(const char* path_cstr, bool by_program);

// Load a module that is in no list yet. `parent` is on the stack, or NULL.
static int k_load_module(const char* path_cstr, py_StackRef parent, bool by_program) {
    VM* vm = pk_current_vm;
    c11_sv path = {path_cstr, strlen(path_cstr)};
    int last_dot = c11_sv__rindex(path, '.');
    py_Ref module = NULL;
    k_Source source = {0};
    const char* data = NULL;

    if(!k_check_type_room(K_MODULE_TYPES)) return -1;
    if(vm->callbacks.lazyimport) {
        k_module_imports++;
        module = vm->callbacks.lazyimport(path_cstr);
        k_module_imports--;
        if(!module && py_checkexc()) return -1;
    }
    if(!module) {
        k_module_imports++;
        module = pk_load_c_builtin_module(path_cstr);
        k_module_imports--;
        if(!module && py_checkexc()) return -1;
    }
    if(module) {
        c11__rtassert(py_istype(module, tp_module));
        pk_publish_module(path_cstr, module);
        py_push(module);
    } else {
        // Kipferl imports source files only.
        data = load_kPythonLib(path_cstr);
        if(data) {
            c11_string* slashed = c11_sv__replace(path, '.', '/');
            source.filename = c11_string__new3("%s.py", slashed->data);
            c11_string__delete(slashed);
        } else {
            py_Ref package = NULL;
            if(parent) {
                package = py_getmodule(py_name2str(py_namev((c11_sv){path.data, last_dot})));
                int found = k_module_attribute(parent, "__path__");
                if(found == -1) return -1;
                if(found == 0) py_newlist(py_retval());
                py_push(py_retval());
            }
            int res = k_find_source(path, package, parent ? py_peek(-1) : NULL, &source);
            if(parent) py_pop();
            if(res != 1) return res;
        }

        module = pk_newmodule(path_cstr, false, source.folder != NULL);
        py_ModuleInfo* info = py_touserdata(module);
        info->is_packed = source.is_packed;
        info->is_source = data == NULL;
        py_push(module);  // the program may remove it from both lists while it runs
        py_newstr(py_emplacedict(module, py_name("__file__")), source.filename->data);
        if(source.folder) {
            py_newstr(py_pushtmp(), source.folder->data);
            py_list_append(py_getdict(module, py_name("__path__")), py_peek(-1));
            py_pop();
        }
        bool ok = data ? py_exec(data, source.filename->data, EXEC_MODE, module)
                       : k_run_source(&source, EXEC_MODE, module);
        k_source_free(&source);
        if(!ok) {
            // Only the failing attempt goes. Modules that it imported stay, and functions and
            // classes that got out keep the globals of this attempt.
            k_forget_module(path_cstr, module);
            py_pop();
            return -1;
        }
        if(by_program) {
            // A module can put something else in its place.
            int found = k_get_loaded(path_cstr);
            if(found == 0) {
                py_newstr(py_retval(), path_cstr);
                KeyError(py_retval());
            }
            if(found != 1) {
                py_pop();
                return -1;
            }
            *py_peek(-1) = *py_retval();
        }
    }
    if(parent) {
        py_Name name = py_name(path_cstr + last_dot + 1);
        if(parent->type == tp_module) {
            py_setdict(parent, name, py_peek(-1));
        } else if(!py_setattr(parent, name, py_peek(-1))) {
            if(!py_matchexc(tp_AttributeError)) {
                py_pop();
                return -1;
            }
            py_clearexc(NULL);  // CPython warns here
        }
    }
    py_assign(py_retval(), py_peek(-1));
    py_pop();
    return 1;
}

// Look for the module in the list that counts. Returns 1, 0 or -1.
static int k_find_loaded(const char* path, bool by_program) {
    if(by_program) return k_get_loaded(path);
    py_Ref module = py_getmodule(path);
    if(!module) return 0;
    py_assign(py_retval(), module);
    return 1;
}

static int k_import_absolute(const char* path_cstr, bool by_program) {
    int found = k_find_loaded(path_cstr, by_program);
    if(found == -1) return -1;
    if(found == 1) {
        if(!by_program || !py_isnone(py_retval())) return 1;
        py_exception(pk_vm_module_not_found_type(), "import of %s halted; None in sys.modules",
                     path_cstr);
        return k_set_name_of_error(path_cstr), -1;
    }

    c11_sv path = {path_cstr, strlen(path_cstr)};
    int last_dot = c11_sv__rindex(path, '.');
    if(last_dot != -1) {
        const char* parent_path = py_name2str(py_namev((c11_sv){path.data, last_dot}));
        found = k_find_loaded(parent_path, by_program);
        if(found == -1) return -1;
        if(found == 0) {
            int res = k_import(parent_path, by_program);
            if(res == 0) return pk_module_not_found(parent_path), -1;  // as in CPython
            if(res != 1) return res;
            // The code of the package can import the module, or put it there.
            py_push(py_retval());
            found = k_find_loaded(path_cstr, by_program);
            if(found != 0) {
                py_pop();
                return found;
            }
        } else {
            py_push(py_retval());
        }
        found = k_module_attribute(py_peek(-1), "__path__");
        if(found == 0) {
            py_exception(pk_vm_module_not_found_type(),
                         "No module named '%s'; '%s' is not a package", path_cstr, parent_path);
            k_set_name_of_error(path_cstr);
            found = -1;
        }
        if(found == -1) {
            py_pop();
            return -1;
        }
    }

    // A program that removes a module from `sys.modules` wants it again. A built-in module is made
    // of native parts that exist once, so it comes back as it was.
    py_Ref known = py_getmodule(path_cstr);
    int res;
    if(known && ((py_ModuleInfo*)py_touserdata(known))->is_source) {
        py_newnil(BinTree__try_get(&pk_current_vm->modules, (void*)path_cstr));
        known = NULL;
    }
    if(known) {
        pk_publish_module(path_cstr, known);
        if(last_dot != -1 && py_peek(-1)->type == tp_module) {
            py_setdict(py_peek(-1), py_name(path_cstr + last_dot + 1), known);
        }
        py_assign(py_retval(), known);
        res = 1;
    } else {
        res = k_load_module(path_cstr, last_dot != -1 ? py_peek(-1) : NULL, by_program);
    }
    if(last_dot != -1) py_pop();
    return res;
}

static int k_import(const char* path_cstr, bool by_program) {
    VM* vm = pk_current_vm;
    c11_sv path = {path_cstr, strlen(path_cstr)};
    if(path.size == 0) return ImportError("empty module name"), -1;
    if(path.size > PK_MAX_MODULE_PATH_LEN) return ImportError("module path is too long"), -1;
    if(path.data[0] != '.') {
        if(path.data[path.size - 1] == '.' || strstr(path_cstr, "..") != NULL)
            return ImportError("invalid module name '%s'", path_cstr), -1;
        return k_import_absolute(path_cstr, by_program);
    }

    // Names retain leading dots because public py_import has no level argument.
    int dots = 0;
    while(dots < path.size && path.data[dots] == '.')
        dots++;
    if(!vm->top_frame)
        return ImportError("attempted relative import with no known parent package"), -1;
    py_ModuleInfo* mi = py_touserdata(vm->top_frame->module);
    c11_sv package = c11_string__sv(mi->package);
    if(package.size == 0)
        return ImportError("attempted relative import with no known parent package"), -1;
    for(int i = 1; i < dots; i++) {
        int dot = c11_sv__rindex(package, '.');
        if(dot == -1)
            return ImportError("attempted relative import beyond top-level package"), -1;
        package.size = dot;
    }
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    c11_sbuf__write_sv(&buf, package);
    if(dots < path.size) {
        c11_sbuf__write_char(&buf, '.');
        c11_sbuf__write_sv(&buf, c11_sv__slice(path, dots));
    }
    c11_string* absolute = c11_sbuf__submit(&buf);
    int res = k_import(absolute->data, by_program);
    c11_string__delete(absolute);
    return res;
}

// Import a module for native code, which must get the real one.
int py_import(const char* path) { return k_import(path, false); }

// Import a module as an `import` statement does. The result can be any object. While a built-in
// module loads, its code gets the real modules: it must not fail half-way. In a function of the
// library, an import is like one of the program.
PK_API int pk_import(const char* path) { return k_import(path, k_module_imports == 0); }

/************ from-imports ************/

// The full name of `name` in a module, or NULL if the module has no name. Free it.
static c11_string* k_name_in_module(py_Ref module, c11_sv name, int* status) {
    *status = k_module_attribute(module, "__name__");
    if(*status != 1 || !py_isstr(py_retval())) return NULL;
    return c11_string__new3("%v.%v", py_tosv(py_retval()), name);
}

// `from module import name`: an attribute, or a module in a package
static bool pk_import_from(py_Ref module, py_Name name) {
    if(py_getattr(module, name)) return true;
    if(!py_matchexc(tp_AttributeError)) return false;
    py_clearexc(NULL);
    int status;
    c11_string* path = k_name_in_module(module, py_name2sv(name), &status);
    if(status == -1) return false;
    if(path) {
        int is_package = k_module_attribute(module, "__path__");
        int res = is_package == 1 && path->size <= PK_MAX_MODULE_PATH_LEN && path->data[0] != '.'
                      ? pk_import(path->data)
                      : is_package;
        if(res == 0) res = k_get_loaded(path->data);
        c11_string__delete(path);
        if(res != 0) return res == 1;
    }
    // CPython's error, with its `name` and `path`
    py_StackRef owner = py_pushtmp();
    status = k_module_attribute(module, "__name__");
    if(status == 1 && py_isstr(py_retval())) *owner = *py_retval();
    else py_newnone(owner);
    py_StackRef file = py_pushtmp();
    if(status != -1) status = k_module_attribute(module, "__file__");
    if(status == 1 && py_isstr(py_retval())) *file = *py_retval();
    else py_newnone(file);
    if(status == -1) {
        py_shrink(2);
        return false;
    }
    ImportError("cannot import name '%n' from '%v' (%v)", name,
                py_isnone(owner) ? (c11_sv){"<unknown module name>", 21} : py_tosv(owner),
                py_isnone(file) ? (c11_sv){"unknown location", 16} : py_tosv(file));
    py_setdict(&pk_current_vm->unhandled_exc, py_name("name"), owner);
    py_setdict(&pk_current_vm->unhandled_exc, py_name("path"), file);
    py_shrink(2);
    return false;
}

// Import the modules that a from-list names. Imported code may change the list, so every round
// reads it again. `module` is on the stack.
static bool pk_import_fromlist(py_StackRef module, py_Ref fromlist, bool recursive) {
    py_TValue* names;
    int count = pk_arrayview(fromlist, &names);
    if(count == -1) return TypeError("__import__ fromlist must be a list or tuple");
    py_push(fromlist);
    int is_package = k_module_attribute(module, "__path__");
    bool ok = is_package != -1;
    for(int i = 0; ok; i++) {
        count = pk_arrayview(py_peek(-1), &names);
        if(i >= count) break;
        if(!py_isstr(&names[i])) {
            ok = TypeError("__import__ fromlist items must be str");
            break;
        }
        c11_sv name = py_tosv(&names[i]);
        if(memchr(name.data, 0, name.size)) {
            ok = ImportError("fromlist name contains a NUL byte");
            break;
        }
        if(!is_package) continue;
        if(name.size == 1 && name.data[0] == '*') {
            int found = recursive ? 0 : k_module_attribute(module, "__all__");
            if(found == 1) {
                py_push(py_retval());
                ok = pk_import_fromlist(module, py_peek(-1), true);
                py_pop();
            } else {
                ok = found == 0;
            }
            continue;
        }
        py_Name attribute = py_namev(name);
        int found = module->type == tp_module && py_getdict(module, attribute)
                        ? 1
                        : k_module_attribute(module, py_name2str(attribute));
        if(found == 0) {
            c11_string* child = k_name_in_module(module, py_name2sv(attribute), &found);
            if(child) {
                found = pk_import(child->data);
                c11_string__delete(child);
            }
        }
        ok = found != -1;
    }
    py_pop();
    return ok;
}

// `from module import *`. `module` is on the stack.
static bool k_import_star(py_Frame* frame, py_StackRef module) {
    py_Ref star = py_newtuple(py_pushtmp(), 1);
    py_newstr(star, "*");
    bool ok = pk_import_fromlist(module, py_peek(-1), false);
    py_pop();
    if(!ok) return false;
    int found = k_module_attribute(module, "__all__");
    if(found == -1) return false;
    if(found == 0 && module->type == tp_module) {
        NameDict* dict = PyObject__dict(module->_obj);
        for(int i = 0; i < dict->used; i++) {
            NameDict_KV* kv = &dict->items[i];
            if(kv->key == NULL) continue;
            c11_sv name = py_name2sv(kv->key);
            if(name.size == 0 || name.data[0] == '_') continue;
            if(!Frame__setglobal(frame, kv->key, &kv->value)) return false;
        }
        return true;
    }
    bool skips_private = found == 0;
    if(found == 0) {
        found = k_module_attribute(module, "__dict__");
        if(found == -1) return false;
        if(found == 0) {
            return ImportError("from-import-* object has no __dict__ and no __all__");
        }
        py_push(py_retval());
        ok = py_tpcall(tp_list, 1, py_peek(-1));
        py_pop();
        if(!ok) return false;
    }
    py_push(py_retval());
    py_TValue* names;
    for(int i = 0; ok; i++) {
        int count = pk_arrayview(py_peek(-1), &names);
        if(count == -1) {
            ok = TypeError("'__all__' must be a list or tuple, got '%t'", py_peek(-1)->type);
            break;
        }
        if(i >= count) break;
        if(!py_isstr(&names[i])) {
            ok = TypeError("Item in __all__ must be str, not %t", names[i].type);
            break;
        }
        py_Name name = py_namev(py_tosv(&names[i]));
        if(skips_private && py_name2str(name)[0] == '_') continue;
        ok = py_getattr(module, name) && Frame__setglobal(frame, name, py_retval());
    }
    py_pop();
    return ok;
}

// importlib.reload()
bool py_importlib_reload(py_Ref argument) {
    // Functions keep a pointer to the module, so it must be the engine's own.
    py_Ref module = ((py_ModuleInfo*)py_touserdata(argument))->self;
    // The name, because the code that runs can free the text of the module
    const char* path = py_name2str(py_name(((py_ModuleInfo*)py_touserdata(module))->path->data));
    int status = k_get_loaded(path);
    if(status == -1) return false;
    if(status == 0 || !py_isidentical(py_retval(), module)) {
        ImportError("module %s not in sys.modules", path);
        return k_set_name_of_error(path);
    }
    py_push(module);
    int last_dot = c11_sv__rindex((c11_sv){path, strlen(path)}, '.');
    py_Ref parent = NULL;
    if(last_dot != -1) {
        const char* parent_path = py_name2str(py_namev((c11_sv){path, last_dot}));
        parent = py_getmodule(parent_path);
        status = k_get_loaded(parent_path);
        if(status == 0) {
            ImportError("parent '%s' not in sys.modules", parent_path);
            k_set_name_of_error(parent_path);
        }
        if(status == 1) {
            py_push(py_retval());
            status = py_getattr(py_peek(-1), py_name("__path__"));
            py_pop();
        }
        if(status != 1) {
            py_pop();
            return false;
        }
        py_push(py_retval());
    }
    k_Source source;
    status = k_find_source((c11_sv){path, strlen(path)}, parent, parent ? py_peek(-1) : NULL,
                           &source);
    if(last_dot != -1) py_pop();
    if(status == 0) {
        bool is_source = ((py_ModuleInfo*)py_touserdata(module))->is_source;
        py_exception(is_source ? pk_vm_module_not_found_type() : tp_ImportError,
                     is_source ? "spec not found for the module '%s'"
                               : "Kipferl cannot reload the built-in module '%s'",
                     path);
        k_set_name_of_error(path);
    }
    bool ok = false;
    if(status == 1) {
        // Clearing the module first would remove classes that RELOAD_MODE needs.
        ok = k_run_source(&source, RELOAD_MODE, module);
        k_source_free(&source);
        if(ok) {
            status = k_get_loaded(path);
            if(status == 0) {
                py_newstr(py_retval(), path);
                KeyError(py_retval());
            }
            ok = status == 1;
        }
    }
    py_pop();
    return ok;
}

/************ module objects ************/

static void py_ModuleInfo__dtor(py_ModuleInfo* mi) {
    c11_string__delete(mi->package);
    c11_string__delete(mi->path);
}

static c11_sv k_module_name(py_Ref module) {
    py_Ref name = py_getdict(module, __name__);
    if(name && py_isstr(name)) return py_tosv(name);
    return c11_string__sv(((py_ModuleInfo*)py_touserdata(module))->path);
}

static bool module__repr__(int argc, py_Ref argv) {
    PY_CHECK_ARGC(1);
    py_TValue name;
    py_newstrv(&name, k_module_name(argv));
    if(!py_repr(&name)) return false;
    c11_sbuf buf;
    c11_sbuf__ctor(&buf);
    pk_sprintf(&buf, "<module %v>", py_tosv(py_retval()));
    return c11_sbuf__py_submit(&buf, py_retval());
}

// A module that a program makes. The engine does not list it, and only the program can put it in
// `sys.modules`. It is empty until `__init__`, which also gives it its name.
static bool module__new__(int argc, py_Ref argv) {
    if(argc == 0 || argv->type != tp_type || !py_issubclass(py_totype(argv), tp_module)) {
        return TypeError("module.__new__(X): X is not a subtype of module");
    }
    py_ModuleInfo* mi = py_newobject(py_retval(), py_totype(argv), -1, sizeof(py_ModuleInfo));
    memset(mi, 0, sizeof(py_ModuleInfo));
    mi->package = c11_string__new("");
    mi->path = c11_string__new("?");
    mi->value = *py_retval();
    mi->self = &mi->value;
    mi->is_source = true;  // no native part of the engine is behind it
    return true;
}

static bool module__init__(int argc, py_Ref argv) {
    if(argc == 1) return TypeError("module() missing required argument 'name' (pos 1)");
    if(argc > 3) return TypeError("module() takes at most 2 arguments (%d given)", argc - 1);
    if(!py_isstr(&argv[1])) {
        return TypeError("module() argument 'name' must be str, not %s",
                         py_isnone(&argv[1]) ? "None" : py_tpname(argv[1].type));
    }
    py_ModuleInfo* mi = py_touserdata(argv);
    // Only once: code that runs in the module can still use the old text
    if(c11__sveq2(c11_string__sv(mi->path), "?")) {
        c11_string__delete(mi->path);
        mi->path = c11_string__new2(py_tosv(&argv[1]).data, py_tosv(&argv[1]).size);
    }
    py_setdict(argv, __name__, &argv[1]);
    py_setdict(argv, py_name("__doc__"), argc == 3 ? &argv[2] : py_None());
    py_setdict(argv, __package__, py_None());
    py_setdict(argv, py_name("__loader__"), py_None());
    py_setdict(argv, py_name("__spec__"), py_None());
    py_newnone(py_retval());
    return true;
}

py_Type pk_module__register() {
    py_Type type = pk_newtype("module", tp_object, NULL, (py_Dtor)py_ModuleInfo__dtor, false, false);
    py_bindmagic(type, __new__, module__new__);
    py_bindmagic(type, __init__, module__init__);
    py_bindmagic(type, __repr__, module__repr__);
    return type;
}

/************ the folders ************/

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
