// Scopes and names. Included by compiler.c.
//
// One walk over the tree records how each scope uses each name, a second step decides where every
// name lives. A variable that an inner function uses is a cell: its local slot holds a cell object,
// and the inner function receives that cell when it is created, so both see every assignment.
//
// A list, set or dict comprehension inside a function runs in the frame of that function, with
// slots of its own. Everywhere else a comprehension is a function, as is every generator expression.

typedef enum KScopeKind { KSC_MODULE, KSC_CLASS, KSC_FUNCTION, KSC_COMP } KScopeKind;

enum {
    KSF_BOUND = 1,       // assigned in this scope
    KSF_PARAM = 2,
    KSF_GLOBAL = 4,      // declared global
    KSF_NONLOCAL = 8,    // declared nonlocal
    KSF_USED = 16,
    KSF_CELL = 32,       // bound here and used by an inner function
    KSF_FREE = 64,       // comes from an enclosing function
    KSF_ANNOTATED = 128,
};

typedef struct KSym {
    py_Name name;
    int flags;
    int slot;  // local slot, or index among the free variables
    int free;  // index among the free variables if KSF_FREE
    int line;
    const KNode* declared;  // the `nonlocal` statement
    struct KSym* next;  // same hash bucket
} KSym;

#define K_SCOPE_BUCKETS 32

struct KScope {
    KScopeKind kind;
    bool inlined;    // a comprehension in the frame of the enclosing function
    bool generator;
    bool class_cell;  // a class whose methods use `__class__` or super()
    int n_free;
    KScope* parent;
    py_Name private_class;  // the innermost class, for names like `__x`
    KSym** syms;            // in order of appearance
    int n;
    int capacity;
    KSym* buckets[K_SCOPE_BUCKETS];
    const char* what;  // for error messages about comprehensions
};

typedef struct KSymtable {
    KC* c;
    KScope** scopes;  // outer scopes first
    int n;
    int capacity;
} KSymtable;

static KSym* k_find_sym(const KScope* s, py_Name name) {
    KSym* sym = s->buckets[((uintptr_t)name >> 4) % K_SCOPE_BUCKETS];
    while(sym && sym->name != name)
        sym = sym->next;
    return sym;
}

static KSym* k_add_sym(KC* c, KScope* s, py_Name name, int flags, int line) {
    KSym* sym = k_find_sym(s, name);
    if(sym == NULL) {
        KSym** bucket = &s->buckets[((uintptr_t)name >> 4) % K_SCOPE_BUCKETS];
        sym = k_alloc(c, sizeof(KSym));
        *sym = (KSym){.name = name, .slot = -1, .line = line, .next = *bucket};
        *bucket = sym;
        K_PUSH(c, s->syms, s->n, s->capacity, sym);
    }
    sym->flags |= flags;
    return sym;
}

static KScope* k_new_scope(KSymtable* t, KScope* parent, KScopeKind kind) {
    KScope* s = k_alloc(t->c, sizeof(KScope));
    s->kind = kind;
    s->parent = parent;
    s->private_class = parent ? parent->private_class : NULL;
    K_PUSH(t->c, t->scopes, t->n, t->capacity, s);
    return s;
}

// `__x` inside `class A` means `_A__x`
static py_Name k_mangle(KC* c, const KScope* s, py_Name name) {
    if(s->private_class == NULL) return name;
    c11_sv text = py_name2sv(name);
    if(text.size < 3 || text.data[0] != '_' || text.data[1] != '_') return name;
    if(text.data[text.size - 1] == '_' && text.data[text.size - 2] == '_') return name;
    if(memchr(text.data, '.', (size_t)text.size)) return name;
    c11_sv owner = py_name2sv(s->private_class);
    while(owner.size && owner.data[0] == '_')
        owner.data++, owner.size--;
    if(owner.size == 0) return name;
    char* mangled = k_alloc(c, (size_t)(owner.size + text.size + 2));
    mangled[0] = '_';
    memcpy(mangled + 1, owner.data, (size_t)owner.size);
    memcpy(mangled + 1 + owner.size, text.data, (size_t)text.size);
    return py_namev((c11_sv){mangled, owner.size + text.size + 1});
}

static void k_visit(KSymtable* t, KScope* s, KNode* n);

// The `optimize` of compile(): 1 leaves out `assert`, 2 also docstrings
static int k_optimize;

// `__debug__` is a constant, True without `optimize`: nothing can bind it
static bool k_is_debug(py_Name name) { return name == py_name("__debug__"); }

#define k_check_binding(c, name, ...)                                                              \
    do {                                                                                           \
        if(k_is_debug(name)) k_error(c, __VA_ARGS__, "cannot assign to __debug__");                \
    } while(0)

static void k_visit_list(KSymtable* t, KScope* s, const KList* list) {
    for(int i = 0; i < list->n; i++)
        k_visit(t, s, list->v[i]);
}

static bool k_binds(const KScope* s, py_Name name) {
    const KSym* sym = k_find_sym(s, name);
    return sym && (sym->flags & KSF_BOUND);
}

static void k_use(KSymtable* t, KScope* s, py_Name name, int line) {
    while(s->inlined && !k_binds(s, name))
        s = s->parent;
    k_add_sym(t->c, s, name, KSF_USED, line);
}

static void k_bind(KSymtable* t, KScope* s, py_Name name, int line) {
    k_add_sym(t->c, s, k_mangle(t->c, s, name), KSF_BOUND, line);
}

static void k_visit_target(KSymtable* t, KScope* s, KNode* n) {
    switch(n->kind) {
        case KE_NAME:
            k_check_binding(t->c, n->name, K_AT(n));
            k_bind(t, s, n->name, n->line);
            break;
        case KE_ATTR:
            k_check_binding(t->c, n->name, K_AT(n));
            k_visit(t, s, n);
            break;
        case KE_STARRED: k_visit_target(t, s, n->a); break;
        case KE_TUPLE:
        case KE_LIST:
            for(int i = 0; i < n->l.n; i++)
                k_visit_target(t, s, n->l.v[i]);
            break;
        default: k_visit(t, s, n); break;
    }
}

static void k_visit_deleted(KSymtable* t, KScope* s, KNode* n) {
    if(n->kind == KE_TUPLE || n->kind == KE_LIST) {
        for(int i = 0; i < n->l.n; i++)
            k_visit_deleted(t, s, n->l.v[i]);
    } else if(n->kind == KE_NAME) {
        if(k_is_debug(n->name)) k_error(t->c, K_AT(n), "cannot delete __debug__");
        k_bind(t, s, n->name, n->line);
    } else {
        k_visit(t, s, n);
    }
}

static void k_visit_annotation(KSymtable* t, KScope* s, KNode* n) {
    if(n && !t->c->future_annotations) k_visit(t, s, n);
}

static void k_visit_params(KSymtable* t, KScope* outer, KScope* inner, KParams* p, int line) {
    for(int i = 0; i < p->n; i++) {
        if(p->v[i].value) k_visit(t, outer, p->v[i].value);
        k_visit_annotation(t, outer, p->v[i].annotation);
    }
    k_visit_annotation(t, outer, p->star.annotation);
    k_visit_annotation(t, outer, p->dstar.annotation);
    for(int i = 0; i < p->n + 2; i++) {
        py_Name name = i < p->n ? p->v[i].name : i == p->n ? p->star.name : p->dstar.name;
        if(name == NULL) continue;
        const KParam* param = i < p->n ? &p->v[i] : i == p->n ? &p->star : &p->dstar;
        k_check_binding(t->c, name, K_AT(param));
        name = k_mangle(t->c, inner, name);
        if(k_find_sym(inner, name)) {
            k_error(t->c, K_AT(param), "duplicate argument '%s' in function definition", py_name2str(name));
        }
        k_add_sym(t->c, inner, name, KSF_BOUND | KSF_PARAM, line);
    }
}

static bool k_frame_is_function(const KScope* s) {
    while(s->inlined)
        s = s->parent;
    return s->kind == KSC_FUNCTION || s->kind == KSC_COMP;
}

static void k_visit_comprehension(KSymtable* t, KScope* s, KNode* n) {
    KNode* first = n->l.v[0];
    k_visit(t, s, first->b);  // the first iterable belongs to the enclosing scope
    KScope* inner = k_new_scope(t, s, KSC_COMP);
    n->scope = inner;
    inner->inlined = n->kind != KE_GENEXP && k_frame_is_function(s);
    inner->generator = n->kind == KE_GENEXP;
    inner->what = k_describe(n);
    if(!inner->inlined) {
        k_add_sym(t->c, inner, py_name(".0"), KSF_BOUND | KSF_PARAM, n->line);
    }
    for(int i = 0; i < n->l.n; i++)
        k_visit_target(t, inner, n->l.v[i]->a);
    for(int i = 0; i < n->l.n; i++) {
        if(i > 0) k_visit(t, inner, n->l.v[i]->b);
        k_visit_list(t, inner, &n->l.v[i]->l);
    }
    k_visit(t, inner, n->a);
    if(n->b) k_visit(t, inner, n->b);
}

// `name := value`: a comprehension binds the name in the scope around it
static void k_visit_named(KSymtable* t, KScope* s, KNode* n) {
    k_visit(t, s, n->b);
    k_check_binding(t->c, n->a->name, K_AT(n->a));
    py_Name name = k_mangle(t->c, s, n->a->name);
    KScope* host = s;
    while(host->kind == KSC_COMP) {
        if(k_binds(host, name)) {
            k_error(t->c, K_AT(n->a),
                    "assignment expression cannot rebind comprehension iteration variable '%s'",
                    py_name2str(name));
        }
        host = host->parent;
    }
    if(host != s && host->kind == KSC_CLASS) {
        k_error(t->c, K_AT(n->a),
                "assignment expression within a comprehension cannot be used in a class body");
    }
    int outer = 0;
    if(host->kind == KSC_MODULE) {
        outer = KSF_GLOBAL;
    } else {
        KSym* sym = k_find_sym(host, name);
        outer = sym && (sym->flags & KSF_GLOBAL) ? KSF_GLOBAL : KSF_NONLOCAL;
    }
    for(KScope* q = s; q != host; q = q->parent) {
        if(!q->inlined) k_add_sym(t->c, q, name, outer, n->line);
    }
    k_add_sym(t->c, host, name, KSF_BOUND, n->line);
}

static void k_visit_yield(KSymtable* t, KScope* s, KNode* n) {
    if(s->kind == KSC_COMP) k_error(t->c, K_AT(n), "'yield' inside %s", s->what);
    if(s->kind != KSC_FUNCTION) k_error(t->c, K_AT(n), "'yield' outside function");
    s->generator = true;
    if(n->a) k_visit(t, s, n->a);
}

static void k_visit_declaration(KSymtable* t, KScope* s, KNode* n) {
    bool global = n->kind == KS_GLOBAL;
    const char* what = global ? "global" : "nonlocal";
    if(!global && s->kind == KSC_MODULE) {
        k_error(t->c, K_AT(n), "nonlocal declaration not allowed at module level");
    }
    for(int i = 0; i < n->l.n; i++) {
        py_Name name = k_mangle(t->c, s, n->l.v[i]->name);
        const char* text = py_name2str(name);
        KSym* sym = k_find_sym(s, name);
        int flags = sym ? sym->flags : 0;
        if(flags & KSF_PARAM) k_error(t->c, K_AT(n), "name '%s' is parameter and %s", text, what);
        if(flags & (global ? KSF_NONLOCAL : KSF_GLOBAL)) {
            k_error(t->c, K_AT(sym->declared), "name '%s' is nonlocal and global", text);
        }
        if(!(flags & (KSF_GLOBAL | KSF_NONLOCAL))) {
            if(flags & KSF_ANNOTATED) {
                k_error(t->c, K_AT(n), "annotated name '%s' can't be %s", text, what);
            }
            if(flags & KSF_USED) {
                k_error(t->c, K_AT(n), "name '%s' is used prior to %s declaration", text, what);
            }
            if(flags & KSF_BOUND) {
                k_error(t->c, K_AT(n), "name '%s' is assigned to before %s declaration", text, what);
            }
        }
        k_add_sym(t->c, s, name, global ? KSF_GLOBAL : KSF_NONLOCAL, n->line);
        k_find_sym(s, name)->declared = n;
    }
}

static void k_visit_pattern(KSymtable* t, KScope* s, KNode* n) {
    if(n == NULL) return;
    switch(n->kind) {
        case KP_VALUE: k_visit(t, s, n->a); return;
        case KP_SINGLETON: return;
        case KP_CAPTURE:
        case KP_STAR: break;
        case KP_CLASS:
            k_visit(t, s, n->a);
            for(int i = 0; i < n->l.n; i++)
                k_visit_pattern(t, s, n->l.v[i]);
            for(int i = 0; i < n->m.n; i++) {
                k_check_binding(t->c, n->m.v[i]->name, K_AT(n->m.v[i]));
                k_visit_pattern(t, s, n->m.v[i]->a);
            }
            return;
        case KP_MAPPING:
            for(int i = 0; i < n->l.n; i++) {
                k_visit(t, s, n->l.v[i]);
                k_visit_pattern(t, s, n->m.v[i]);
            }
            break;
        case KP_AS: k_visit_pattern(t, s, n->a); break;
        default:
            for(int i = 0; i < n->l.n; i++)
                k_visit_pattern(t, s, n->l.v[i]);
            return;
    }
    if(n->name == NULL) return;
    k_check_binding(t->c, n->name, K_AT(n));
    k_bind(t, s, n->name, n->line);
}

static void k_visit_function(KSymtable* t, KScope* s, KNode* n, KParams* params) {
    KScope* inner = k_new_scope(t, s, KSC_FUNCTION);
    n->scope = inner;
    k_visit_params(t, s, inner, params, n->line);
    if(n->kind == KE_LAMBDA) {
        k_visit(t, inner, n->a);
        return;
    }
    k_visit_annotation(t, s, n->b);
    k_visit_list(t, inner, &n->l);
}

static void k_visit(KSymtable* t, KScope* s, KNode* n) {
    if(n == NULL) return;
    KC* c = t->c;
    if(++c->depth > K_MAX_DEPTH * 4) k_error(c, K_AT(n), "too many nested expressions");
    switch((KKind)n->kind) {
        case KE_NONE:
        case KE_TRUE:
        case KE_FALSE:
        case KE_ELLIPSIS:
        case KE_INT:
        case KE_BIGINT:
        case KE_FLOAT:
        case KE_IMAG:
        case KE_STR:
        case KE_BYTES:
        case KE_ALIAS:
        case KS_PASS:
        case KS_BREAK:
        case KS_CONTINUE: break;
        case KE_NAME: {
            if(k_is_debug(n->name)) break;
            k_use(t, s, k_mangle(c, s, n->name), n->line);
            // super() finds its class through the cell of `__class__`
            if(s->kind != KSC_CLASS && s->kind != KSC_MODULE && s->private_class &&
               strcmp(py_name2str(n->name), "super") == 0) {
                k_use(t, s, py_name("__class__"), n->line);
            }
            break;
        }
        case KE_LAMBDA: k_visit_function(t, s, n, n->args); break;
        case KE_LISTCOMP:
        case KE_SETCOMP:
        case KE_DICTCOMP:
        case KE_GENEXP: k_visit_comprehension(t, s, n); break;
        case KE_NAMED: k_visit_named(t, s, n); break;
        case KE_YIELD:
        case KE_YIELDFROM: k_visit_yield(t, s, n); break;
        case KE_IFEXP:
        case KE_SLICE:
            k_visit(t, s, n->a);
            k_visit(t, s, n->b);
            k_visit(t, s, n->c);
            break;
        case KS_ASSIGN:
            k_visit(t, s, n->a);
            for(int i = 0; i < n->l.n; i++)
                k_visit_target(t, s, n->l.v[i]);
            break;
        case KS_AUGASSIGN:
            k_visit(t, s, n->b);
            k_visit(t, s, n->a);
            if(n->a->kind != KE_ATTR) k_visit_target(t, s, n->a);
            break;
        case KS_ANNASSIGN: {
            bool function = s->kind == KSC_FUNCTION;
            if(n->a->kind == KE_NAME) {
                k_check_binding(c, n->a->name, K_AT(n->a));
                py_Name name = k_mangle(c, s, n->a->name);
                KSym* sym = k_find_sym(s, name);
                if(sym && (sym->flags & (KSF_GLOBAL | KSF_NONLOCAL)) && n->flag &&
                   s->kind != KSC_MODULE) {
                    k_error(c, K_AT(n), "annotated name '%s' can't be %s", py_name2str(name),
                            sym->flags & KSF_GLOBAL ? "global" : "nonlocal");
                }
                if(n->flag || n->c) k_add_sym(c, s, name, KSF_BOUND | KSF_ANNOTATED, n->line);
            } else {
                k_visit_target(t, s, n->a);
            }
            if(!function) k_visit_annotation(t, s, n->b);
            k_visit(t, s, n->c);
            break;
        }
        case KS_DEL:
            for(int i = 0; i < n->l.n; i++)
                k_visit_deleted(t, s, n->l.v[i]);
            break;
        case KS_FOR:
            k_visit(t, s, n->b);
            k_visit_target(t, s, n->a);
            k_visit_list(t, s, &n->l);
            k_visit_list(t, s, &n->m);
            break;
        case KS_TRY:
            k_visit_list(t, s, &n->l);
            k_visit_list(t, s, &n->m);
            k_visit_list(t, s, &n->extra->orelse);
            k_visit_list(t, s, &n->extra->final);
            break;
        case KS_HANDLER:
            k_visit(t, s, n->a);
            if(n->name) {
                k_check_binding(c, n->name, K_AT(n));
                k_bind(t, s, n->name, n->line);
            }
            k_visit_list(t, s, &n->l);
            break;
        case KE_WITHITEM:
            k_visit(t, s, n->a);
            if(n->b) k_visit_target(t, s, n->b);
            break;
        case KS_IMPORT:
            for(int i = 0; i < n->l.n; i++) {
                KNode* alias = n->l.v[i];
                int size = (int)strcspn(alias->str, ".");
                py_Name name = alias->a ? alias->a->name : py_namev((c11_sv){alias->str, size});
                k_check_binding(c, name, K_AT(n));
                k_bind(t, s, name, n->line);
            }
            break;
        case KS_FROM:
            if(n->flag && s->kind != KSC_MODULE) {
                k_error(c, K_AT(n->m.v[0]), "import * only allowed at module level");
            }
            for(int i = 0; i < n->l.n; i++) {
                KNode* alias = n->l.v[i];
                py_Name name = alias->a ? alias->a->name : py_name(alias->str);
                k_check_binding(c, name, K_AT(n));
                k_bind(t, s, name, n->line);
            }
            break;
        case KS_GLOBAL:
        case KS_NONLOCAL: k_visit_declaration(t, s, n); break;
        case KE_DEFVALUE: k_visit(t, s, n->a); break;
        case KE_KEYWORD:
            if(n->name) k_check_binding(c, n->name, K_AT(n));
            k_visit(t, s, n->a);
            break;
        case KS_DEF:
            // a definition that is a value (KE_DEFVALUE) still reserves its name; that is harmless
            k_visit_list(t, s, &n->m);
            k_check_binding(c, n->name, K_AT(n));
            if(!n->flag) k_bind(t, s, n->name, n->line);
            k_visit_function(t, s, n, n->args);
            break;
        case KS_CLASS: {
            k_visit_list(t, s, &n->m);
            k_check_binding(c, n->name, K_AT(n));
            if(!n->flag) k_bind(t, s, n->name, n->line);
            k_visit(t, s, n->a);
            KScope* inner = k_new_scope(t, s, KSC_CLASS);
            inner->private_class = n->name;
            n->scope = inner;
            k_visit_list(t, inner, &n->l);
            break;
        }
        case KS_MATCH:
            k_visit(t, s, n->a);
            k_visit_list(t, s, &n->l);
            break;
        case KS_CASE:
            k_visit_pattern(t, s, n->a);
            k_visit(t, s, n->b);
            k_visit_list(t, s, &n->l);
            break;
        default:
            // every other node visits its children in order
            k_visit(t, s, n->a);
            k_visit(t, s, n->b);
            k_visit_list(t, s, &n->l);
            k_visit_list(t, s, &n->m);
            break;
    }
    c->depth--;
}

// Find the scope that a name of `s` comes from, and pass its cell through the scopes in between.
static void k_resolve(KSymtable* t, KScope* s, KSym* sym) {
    if(s->inlined || s->kind == KSC_MODULE) return;
    if(sym->flags & KSF_GLOBAL) return;
    bool nonlocal = sym->flags & KSF_NONLOCAL;
    if((sym->flags & KSF_BOUND) && !nonlocal) return;
    bool is_class = strcmp(py_name2str(sym->name), "__class__") == 0;
    KScope* owner = NULL;
    for(KScope* p = s->parent; p; p = p->parent) {
        if(p->kind == KSC_MODULE) break;
        if(p->kind == KSC_CLASS) {
            if(!is_class) continue;
            p->class_cell = true;
            owner = p;
            break;
        }
        KSym* found = k_find_sym(p, sym->name);
        if(found == NULL || (found->flags & KSF_NONLOCAL)) continue;
        if(found->flags & KSF_GLOBAL) break;
        if(!(found->flags & KSF_BOUND)) continue;
        found->flags |= KSF_CELL;
        owner = p;
        break;
    }
    if(owner == NULL) {
        if(nonlocal) {
            k_error(t->c, K_AT(sym->declared), "no binding for nonlocal '%s' found", py_name2str(sym->name));
        }
        return;
    }
    sym->flags |= KSF_FREE;
    for(KScope* p = s->parent; p != owner; p = p->parent) {
        if(!p->inlined) k_add_sym(t->c, p, sym->name, KSF_FREE, sym->line);
    }
}

static KScope* k_build_symtable(KC* c, KList* body) {
    KSymtable t = {.c = c};
    KScope* module = k_new_scope(&t, NULL, KSC_MODULE);
    k_visit_list(&t, module, body);
    for(int i = 0; i < t.n; i++) {
        // k_resolve adds names to outer scopes only, so the count of this one is stable
        for(int j = 0; j < t.scopes[i]->n; j++)
            k_resolve(&t, t.scopes[i], t.scopes[i]->syms[j]);
    }
    for(int i = 0; i < t.n; i++) {
        KScope* s = t.scopes[i];
        for(int j = 0; j < s->n; j++) {
            if(s->syms[j]->flags & KSF_FREE) s->syms[j]->free = s->n_free++;
        }
    }
    return module;
}
