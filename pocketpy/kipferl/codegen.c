// Kipferl's code generator: from the syntax tree to PocketPy bytecode. Included by compiler.c.

typedef struct KLabel {
    int position;  // -1 until the label is placed
    int* jumps;    // instructions that jump here
    int n;
    int capacity;
} KLabel;

// What `break`, `continue` and `return` have to undo, innermost last
typedef enum KBlockKind {
    KB_WHILE,
    KB_FOR,       // the iterator is on the stack
    KB_TRY,       // a try statement or an except clause: one entry on the exception stack
    KB_NAMED,     // the body of `except E as name`: two entries, and the name is deleted
    KB_FINALLY,   // the body of a try with a finally clause
    KB_WITH,      // the context manager is on the stack
    KB_VALUE,     // the value being returned is on the stack
} KBlockKind;

typedef struct KBlock {
    KBlockKind kind;
    KLabel* next;  // continue
    KLabel* end;   // break
    KNode* node;   // KS_TRY with a finally clause
    py_Name name;
} KBlock;

typedef struct KHidden {
    py_Name name;
    int slot;
    bool active;
} KHidden;

typedef struct KConst {
    const char* str;
    int len;
    int index;
    struct KConst* next;
} KConst;

#define K_CONST_BUCKETS 64

typedef struct KUnit {
    KC* c;
    struct KUnit* parent;
    CodeObject* co;
    FuncDecl* decl;  // NULL for a module
    KScope* scope;   // the current one: inside a comprehension, its scope
    bool dynamic;    // source of exec() and eval(): module names go through the locals
    const char* qualname;
    KBlock* blocks;
    int n_blocks;
    int cap_blocks;
    KHidden* hidden;  // slots of comprehension variables, reused by name
    int n_hidden;
    int cap_hidden;
    KConst* consts[K_CONST_BUCKETS];
    int line;
} KUnit;

static void k_gen(KUnit* u, KNode* n);
static void k_gen_statements(KUnit* u, const KList* list);
static void k_gen_statement(KUnit* u, KNode* n);
static void k_gen_store(KUnit* u, KNode* n);

/************ instructions ************/

static int k_emit(KUnit* u, Opcode op, int arg) {
    if(arg < 0 || arg > UINT16_MAX) k_error(u->c, K_LINE(u->line), "code is too large to compile");
    Bytecode bc = {(uint16_t)op, (uint16_t)arg};
    BytecodeEx ex = {u->line, 0};
    c11_vector__push(Bytecode, &u->co->codes, bc);
    c11_vector__push(BytecodeEx, &u->co->codes_ex, ex);
    return u->co->codes.length - 1;
}

static KLabel* k_label(KUnit* u) {
    KLabel* label = k_alloc(u->c, sizeof(KLabel));
    label->position = -1;
    return label;
}

static void k_patch(KUnit* u, int jump, int target) {
    int offset = target - jump;
    if(offset < INT16_MIN || offset > INT16_MAX) {
        k_error(u->c, K_LINE(u->line), "code is too large to compile");
    }
    c11__at(Bytecode, &u->co->codes, jump)->arg = (uint16_t)(int16_t)offset;
}

static void k_jump(KUnit* u, Opcode op, KLabel* label) {
    int jump = k_emit(u, op, 0);
    if(label->position >= 0) k_patch(u, jump, label->position);
    else K_PUSH(u->c, label->jumps, label->n, label->capacity, jump);
}

static void k_place(KUnit* u, KLabel* label) {
    label->position = u->co->codes.length;
    for(int i = 0; i < label->n; i++)
        k_patch(u, label->jumps[i], label->position);
}

static int k_name_index(KUnit* u, py_Name name) { return CodeObject__add_name(u->co, name); }

static py_Name k_private(KUnit* u, py_Name name) { return k_mangle(u->c, u->scope, name); }

/************ constants ************/

static int k_add_const(KUnit* u, const py_TValue* value) {
    c11_vector__push(py_TValue, &u->co->consts, *value);
    return u->co->consts.length - 1;
}

static int k_add_string(KUnit* u, const char* s, int len) {
    uint32_t hash = 5381;
    for(int i = 0; i < len; i++)
        hash = hash * 33 + (unsigned char)s[i];
    KConst** bucket = &u->consts[hash % K_CONST_BUCKETS];
    for(KConst* k = *bucket; k; k = k->next) {
        if(k->len == len && memcmp(k->str, s, (size_t)len) == 0) return k->index;
    }
    py_TValue value;
    py_newstrv(&value, (c11_sv){s, len});
    KConst* k = k_alloc(u->c, sizeof(KConst));
    *k = (KConst){.str = s, .len = len, .index = k_add_const(u, &value), .next = *bucket};
    *bucket = k;
    return k->index;
}

static void k_gen_string(KUnit* u, const char* s, int len) {
    k_emit(u, OP_LOAD_CONST, k_add_string(u, s, len));
}

// Fold `n` to a constant, if it is one. Tuples of constants are constants too. The garbage
// collector does not run during a compilation, so `out` needs no root.
static bool k_constant(KNode* n, py_TValue* out) {
    switch(n->kind) {
        case KE_NONE: py_newnone(out); return true;
        case KE_TRUE: py_newbool(out, true); return true;
        case KE_FALSE: py_newbool(out, false); return true;
        case KE_ELLIPSIS: py_newellipsis(out); return true;
        case KE_INT: py_newint(out, n->i); return true;
        case KE_FLOAT: py_newfloat(out, n->f); return true;
        case KE_STR: py_newstrv(out, (c11_sv){n->str, n->len}); return true;
        case KE_BYTES: {
            unsigned char* p = py_newbytes(out, n->len);
            memcpy(p, n->str, (size_t)n->len);
            return true;
        }
        case KE_TUPLE: {
            for(int i = 0; i < n->l.n; i++) {
                KKind kind = (KKind)n->l.v[i]->kind;
                if(kind > KE_BYTES && kind != KE_TUPLE && kind != KE_UNARY) return false;
            }
            py_TValue items[32];
            if(n->l.n > 32) return false;
            for(int i = 0; i < n->l.n; i++) {
                if(!k_constant(n->l.v[i], &items[i])) return false;
            }
            py_Ref p = py_newtuple(out, n->l.n);
            for(int i = 0; i < n->l.n; i++)
                p[i] = items[i];
            return true;
        }
        case KE_UNARY: {
            KNode* a = n->a;
            if(n->op == KU_NEG && a->kind == KE_BIGINT && a->i == INT64_MIN) {
                py_newint(out, INT64_MIN);
                return true;
            }
            if(a->kind != KE_INT && a->kind != KE_FLOAT && a->kind != KE_UNARY) return false;
            if(!k_constant(a, out)) return false;
            if(out->type == tp_int) {
                if(n->op == KU_NEG && out->_i64 != INT64_MIN) out->_i64 = -out->_i64;
                else if(n->op == KU_INVERT) out->_i64 = ~out->_i64;
                else if(n->op != KU_POS) return false;
                return true;
            }
            if(out->type != tp_float) return false;
            if(n->op == KU_NEG) out->_f64 = -out->_f64;
            else if(n->op != KU_POS) return false;
            return true;
        }
        case KE_BINOP: {
            py_TValue a, b;
            if(n->a->kind > KE_INT && n->a->kind != KE_BINOP && n->a->kind != KE_UNARY) return false;
            if(!k_constant(n->a, &a) || a.type != tp_int) return false;
            if(!k_constant(n->b, &b) || b.type != tp_int) return false;
            int64_t x = a._i64, y = b._i64, result;
            switch(n->op) {
                case KT_PLUS:
                    if(__builtin_add_overflow(x, y, &result)) return false;
                    break;
                case KT_MINUS:
                    if(__builtin_sub_overflow(x, y, &result)) return false;
                    break;
                case KT_STAR:
                    if(__builtin_mul_overflow(x, y, &result)) return false;
                    break;
                case KT_VBAR: result = x | y; break;
                default: return false;
            }
            py_newint(out, result);
            return true;
        }
        default: return false;
    }
}

static void k_gen_constant(KUnit* u, const KNode* n, const py_TValue* value) {
    switch(value->type) {
        case tp_NoneType: k_emit(u, OP_LOAD_NONE, 0); return;
        case tp_bool: k_emit(u, py_tobool((py_Ref)value) ? OP_LOAD_TRUE : OP_LOAD_FALSE, 0); return;
        case tp_ellipsis: k_emit(u, OP_LOAD_ELLIPSIS, 0); return;
        case tp_int:
            if(value->_i64 >= INT16_MIN && value->_i64 <= INT16_MAX) {
                k_emit(u, OP_LOAD_SMALL_INT, (uint16_t)(int16_t)value->_i64);
                return;
            }
            break;
        case tp_str:
            if(n->kind == KE_STR) {
                k_gen_string(u, n->str, n->len);
                return;
            }
            break;
        default: break;
    }
    k_emit(u, OP_LOAD_CONST, k_add_const(u, value));
}

/************ names ************/

typedef enum KAccess { KA_LOAD, KA_STORE, KA_DELETE } KAccess;

static void k_gen_name(KUnit* u, py_Name name, KAccess access) {
    name = k_private(u, name);
    KScope* s = u->scope;
    KSym* sym = k_find_sym(s, name);
    while(s->inlined && !(sym && (sym->flags & KSF_BOUND))) {
        s = s->parent;
        sym = k_find_sym(s, name);
    }
    int flags = sym ? sym->flags : 0;
    if(!(flags & KSF_GLOBAL)) {
        if(s->kind == KSC_MODULE && u->dynamic) {
            static const Opcode ops[] = {OP_LOAD_NAME, OP_STORE_NAME, OP_DELETE_NAME};
            k_emit(u, ops[access], k_name_index(u, name));
            return;
        }
        if(s->kind == KSC_CLASS) {
            if((flags & KSF_FREE) && !(flags & KSF_BOUND) && access == KA_LOAD) {
                k_emit(u, OP_LOAD_CLASS_FREE, sym->free);
                return;
            }
            if((flags & KSF_NONLOCAL) == 0) {
                static const Opcode ops[] = {OP_LOAD_NAME, OP_STORE_NAME, OP_DELETE_NAME};
                k_emit(u, ops[access], k_name_index(u, name));
                return;
            }
        }
        if(flags & KSF_FREE) {
            static const Opcode ops[] = {OP_LOAD_FREE, OP_STORE_FREE, OP_DELETE_FREE};
            k_emit(u, ops[access], sym->free);
            return;
        }
        if(s->kind != KSC_MODULE && (flags & KSF_BOUND)) {
            static const Opcode fast[] = {OP_LOAD_FAST, OP_STORE_FAST, OP_DELETE_FAST};
            static const Opcode cell[] = {OP_LOAD_CELL, OP_STORE_CELL, OP_DELETE_CELL};
            k_emit(u, (flags & KSF_CELL ? cell : fast)[access], sym->slot);
            return;
        }
    }
    static const Opcode ops[] = {OP_LOAD_GLOBAL, OP_STORE_GLOBAL, OP_DELETE_GLOBAL};
    k_emit(u, ops[access], k_name_index(u, name));
}

// The method pattern `self.x`: the object is the first local slot
static bool k_is_first_local(KUnit* u, const KNode* n) {
    if(n->kind != KE_NAME) return false;
    KScope* s = u->scope;
    py_Name name = k_private(u, n->name);
    while(s->inlined) {
        if(k_binds(s, name)) return false;
        s = s->parent;
    }
    if(s->kind != KSC_FUNCTION) return false;
    KSym* sym = k_find_sym(s, name);
    return sym && (sym->flags & KSF_PARAM) && sym->slot == 0 &&
           !(sym->flags & (KSF_CELL | KSF_FREE | KSF_GLOBAL));
}

/************ functions ************/

static void k_open_unit(KUnit* u, KUnit* parent, KC* c, CodeObject* co, FuncDecl* decl,
                        KScope* scope) {
    *u = (KUnit){.c = c, .parent = parent, .co = co, .decl = decl, .scope = scope};
    u->dynamic = c->src->is_dynamic;
}

static void k_close_unit(KUnit* u) {
    k_emit(u, OP_RETURN_VALUE, BC_RETURN_VIRTUAL);
    if(u->co->nlocals > PK_MAX_CO_VARNAMES) {
        k_error(u->c, K_LINE(u->co->start_line), "maximum number of local variables exceeded");
    }
    FuncDecl* decl = u->decl;
    if(decl == NULL) return;
    if(u->scope->generator) {
        decl->type = FuncType_GENERATOR;
    } else if(decl->kwargs.length == 0 && decl->starred_arg < 0 && decl->starred_kwarg < 0) {
        decl->type = FuncType_SIMPLE;
    } else {
        decl->type = FuncType_NORMAL;
    }
}

static const char* k_qualname(KUnit* parent, const char* name) {
    // the function around a definition with type parameters is not part of the name
    if(parent->decl && strncmp(parent->decl->code.name->data, "<generic parameters", 19) == 0) {
        return k_qualname(parent->parent, name);
    }
    const KScope* s = parent->scope;
    while(s->inlined)
        s = s->parent;
    if(s->kind == KSC_MODULE) return name;
    const char* infix = s->kind == KSC_CLASS ? "." : ".<locals>.";
    size_t size = strlen(parent->qualname) + strlen(infix) + strlen(name) + 1;
    char* text = k_alloc(parent->c, size);
    snprintf(text, size, "%s%s%s", parent->qualname, infix, name);
    return text;
}

static FuncDecl* k_new_decl(KUnit* u, const char* name, int* index) {
    FuncDecl* decl = FuncDecl__rcnew(u->c->src, (c11_sv){name, (int)strlen(name)});
    // the parent owns it from here on, also if the compilation fails
    c11_vector__push(FuncDecl_, &u->co->func_decls, decl);
    *index = u->co->func_decls.length - 1;
    decl->nested = u->decl && (!u->decl->is_class || u->decl->nested);
    return decl;
}

// Give the variables of a function their slots; the parameters have theirs already.
static void k_assign_slots(KUnit* u) {
    KScope* s = u->scope;
    for(int i = 0; i < s->n; i++) {
        KSym* sym = s->syms[i];
        if(sym->flags & KSF_FREE) c11_vector__push(py_Name, &u->decl->freenames, sym->name);
        if(!(sym->flags & KSF_BOUND) || (sym->flags & (KSF_GLOBAL | KSF_NONLOCAL))) continue;
        sym->slot = CodeObject__add_varname(u->co, sym->name);
    }
    for(int i = 0; i < s->n; i++) {
        if(s->syms[i]->flags & KSF_CELL) k_emit(u, OP_MAKE_CELL, s->syms[i]->slot);
    }
}

// Push the cells that `decl` captures, then the function itself. Its evaluated defaults and
// annotations are on the stack already.
static void k_gen_closure(KUnit* u, KScope* inner, FuncDecl* decl, int index) {
    for(int i = 0; i < inner->n; i++) {
        KSym* sym = inner->syms[i];
        if(!(sym->flags & KSF_FREE)) continue;
        KScope* s = u->scope;
        KSym* here = k_find_sym(s, sym->name);
        while(s->inlined && !(here && (here->flags & KSF_BOUND))) {
            s = s->parent;
            here = k_find_sym(s, sym->name);
        }
        if(here && (here->flags & KSF_FREE)) {
            k_emit(u, OP_PUSH_FREE, here->free);
        } else if(s->kind == KSC_CLASS) {
            k_emit(u, OP_PUSH_FREE, s->n_free);  // the cell of `__class__` comes last
        } else {
            k_emit(u, OP_LOAD_FAST, here->slot);
        }
    }
    (void)decl;
    k_emit(u, OP_LOAD_FUNCTION, index);
}

static bool k_docstring(KUnit* u, const KList* body, KNode** out) {
    if(k_optimize > 1) return false;
    (void)u;
    if(body->n == 0 || body->v[0]->kind != KS_EXPR || body->v[0]->a->kind != KE_STR) return false;
    *out = body->v[0]->a;
    return true;
}

static void k_gen_annotation(KUnit* u, const KNode* n) {
    if(u->c->future_annotations) {
        int len = (int)(n->e - n->s);
        k_gen_string(u, k_strndup(u->c, n->s, (size_t)len), len);
    } else if(n->kind == KE_STARRED) {
        k_gen(u, n->a);
    } else {
        k_gen(u, (KNode*)n);
    }
}

static int k_gen_annotation_entry(KUnit* u, py_Name name, const KNode* n) {
    if(n == NULL) return 0;
    c11_sv text = py_name2sv(k_private(u, name));
    k_gen_string(u, text.data, text.size);
    k_gen_annotation(u, n);
    return 1;
}

static void k_gen_function(KUnit* outer, KNode* n, const char* name, KParams* params) {
    int index;
    FuncDecl* decl = k_new_decl(outer, name, &index);
    KUnit unit;
    KUnit* u = &unit;
    k_open_unit(u, outer, outer->c, &decl->code, decl, n->scope);
    u->qualname = k_qualname(outer, name);
    decl->qualname = c11_strdup(u->qualname);
    u->line = n->line;
    u->co->start_line = n->line;
    u->co->end_line = n->end_line ? n->end_line : n->line;

    // parameters; constant defaults are part of the declaration, the others are evaluated when the
    // function is created
    int evaluated = 0;
    decl->posonly = params->posonly;
    int plain = 0;  // parameters without a default that precede every one with a default
    while(plain < params->n && (params->kwonly < 0 || plain < params->kwonly) &&
          params->v[plain].value == NULL)
        plain++;
    for(int i = 0; i < params->n; i++) {
        KParam* p = &params->v[i];
        py_Name param = k_private(u, p->name);
        if(i < plain) {
            FuncDecl__add_arg(decl, param);
        } else {
            py_TValue value;
            bool dynamic = false;
            if(p->value == NULL) {
                py_newnil(&value);
            } else if(!k_constant(p->value, &value)) {
                k_gen(outer, p->value);
                py_newnone(&value);
                dynamic = true;
                evaluated++;
            }
            FuncDecl__add_kwarg(decl, param, &value);
            c11__at(FuncDeclKwArg, &decl->kwargs, decl->kwargs.length - 1)->evaluated = dynamic;
        }
    }
    // `*args` comes after the keyword-only ones, as in CPython; `locals()` shows this order
    if(params->star.name) FuncDecl__add_starred_arg(decl, k_private(u, params->star.name));
    if(params->kwonly >= 0) decl->kwonly = c11__max(0, params->kwonly - plain);
    if(params->dstar.name) FuncDecl__add_starred_kwarg(decl, k_private(u, params->dstar.name));
    decl->n_evaluated = evaluated;

    int annotations = 0;
    if(n->kind == KS_DEF) {
        for(int i = 0; i < params->n; i++) {
            if(i == params->kwonly) {
                annotations += k_gen_annotation_entry(outer, params->star.name, params->star.annotation);
            }
            annotations += k_gen_annotation_entry(outer, params->v[i].name, params->v[i].annotation);
        }
        if(params->kwonly == params->n) {
            annotations += k_gen_annotation_entry(outer, params->star.name, params->star.annotation);
        }
        annotations += k_gen_annotation_entry(outer, params->dstar.name, params->dstar.annotation);
        if(n->b) {
            k_gen_string(outer, "return", 6);
            k_gen_annotation(outer, n->b);
            annotations++;
        }
        if(annotations) k_emit(outer, OP_BUILD_DICT, annotations);
    }
    decl->has_annotations = annotations > 0;

    k_assign_slots(u);
    if(n->kind == KE_LAMBDA) {
        u->line = n->a->line;
        k_gen(u, n->a);
        k_emit(u, OP_RETURN_VALUE, BC_NOARG);
        if(u->scope->generator) decl->type = FuncType_GENERATOR;
    } else {
        KNode* doc;
        if(k_docstring(u, &n->l, &doc)) {
            decl->docstring = PK_MALLOC((size_t)doc->len + 1);
            memcpy(decl->docstring, doc->str, (size_t)doc->len);
            decl->docstring[doc->len] = 0;
        }
        k_gen_statements(u, &n->l);
    }
    k_close_unit(u);
    k_gen_closure(outer, n->scope, decl, index);
}

/************ comprehensions ************/

static int k_hidden_slot(KUnit* u, py_Name name) {
    for(int i = 0; i < u->n_hidden; i++) {
        if(u->hidden[i].name == name && !u->hidden[i].active) {
            u->hidden[i].active = true;
            return u->hidden[i].slot;
        }
    }
    // not in varnames_inv: locals() and exec() do not see the variable of a comprehension
    c11_vector__push(py_Name, &u->co->varnames, name);
    u->co->nlocals++;
    KHidden hidden = {name, u->co->varnames.length - 1, true};
    K_PUSH(u->c, u->hidden, u->n_hidden, u->cap_hidden, hidden);
    return hidden.slot;
}

static void k_gen_condition(KUnit* u, KNode* n, bool jump_if, KLabel* label);

static void k_gen_comp_loops(KUnit* u, KNode* n, int i) {
    KNode* loop = n->l.v[i];
    KLabel* start = k_label(u);
    KLabel* end = k_label(u);
    if(i > 0) {
        k_gen(u, loop->b);
        k_emit(u, OP_GET_ITER, 0);
    }
    k_place(u, start);
    k_jump(u, OP_FOR_ITER, end);
    k_gen_store(u, loop->a);
    for(int j = 0; j < loop->l.n; j++)
        k_gen_condition(u, loop->l.v[j], false, start);
    if(i + 1 < n->l.n) {
        k_gen_comp_loops(u, n, i + 1);
    } else {
        k_gen(u, n->a);
        // the container lies below one iterator per loop
        switch(n->kind) {
            case KE_LISTCOMP: k_emit(u, OP_LIST_APPEND, n->l.n + 1); break;
            case KE_SETCOMP: k_emit(u, OP_SET_ADD, n->l.n + 1); break;
            case KE_DICTCOMP:
                k_gen(u, n->b);
                k_emit(u, OP_DICT_ADD, n->l.n + 2);
                break;
            default:
                k_emit(u, OP_YIELD_VALUE, 0);
                k_emit(u, OP_POP_TOP, 0);
                break;
        }
    }
    k_jump(u, OP_JUMP_FORWARD, start);
    k_place(u, end);
}

static void k_gen_container(KUnit* u, const KNode* n) {
    if(n->kind == KE_LISTCOMP) k_emit(u, OP_BUILD_LIST, 0);
    if(n->kind == KE_SETCOMP) k_emit(u, OP_BUILD_SET, 0);
    if(n->kind == KE_DICTCOMP) k_emit(u, OP_BUILD_DICT, 0);
}

static void k_gen_comprehension(KUnit* u, KNode* n) {
    KScope* inner = n->scope;
    if(inner->inlined) {
        // [container, iterator]
        k_gen_container(u, n);
        k_gen(u, n->l.v[0]->b);
        k_emit(u, OP_GET_ITER, 0);
        KScope* outer = u->scope;
        u->scope = inner;
        for(int i = 0; i < inner->n; i++) {
            KSym* sym = inner->syms[i];
            if(!(sym->flags & KSF_BOUND)) continue;
            sym->slot = k_hidden_slot(u, sym->name);
            if(sym->flags & KSF_CELL) k_emit(u, OP_NEW_CELL, sym->slot);
        }
        k_gen_comp_loops(u, n, 0);
        for(int i = 0; i < inner->n; i++) {
            KSym* sym = inner->syms[i];
            if(!(sym->flags & KSF_BOUND)) continue;
            k_emit(u, OP_CLEAR_FAST, sym->slot);
            for(int j = 0; j < u->n_hidden; j++) {
                if(u->hidden[j].slot == sym->slot) u->hidden[j].active = false;
            }
        }
        u->scope = outer;
        return;
    }
    static const char* const names[] = {"<listcomp>", "<setcomp>", "<genexpr>", "<dictcomp>"};
    const char* name = names[n->kind - KE_LISTCOMP];
    int index;
    FuncDecl* decl = k_new_decl(u, name, &index);
    KUnit unit;
    KUnit* f = &unit;
    k_open_unit(f, u, u->c, &decl->code, decl, inner);
    f->qualname = k_qualname(u, name);
    decl->qualname = c11_strdup(f->qualname);
    f->line = n->line;
    f->co->start_line = n->line;
    f->co->end_line = n->line;
    FuncDecl__add_arg(decl, py_name(".0"));
    k_assign_slots(f);
    k_gen_container(f, n);
    k_emit(f, OP_LOAD_FAST, 0);
    k_gen_comp_loops(f, n, 0);
    if(n->kind != KE_GENEXP) k_emit(f, OP_RETURN_VALUE, BC_NOARG);
    k_close_unit(f);
    k_gen_closure(u, inner, decl, index);
    k_emit(u, OP_LOAD_NULL, 0);
    k_gen(u, n->l.v[0]->b);
    k_emit(u, OP_GET_ITER, 0);
    k_emit(u, OP_CALL, 1);
}

/************ expressions ************/

static Opcode k_binary_opcode(int op) {
    switch(op) {
        case KT_PLUS: return OP_BINARY_ADD;
        case KT_MINUS: return OP_BINARY_SUB;
        case KT_STAR: return OP_BINARY_MUL;
        case KT_SLASH: return OP_BINARY_TRUEDIV;
        case KT_DSLASH: return OP_BINARY_FLOORDIV;
        case KT_PERCENT: return OP_BINARY_MOD;
        case KT_DSTAR: return OP_BINARY_POW;
        case KT_LSHIFT: return OP_BINARY_LSHIFT;
        case KT_RSHIFT: return OP_BINARY_RSHIFT;
        case KT_AMPER: return OP_BINARY_AND;
        case KT_VBAR: return OP_BINARY_OR;
        case KT_CARET: return OP_BINARY_XOR;
        default: return OP_BINARY_MATMUL;
    }
}

static void k_gen_compare_op(KUnit* u, KCmp op) {
    static const Opcode ops[] = {
        OP_COMPARE_LT, OP_COMPARE_LE, OP_COMPARE_EQ,  OP_COMPARE_NE,  OP_COMPARE_GT,
        OP_COMPARE_GE, OP_CONTAINS_OP, OP_CONTAINS_OP, OP_IS_OP, OP_IS_OP,
    };
    k_emit(u, ops[op], op == KC_NOT_IN || op == KC_IS_NOT);
}

static void k_gen_compare(KUnit* u, KNode* n) {
    int line = u->line;
    k_gen(u, n->a);
    int last = n->l.n - 1;
    if(last == 0) {
        k_gen(u, n->l.v[0]);
        u->line = line;
        k_gen_compare_op(u, (KCmp)n->str[0]);
        return;
    }
    KLabel* fail = k_label(u);
    KLabel* end = k_label(u);
    for(int i = 0; i < last; i++) {
        // [a, b] -> [b, a, b] -> [b, a < b]
        k_gen(u, n->l.v[i]);
        k_emit(u, OP_DUP_TOP, 0);
        k_emit(u, OP_ROT_THREE, 0);
        k_gen_compare_op(u, (KCmp)n->str[i]);
        k_jump(u, OP_JUMP_IF_FALSE_OR_POP, fail);
    }
    k_gen(u, n->l.v[last]);
    k_gen_compare_op(u, (KCmp)n->str[last]);
    k_jump(u, OP_JUMP_FORWARD, end);
    k_place(u, fail);
    k_emit(u, OP_ROT_TWO, 0);
    k_emit(u, OP_POP_TOP, 0);
    k_place(u, end);
}

// Jump to `label` if the truth of `n` is `jump_if`; fall through otherwise.
static void k_gen_condition(KUnit* u, KNode* n, bool jump_if, KLabel* label) {
    if(n->kind == KE_UNARY && n->op == KU_NOT) {
        k_gen_condition(u, n->a, !jump_if, label);
        return;
    }
    if(n->kind == KE_BOOLOP) {
        bool is_or = n->op == KT_or;
        KLabel* skip = is_or == jump_if ? label : k_label(u);
        for(int i = 0; i < n->l.n - 1; i++)
            k_gen_condition(u, n->l.v[i], is_or, skip);
        k_gen_condition(u, n->l.v[n->l.n - 1], jump_if, label);
        if(skip != label) k_place(u, skip);
        return;
    }
    py_TValue value;
    if((n->kind == KE_TRUE || n->kind == KE_FALSE || n->kind == KE_NONE || n->kind == KE_INT) &&
       k_constant(n, &value)) {
        bool truth = n->kind == KE_TRUE || (n->kind == KE_INT && n->i != 0);
        if(truth == jump_if) k_jump(u, OP_JUMP_FORWARD, label);
        return;
    }
    k_gen(u, n);
    k_jump(u, jump_if ? OP_POP_JUMP_IF_TRUE : OP_POP_JUMP_IF_FALSE, label);
}

#define K_STACK_ITEMS 32  // longer displays and argument lists are built piece by piece

static bool k_has_star(const KList* list) {
    for(int i = 0; i < list->n; i++) {
        if(list->v[i]->kind == KE_STARRED) return true;
    }
    return false;
}

// Push the elements of `list` as one list object.
static void k_gen_list_object(KUnit* u, const KList* list) {
    int i = 0;
    while(i < list->n && i < K_STACK_ITEMS && list->v[i]->kind != KE_STARRED)
        k_gen(u, list->v[i++]);
    k_emit(u, OP_BUILD_LIST, i);
    for(; i < list->n; i++) {
        KNode* item = list->v[i];
        if(item->kind == KE_STARRED) {
            k_gen(u, item->a);
            k_emit(u, OP_LIST_EXTEND, 0);
        } else {
            k_gen(u, item);
            k_emit(u, OP_LIST_APPEND, 1);
        }
    }
}

static void k_gen_display(KUnit* u, KNode* n) {
    if(n->l.n <= K_STACK_ITEMS && !k_has_star(&n->l)) {
        for(int i = 0; i < n->l.n; i++)
            k_gen(u, n->l.v[i]);
        Opcode op = n->kind == KE_TUPLE ? OP_BUILD_TUPLE
                    : n->kind == KE_LIST ? OP_BUILD_LIST
                                         : OP_BUILD_SET;
        k_emit(u, op, n->l.n);
        return;
    }
    k_gen_list_object(u, &n->l);
    if(n->kind == KE_TUPLE) k_emit(u, OP_LIST_TO_TUPLE, 0);
    if(n->kind == KE_SET) k_emit(u, OP_LIST_TO_SET, 0);
}

static void k_gen_dict(KUnit* u, KNode* n) {
    int i = 0;
    while(i < n->l.n && i < K_STACK_ITEMS / 2 && n->l.v[i]) {
        k_gen(u, n->l.v[i]);
        k_gen(u, n->m.v[i]);
        i++;
    }
    k_emit(u, OP_BUILD_DICT, i);
    for(; i < n->l.n; i++) {
        if(n->l.v[i]) {
            k_gen(u, n->l.v[i]);
            k_gen(u, n->m.v[i]);
            k_emit(u, OP_DICT_ADD, 2);
        } else {
            k_gen(u, n->m.v[i]);
            k_emit(u, OP_DICT_UPDATE, 0);
        }
    }
}

static void k_gen_call(KUnit* u, KNode* n) {
    bool extended = n->l.n > K_STACK_ITEMS || n->m.n > K_STACK_ITEMS / 2 || k_has_star(&n->l);
    for(int i = 0; i < n->m.n; i++)
        extended = extended || n->m.v[i]->name == NULL;
    KNode* f = n->a;
    int line = u->line;
    if(f->kind == KE_ATTR) {
        k_gen(u, f->a);
        u->line = f->line;
        k_emit(u, OP_LOAD_METHOD, k_name_index(u, k_private(u, f->name)));
    } else {
        k_gen(u, f);
        k_emit(u, OP_LOAD_NULL, 0);
    }
    if(!extended) {
        for(int i = 0; i < n->l.n; i++)
            k_gen(u, n->l.v[i]);
        for(int i = 0; i < n->m.n; i++) {
            KNode* keyword = n->m.v[i];
            k_emit(u, OP_LOAD_NAME_AS_INT, k_name_index(u, k_private(u, keyword->name)));
            k_gen(u, keyword->a);
        }
        u->line = line;
        k_emit(u, OP_CALL, n->l.n | n->m.n << 8);
        return;
    }
    // [callable, NULL, list, dict]; a single `*items` is unpacked last, by OP_CALL_EX
    bool only_star = n->l.n == 1 && n->l.v[0]->kind == KE_STARRED;
    if(only_star) {
        k_gen(u, n->l.v[0]->a);
    } else {
        k_gen_list_object(u, &n->l);
    }
    k_emit(u, OP_BUILD_DICT, 0);
    for(int i = 0; i < n->m.n; i++) {
        KNode* keyword = n->m.v[i];
        if(keyword->name) {
            c11_sv text = py_name2sv(k_private(u, keyword->name));
            k_gen_string(u, text.data, text.size);
            k_gen(u, keyword->a);
            k_emit(u, OP_DICT_MERGE, 1);
        } else {
            k_gen(u, keyword->a);
            k_emit(u, OP_DICT_MERGE, 0);
        }
    }
    u->line = line;
    k_emit(u, OP_CALL_EX, only_star);
}

static void k_gen_fstring(KUnit* u, KNode* n) {
    if(n->l.n == 0) {
        k_gen_string(u, "", 0);
        return;
    }
    int pending = 0;
    for(int i = 0; i < n->l.n; i++) {
        KNode* part = n->l.v[i];
        if(part->kind == KE_STR) {
            k_gen_string(u, part->str, part->len);
        } else {
            k_gen(u, part->a);
            if(part->b) k_gen_fstring(u, part->b);
            u->line = part->line;
            int conversion = part->op == 's' ? 1 : part->op == 'r' ? 2 : part->op == 'a' ? 3 : 0;
            k_emit(u, OP_FORMAT_VALUE, conversion | (part->b ? 4 : 0));
        }
        if(++pending == K_STACK_ITEMS) {
            k_emit(u, OP_BUILD_STRING, pending);
            pending = 1;
        }
    }
    if(pending > 1) k_emit(u, OP_BUILD_STRING, pending);
}

static void k_gen_unwind_check(KUnit* u, const KNode* n) {
    if(u->decl == NULL) k_error(u->c, K_AT(n), "'yield' outside function");
}

static void k_gen(KUnit* u, KNode* n) {
    KC* c = u->c;
    if(++c->depth > K_MAX_DEPTH * 4) k_error(c, K_AT(n), "too many nested expressions");
    int saved = u->line;
    u->line = n->line;
    py_TValue value;
    if((n->kind <= KE_BYTES || n->kind == KE_TUPLE || n->kind == KE_UNARY || n->kind == KE_BINOP) &&
       k_constant(n, &value)) {
        k_gen_constant(u, n, &value);
        u->line = saved;
        c->depth--;
        return;
    }
    switch((KKind)n->kind) {
        case KE_BIGINT: {
            // scripts may contain such a literal on a path that never runs
            int len = (int)c11__min(n->e - n->s, 60);
            char* msg = k_alloc(c, 160);
            snprintf(msg, 160,
                     "the integer %.*s%s is beyond 64 bits, which Kipferl does not support yet", len,
                     n->s, n->e - n->s > 60 ? "..." : "");
            k_emit(u, OP_RAISE_OVERFLOW, k_add_string(u, msg, (int)strlen(msg)));
            break;
        }
        case KE_IMAG: {
            py_newfloat(&value, n->f);
            k_emit(u, OP_LOAD_CONST, k_add_const(u, &value));
            k_emit(u, OP_BUILD_IMAG, 0);
            break;
        }
        case KE_FSTRING: k_gen_fstring(u, n); break;
        case KE_NAME:
            if(k_is_debug(n->name)) k_emit(u, k_optimize > 0 ? OP_LOAD_FALSE : OP_LOAD_TRUE, 0);
            else k_gen_name(u, n->name, KA_LOAD);
            break;
        case KE_ALIAS: k_emit(u, OP_IMPORT_PATH, k_add_string(u, n->str, n->len)); break;
        case KE_ATTR:
            if(k_is_first_local(u, n->a)) {
                k_emit(u, OP_LOAD_SELF_ATTR, k_name_index(u, k_private(u, n->name)));
                break;
            }
            k_gen(u, n->a);
            k_emit(u, OP_LOAD_ATTR, k_name_index(u, k_private(u, n->name)));
            break;
        case KE_SUBSCR:
            k_gen(u, n->a);
            k_gen(u, n->b);
            k_emit(u, OP_LOAD_SUBSCR, 0);
            break;
        case KE_SLICE:
            if(n->a) k_gen(u, n->a);
            else k_emit(u, OP_LOAD_NONE, 0);
            if(n->b) k_gen(u, n->b);
            else k_emit(u, OP_LOAD_NONE, 0);
            if(n->c) k_gen(u, n->c);
            else k_emit(u, OP_LOAD_NONE, 0);
            k_emit(u, OP_BUILD_SLICE, 0);
            break;
        case KE_CALL: k_gen_call(u, n); break;
        case KE_TUPLE:
        case KE_LIST:
        case KE_SET: k_gen_display(u, n); break;
        case KE_DICT: k_gen_dict(u, n); break;
        case KE_STARRED: k_error(c, K_AT(n), "can't use starred expression here");
        case KE_BOOLOP: {
            KLabel* end = k_label(u);
            for(int i = 0; i < n->l.n; i++) {
                k_gen(u, n->l.v[i]);
                if(i == n->l.n - 1) break;
                k_jump(u, n->op == KT_or ? OP_JUMP_IF_TRUE_OR_POP : OP_JUMP_IF_FALSE_OR_POP, end);
            }
            k_place(u, end);
            break;
        }
        case KE_BINOP:
            k_gen(u, n->a);
            k_gen(u, n->b);
            k_emit(u, k_binary_opcode(n->op), 0);
            break;
        case KE_UNARY: {
            static const Opcode ops[] = {OP_UNARY_NOT, OP_UNARY_NEGATIVE, OP_UNARY_POSITIVE,
                                         OP_UNARY_INVERT};
            k_gen(u, n->a);
            k_emit(u, ops[n->op], 0);
            break;
        }
        case KE_COMPARE: k_gen_compare(u, n); break;
        case KE_IFEXP: {
            KLabel* other = k_label(u);
            KLabel* end = k_label(u);
            k_gen_condition(u, n->a, false, other);
            k_gen(u, n->b);
            k_jump(u, OP_JUMP_FORWARD, end);
            k_place(u, other);
            k_gen(u, n->c);
            k_place(u, end);
            break;
        }
        case KE_LAMBDA: k_gen_function(u, n, "<lambda>", n->args); break;
        case KE_NAMED:
            k_gen(u, n->b);
            k_emit(u, OP_DUP_TOP, 0);
            k_gen_name(u, n->a->name, KA_STORE);
            break;
        case KE_YIELD:
            k_gen_unwind_check(u, n);
            if(n->a) k_gen(u, n->a);
            else k_emit(u, OP_LOAD_NONE, 0);
            k_emit(u, OP_YIELD_VALUE, 0);
            break;
        case KE_YIELDFROM:
            k_gen_unwind_check(u, n);
            k_gen(u, n->a);
            k_emit(u, OP_GET_ITER, 1);
            k_emit(u, OP_LOAD_NONE, 0);
            k_emit(u, OP_YIELD_FROM, 0);
            break;
        case KE_LISTCOMP:
        case KE_SETCOMP:
        case KE_DICTCOMP:
        case KE_GENEXP: k_gen_comprehension(u, n); break;
        case KE_DEFVALUE: k_gen_statement(u, n->a); break;
        default: k_error(c, K_AT(n), "invalid syntax");
    }
    u->line = saved;
    c->depth--;
}

/************ assignment targets ************/

static void k_gen_store(KUnit* u, KNode* n) {
    int saved = u->line;
    u->line = n->line;
    switch(n->kind) {
        case KE_NAME: k_gen_name(u, n->name, KA_STORE); break;
        case KE_ATTR:
            if(k_is_first_local(u, n->a)) {
                k_emit(u, OP_STORE_SELF_ATTR, k_name_index(u, k_private(u, n->name)));
                break;
            }
            k_gen(u, n->a);
            k_emit(u, OP_STORE_ATTR, k_name_index(u, k_private(u, n->name)));
            break;
        case KE_SUBSCR:
            k_gen(u, n->a);
            k_gen(u, n->b);
            k_emit(u, OP_STORE_SUBSCR, 0);
            break;
        case KE_TUPLE:
        case KE_LIST: {
            int star = -1;
            for(int i = 0; i < n->l.n; i++) {
                if(n->l.v[i]->kind == KE_STARRED) star = i;
            }
            if(star < 0) {
                k_emit(u, OP_UNPACK_SEQUENCE, n->l.n);
            } else {
                int after = n->l.n - star - 1;
                if(star > 255 || after > 255) {
                    k_error(u->c, K_AT(n), "too many expressions in star-unpacking assignment");
                }
                k_emit(u, OP_UNPACK_EX, star | after << 8);
            }
            for(int i = 0; i < n->l.n; i++) {
                KNode* target = n->l.v[i];
                k_gen_store(u, target->kind == KE_STARRED ? target->a : target);
            }
            break;
        }
        default: k_error(u->c, K_AT(n), "cannot assign to %s", k_describe(n));
    }
    u->line = saved;
}

static void k_gen_delete(KUnit* u, KNode* n) {
    u->line = n->line;
    switch(n->kind) {
        case KE_NAME: k_gen_name(u, n->name, KA_DELETE); break;
        case KE_ATTR:
            k_gen(u, n->a);
            k_emit(u, OP_DELETE_ATTR, k_name_index(u, k_private(u, n->name)));
            break;
        case KE_SUBSCR:
            k_gen(u, n->a);
            k_gen(u, n->b);
            k_emit(u, OP_DELETE_SUBSCR, 0);
            break;
        default:
            for(int i = 0; i < n->l.n; i++)
                k_gen_delete(u, n->l.v[i]);
            break;
    }
}

static void k_gen_augmented(KUnit* u, KNode* n) {
    KNode* t = n->a;
    Opcode op = k_binary_opcode(n->op);
    switch(t->kind) {
        case KE_NAME:
            k_gen_name(u, t->name, KA_LOAD);
            k_gen(u, n->b);
            k_emit(u, op, 1);
            k_gen_name(u, t->name, KA_STORE);
            break;
        case KE_ATTR: {
            int name = k_name_index(u, k_private(u, t->name));
            k_gen(u, t->a);
            k_emit(u, OP_DUP_TOP, 0);
            k_emit(u, OP_LOAD_ATTR, name);
            k_gen(u, n->b);
            k_emit(u, op, 1);
            k_emit(u, OP_ROT_TWO, 0);
            k_emit(u, OP_STORE_ATTR, name);
            break;
        }
        default:
            k_gen(u, t->a);
            k_gen(u, t->b);
            k_emit(u, OP_DUP_TOP_TWO, 0);
            k_emit(u, OP_LOAD_SUBSCR, 0);
            k_gen(u, n->b);
            k_emit(u, op, 1);
            k_emit(u, OP_ROT_THREE, 0);
            k_emit(u, OP_STORE_SUBSCR, 0);
            break;
    }
}

/************ leaving blocks ************/

static KBlock* k_push_block(KUnit* u, KBlockKind kind) {
    KBlock block = {.kind = kind};
    K_PUSH(u->c, u->blocks, u->n_blocks, u->cap_blocks, block);
    return &u->blocks[u->n_blocks - 1];
}

static void k_pop_block(KUnit* u) { u->n_blocks--; }

static void k_gen_forget(KUnit* u, py_Name name) {
    // `except E as name` deletes the name, whether or not the clause did so itself
    k_emit(u, OP_LOAD_NONE, 0);
    k_gen_name(u, name, KA_STORE);
    k_gen_name(u, name, KA_DELETE);
}

// Undo the innermost block on the way out. With `value`, the result is on top of the stack.
static void k_gen_leave(KUnit* u, bool value) {
    KBlock block = u->blocks[u->n_blocks - 1];
    int saved_count = u->n_blocks;
    KBlock saved = block;
    u->n_blocks--;
    switch(block.kind) {
        case KB_WHILE: break;
        case KB_VALUE:
            if(value) k_emit(u, OP_ROT_TWO, 0);
            k_emit(u, OP_POP_TOP, 0);
            break;
        case KB_FOR:
            if(value) k_emit(u, OP_ROT_TWO, 0);
            k_emit(u, OP_POP_TOP, 0);
            break;
        case KB_TRY: k_emit(u, OP_END_TRY, 0); break;
        case KB_NAMED:
            k_emit(u, OP_END_TRY, 0);
            k_gen_forget(u, block.name);
            k_emit(u, OP_END_TRY, 0);
            break;
        case KB_FINALLY:
            k_emit(u, OP_END_TRY, 0);
            if(value) k_push_block(u, KB_VALUE);
            k_gen_statements(u, &block.node->extra->final);
            if(value) k_pop_block(u);
            break;
        case KB_WITH:
            k_emit(u, OP_END_TRY, 0);
            if(value) k_emit(u, OP_ROT_TWO, 0);
            k_emit(u, OP_WITH_EXIT, 0);
            break;
    }
    u->n_blocks = saved_count;
    u->blocks[u->n_blocks - 1] = saved;
}

// Leave every block above index `keep`.
static void k_gen_unwind(KUnit* u, int keep, bool value) {
    int count = u->n_blocks;
    KBlock* saved = k_alloc(u->c, sizeof(KBlock) * (size_t)(count + 1));
    if(count) memcpy(saved, u->blocks, sizeof(KBlock) * (size_t)count);
    while(u->n_blocks > keep) {
        k_gen_leave(u, value);
        u->n_blocks--;
    }
    if(count) memcpy(u->blocks, saved, sizeof(KBlock) * (size_t)count);
    u->n_blocks = count;
}

static int k_innermost_loop(KUnit* u) {
    for(int i = u->n_blocks - 1; i >= 0; i--) {
        if(u->blocks[i].kind == KB_WHILE || u->blocks[i].kind == KB_FOR) return i;
    }
    return -1;
}

/************ statements ************/

static void k_gen_if(KUnit* u, KNode* n) {
    KLabel* end = k_label(u);
    while(true) {
        KLabel* other = n->m.n ? k_label(u) : end;
        u->line = n->line;
        k_gen_condition(u, n->a, false, other);
        k_gen_statements(u, &n->l);
        if(n->m.n == 0) break;
        k_jump(u, OP_JUMP_FORWARD, end);
        k_place(u, other);
        if(n->m.n == 1 && n->m.v[0]->kind == KS_IF) {
            n = n->m.v[0];  // elif
            continue;
        }
        k_gen_statements(u, &n->m);
        break;
    }
    k_place(u, end);
}

static void k_gen_loop(KUnit* u, KNode* n) {
    bool is_for = n->kind == KS_FOR;
    KLabel* start = k_label(u);
    KLabel* done = k_label(u);
    KLabel* end = k_label(u);
    if(is_for) {
        k_gen(u, n->b);
        k_emit(u, OP_GET_ITER, 0);
    }
    k_place(u, start);
    if(is_for) {
        k_jump(u, OP_FOR_ITER, done);
        k_gen_store(u, n->a);
    } else {
        k_gen_condition(u, n->a, false, done);
    }
    KBlock* block = k_push_block(u, is_for ? KB_FOR : KB_WHILE);
    block->next = start;
    block->end = end;
    k_gen_statements(u, &n->l);
    k_pop_block(u);
    u->line = n->line;
    // OP_FOR_ITER checks for garbage, a `while` loop does it here
    k_jump(u, is_for ? OP_JUMP_FORWARD : OP_LOOP_CONTINUE, start);
    k_place(u, done);
    k_gen_statements(u, &n->m);
    k_place(u, end);
}

static void k_gen_handlers(KUnit* u, KNode* n, KLabel* end) {
    for(int i = 0; i < n->m.n; i++) {
        KNode* handler = n->m.v[i];
        KLabel* next = k_label(u);
        u->line = handler->line;
        if(handler->a) {
            k_gen(u, handler->a);
            k_emit(u, OP_EXCEPTION_MATCH, 0);
            k_jump(u, OP_POP_JUMP_IF_FALSE, next);
        }
        if(handler->name) {
            KLabel* cleanup = k_label(u);
            k_emit(u, OP_PUSH_EXCEPTION, 0);
            k_gen_name(u, handler->name, KA_STORE);
            k_jump(u, OP_BEGIN_TRY, cleanup);
            k_push_block(u, KB_NAMED)->name = handler->name;
            k_gen_statements(u, &handler->l);
            k_pop_block(u);
            k_emit(u, OP_END_TRY, 0);
            k_gen_forget(u, handler->name);
            k_emit(u, OP_END_TRY, 0);
            k_jump(u, OP_JUMP_FORWARD, end);
            k_place(u, cleanup);
            k_gen_forget(u, handler->name);
            k_emit(u, OP_RE_RAISE, 0);
        } else {
            k_push_block(u, KB_TRY);
            k_gen_statements(u, &handler->l);
            k_pop_block(u);
            k_emit(u, OP_END_TRY, 0);
            k_jump(u, OP_JUMP_FORWARD, end);
        }
        k_place(u, next);
    }
    k_emit(u, OP_RE_RAISE, 0);
}

static void k_gen_try(KUnit* u, KNode* n) {
    KLabel* final = k_label(u);
    KLabel* end = k_label(u);
    if(n->extra->has_final) {
        k_jump(u, OP_BEGIN_TRY, final);
        k_push_block(u, KB_FINALLY)->node = n;
    }
    if(n->m.n) {
        KLabel* handlers = k_label(u);
        KLabel* done = k_label(u);
        k_jump(u, OP_BEGIN_TRY, handlers);
        k_push_block(u, KB_TRY);
        k_gen_statements(u, &n->l);
        k_pop_block(u);
        k_emit(u, OP_END_TRY, 0);
        k_gen_statements(u, &n->extra->orelse);
        k_jump(u, OP_JUMP_FORWARD, done);
        k_place(u, handlers);
        k_gen_handlers(u, n, done);
        k_place(u, done);
    } else {
        k_gen_statements(u, &n->l);
    }
    if(n->extra->has_final) {
        k_pop_block(u);
        k_emit(u, OP_END_TRY, 0);
        k_gen_statements(u, &n->extra->final);
        k_jump(u, OP_JUMP_FORWARD, end);
        // an exception runs the clause as well and then goes on
        k_place(u, final);
        k_push_block(u, KB_TRY);
        k_gen_statements(u, &n->extra->final);
        k_pop_block(u);
        k_emit(u, OP_RE_RAISE, 0);
    }
    k_place(u, end);
}

static void k_gen_with(KUnit* u, KNode* n, int i) {
    if(i == n->l.n) {
        k_gen_statements(u, &n->m);
        return;
    }
    KNode* item = n->l.v[i];
    KLabel* failed = k_label(u);
    KLabel* end = k_label(u);
    u->line = item->line;
    k_gen(u, item->a);
    k_emit(u, OP_WITH_ENTER, 0);
    // [manager, value]; the target is assigned inside the block, so __exit__ sees its errors
    k_jump(u, OP_BEGIN_WITH, failed);
    k_push_block(u, KB_WITH);
    if(item->b) k_gen_store(u, item->b);
    else k_emit(u, OP_POP_TOP, 0);
    k_gen_with(u, n, i + 1);
    k_pop_block(u);
    u->line = item->line;
    k_emit(u, OP_END_TRY, 0);
    k_emit(u, OP_WITH_EXIT, 0);
    k_jump(u, OP_JUMP_FORWARD, end);
    k_place(u, failed);
    // [manager] -> [suppress]
    KLabel* suppressed = k_label(u);
    k_emit(u, OP_WITH_EXIT_EXC, 0);
    k_jump(u, OP_POP_JUMP_IF_TRUE, suppressed);
    k_emit(u, OP_RE_RAISE, 0);
    k_place(u, suppressed);
    k_emit(u, OP_END_TRY, 0);
    k_place(u, end);
}

static void k_gen_import(KUnit* u, KNode* n) {
    for(int i = 0; i < n->l.n; i++) {
        KNode* alias = n->l.v[i];
        int root = (int)strcspn(alias->str, ".");
        k_emit(u, OP_IMPORT_PATH, k_add_string(u, alias->str, alias->len));
        if(root == alias->len) {
            k_gen_name(u, alias->a ? alias->a->name : py_name(alias->str), KA_STORE);
            continue;
        }
        // `import a.b` binds a; `import a.b as c` binds the attribute b of a
        k_emit(u, OP_POP_TOP, 0);
        k_emit(u, OP_IMPORT_PATH, k_add_string(u, k_strndup(u->c, alias->str, (size_t)root), root));
        if(alias->a == NULL) {
            k_gen_name(u, py_namev((c11_sv){alias->str, root}), KA_STORE);
            continue;
        }
        const char* part = alias->str + root;
        while(*part == '.') {
            part++;
            int size = (int)strcspn(part, ".");
            k_emit(u, OP_IMPORT_FROM, k_name_index(u, py_namev((c11_sv){part, size})));
            part += size;
        }
        k_gen_name(u, alias->a->name, KA_STORE);
    }
}

static void k_gen_from(KUnit* u, KNode* n) {
    int dots = n->op;
    int size = (int)strlen(n->str) + dots;
    char* path = k_alloc(u->c, (size_t)size + 1);
    memset(path, '.', (size_t)dots);
    memcpy(path + dots, n->str, strlen(n->str));
    if(strcmp(path, "__future__") == 0) {
        // the names are bound for programs that look at them
        for(int i = 0; i < n->l.n; i++) {
            KNode* alias = n->l.v[i];
            k_emit(u, OP_LOAD_TRUE, 0);
            k_gen_name(u, alias->a ? alias->a->name : py_name(alias->str), KA_STORE);
        }
        return;
    }
    k_emit(u, OP_IMPORT_PATH, k_add_string(u, path, size));
    if(n->flag) {
        k_emit(u, OP_POP_IMPORT_STAR, 0);
        return;
    }
    for(int i = 0; i < n->l.n; i++) {
        KNode* alias = n->l.v[i];
        k_emit(u, OP_DUP_TOP, 0);
        k_emit(u, OP_IMPORT_FROM, k_name_index(u, py_name(alias->str)));
        k_gen_name(u, alias->a ? alias->a->name : py_name(alias->str), KA_STORE);
    }
    k_emit(u, OP_POP_TOP, 0);
}

static void k_gen_annotated(KUnit* u, KNode* n) {
    if(n->c) {
        k_gen(u, n->c);
        k_gen_store(u, n->a);
    }
    KScope* s = u->scope;
    if(s->kind == KSC_FUNCTION) return;
    if(!n->flag) {
        // CPython evaluates the annotation and drops it
        if(!u->c->future_annotations) {
            k_gen(u, n->b);
            k_emit(u, OP_POP_TOP, 0);
        }
        return;
    }
    k_gen_annotation(u, n->b);
    k_emit(u, OP_STORE_ANNOTATION, k_name_index(u, k_private(u, n->a->name)));
}

static void k_gen_class(KUnit* u, KNode* n) {
    const char* name = py_name2str(n->name);
    int index;
    FuncDecl* decl = k_new_decl(u, name, &index);
    KUnit unit;
    KUnit* b = &unit;
    k_open_unit(b, u, u->c, &decl->code, decl, n->scope);
    b->qualname = k_qualname(u, name);
    decl->qualname = c11_strdup(b->qualname);
    decl->is_class = true;
    decl->class_cell = n->scope->class_cell;
    b->line = n->line;
    b->co->start_line = n->line;
    b->co->end_line = n->end_line;
    for(int i = 0; i < n->scope->n; i++) {
        KSym* sym = n->scope->syms[i];
        if(sym->flags & KSF_FREE) c11_vector__push(py_Name, &decl->freenames, sym->name);
    }
    if(decl->class_cell) c11_vector__push(py_Name, &decl->freenames, py_name("__class__"));
    KNode* doc;
    if(k_docstring(b, &n->l, &doc)) {
        k_gen_string(b, doc->str, doc->len);
        k_emit(b, OP_STORE_NAME, k_name_index(b, py_name("__doc__")));
    }
    k_gen_statements(b, &n->l);
    k_close_unit(b);

    k_gen_closure(u, n->scope, decl, index);
    // [body, bases, keywords or None]
    static const KList empty = {0};
    const KList* bases = n->a ? &n->a->l : &empty;
    if(!k_has_star(bases) && bases->n <= K_STACK_ITEMS) {
        for(int i = 0; i < bases->n; i++)
            k_gen(u, bases->v[i]);
        k_emit(u, OP_BUILD_TUPLE, bases->n);
    } else {
        k_gen_list_object(u, bases);
        k_emit(u, OP_LIST_TO_TUPLE, 0);
    }
    if(n->a && n->a->m.n) {
        k_emit(u, OP_BUILD_DICT, 0);
        for(int i = 0; i < n->a->m.n; i++) {
            KNode* keyword = n->a->m.v[i];
            if(keyword->name) {
                c11_sv text = py_name2sv(keyword->name);
                k_gen_string(u, text.data, text.size);
                k_gen(u, keyword->a);
                k_emit(u, OP_DICT_ADD, 2);
            } else {
                k_gen(u, keyword->a);
                k_emit(u, OP_DICT_UPDATE, 0);
            }
        }
    } else {
        k_emit(u, OP_LOAD_NONE, 0);
    }
    u->line = n->line;
    k_emit(u, OP_BUILD_CLASS, 0);
}

/************ match ************/

typedef struct KMatch {
    KUnit* u;
    KLabel** fail;  // fail[d]: d values of the pattern are still on the stack
    int n_fail;
    int cap_fail;
    int depth;
    py_Name* names;  // captures, in the order of their slots in the list below the subject
    int n_names;
    int cap_names;
} KMatch;

static void k_match_fail(KMatch* m, Opcode op) {
    while(m->n_fail <= m->depth) {
        KLabel* label = k_label(m->u);
        K_PUSH(m->u->c, m->fail, m->n_fail, m->cap_fail, label);
    }
    k_jump(m->u, op, m->fail[m->depth]);
}

// Place the failure labels: each level drops one more value.
static void k_match_place_failures(KMatch* m) {
    for(int d = m->n_fail - 1; d > 0; d--) {
        k_place(m->u, m->fail[d]);
        k_emit(m->u, OP_POP_TOP, 0);
    }
    if(m->n_fail) k_place(m->u, m->fail[0]);
    m->n_fail = 0;
}

static void k_match_collect(KMatch* m, const KNode* p, bool alternative) {
    KC* c = m->u->c;
    switch(p->kind) {
        case KP_CLASS:
        case KP_MAPPING:
        case KP_SEQUENCE:
            for(int i = 0; i < p->l.n && p->kind != KP_MAPPING; i++)
                k_match_collect(m, p->l.v[i], alternative);
            for(int i = 0; i < p->m.n; i++)
                k_match_collect(m, p->kind == KP_CLASS ? p->m.v[i]->a : p->m.v[i], alternative);
            break;
        case KP_AS: k_match_collect(m, p->a, alternative); break;
        case KP_OR: {
            int before = m->n_names;
            k_match_collect(m, p->l.v[0], alternative);
            for(int i = 1; i < p->l.n; i++) {
                KMatch other = {.u = m->u};
                k_match_collect(&other, p->l.v[i], false);
                bool same = other.n_names == m->n_names - before;
                for(int j = 0; same && j < other.n_names; j++) {
                    bool found = false;
                    for(int k = before; k < m->n_names; k++)
                        found = found || m->names[k] == other.names[j];
                    same = found;
                }
                if(!same) k_error(c, K_AT(p), "alternative patterns bind different names");
            }
            for(int i = 0; i + 1 < p->l.n; i++) {
                if(k_irrefutable(p->l.v[i])) k_check_unreachable(c, p->l.v[i]);
            }
            return;
        }
        default: break;
    }
    bool binds = p->kind == KP_CAPTURE || p->kind == KP_STAR || p->kind == KP_AS ||
                 p->kind == KP_MAPPING;
    if(!binds || p->name == NULL) return;
    for(int i = 0; i < m->n_names; i++) {
        if(m->names[i] == p->name) {
            k_error(c, K_AT(p), "multiple assignments to name '%s' in pattern", py_name2str(p->name));
        }
    }
    K_PUSH(c, m->names, m->n_names, m->cap_names, p->name);
}

// [captures, ..., value] -> [captures, ...]; `depth` counts the values above `captures`
static void k_match_capture(KMatch* m, py_Name name) {
    if(name == NULL) {
        k_emit(m->u, OP_POP_TOP, 0);
    } else {
        int index = 0;
        while(m->names[index] != name)
            index++;
        if(index > 255 || m->depth > 255) k_error(m->u->c, K_LINE(m->u->line), "pattern is too large");
        k_emit(m->u, OP_MATCH_CAPTURE, index | m->depth << 8);
    }
    m->depth--;
}

// Test the value on top of the stack and consume it. On failure, control goes to fail[depth].
static void k_match_pattern(KMatch* m, KNode* p) {
    KUnit* u = m->u;
    u->line = p->line;
    switch(p->kind) {
        case KP_VALUE:
            k_gen(u, p->a);
            k_emit(u, OP_COMPARE_EQ, 0);
            m->depth--;
            k_match_fail(m, OP_POP_JUMP_IF_FALSE);
            break;
        case KP_SINGLETON:
            k_gen(u, p->a);
            k_emit(u, OP_IS_OP, 0);
            m->depth--;
            k_match_fail(m, OP_POP_JUMP_IF_FALSE);
            break;
        case KP_CAPTURE: k_match_capture(m, p->name); break;
        case KP_AS:
            k_emit(u, OP_DUP_TOP, 0);
            m->depth++;
            k_match_pattern(m, p->a);
            k_match_capture(m, p->name);
            break;
        case KP_SEQUENCE: {
            int star = -1;
            for(int i = 0; i < p->l.n; i++) {
                if(p->l.v[i]->kind == KP_STAR) star = i;
            }
            int length = p->l.n - (star >= 0);
            k_emit(u, OP_MATCH_SEQUENCE, length << 1 | (star >= 0));
            k_match_fail(m, OP_POP_JUMP_IF_FALSE);
            for(int i = 0; i < p->l.n; i++) {
                KNode* item = p->l.v[i];
                if((item->kind == KP_CAPTURE || item->kind == KP_STAR) && item->name == NULL) continue;
                if(i == star) {
                    int after = p->l.n - star - 1;
                    if(star > 255 || after > 255) k_error(u->c, K_AT(p), "pattern is too large");
                    k_emit(u, OP_MATCH_STAR, star | after << 8);
                    m->depth++;
                    k_match_capture(m, item->name);
                    continue;
                }
                k_emit(u, OP_DUP_TOP, 0);
                int index = star >= 0 && i > star ? i - p->l.n : i;
                k_emit(u, OP_LOAD_SMALL_INT, (uint16_t)(int16_t)index);
                k_emit(u, OP_LOAD_SUBSCR, 0);
                m->depth++;
                k_match_pattern(m, item);
            }
            k_emit(u, OP_POP_TOP, 0);
            m->depth--;
            break;
        }
        case KP_MAPPING:
            k_emit(u, OP_MATCH_MAPPING, p->l.n);
            k_match_fail(m, OP_POP_JUMP_IF_FALSE);
            for(int i = 0; i < p->l.n; i++) {
                // [value] -> [value, item, found]
                k_gen(u, p->l.v[i]);
                k_emit(u, OP_MATCH_KEY, 0);
                m->depth++;
                k_match_fail(m, OP_POP_JUMP_IF_FALSE);
                k_match_pattern(m, p->m.v[i]);
            }
            if(p->name) {
                for(int i = 0; i < p->l.n; i++)
                    k_gen(u, p->l.v[i]);
                k_emit(u, OP_MATCH_REST, p->l.n);
                k_match_capture(m, p->name);
            } else {
                k_emit(u, OP_POP_TOP, 0);
                m->depth--;
            }
            break;
        case KP_CLASS: {
            // [value, class, keyword names...] -> [attributes, matched]
            k_gen(u, p->a);
            for(int i = 0; i < p->m.n; i++) {
                c11_sv text = py_name2sv(p->m.v[i]->name);
                k_gen_string(u, text.data, text.size);
            }
            if(p->l.n > 255 || p->m.n > 255) k_error(u->c, K_AT(p), "pattern is too large");
            k_emit(u, OP_MATCH_CLASS, p->l.n | p->m.n << 8);
            k_match_fail(m, OP_POP_JUMP_IF_FALSE);
            for(int i = 0; i < p->l.n + p->m.n; i++) {
                KNode* item = i < p->l.n ? p->l.v[i] : p->m.v[i - p->l.n]->a;
                if(item->kind == KP_CAPTURE && item->name == NULL) continue;
                k_emit(u, OP_DUP_TOP, 0);
                k_emit(u, OP_LOAD_SMALL_INT, i);
                k_emit(u, OP_LOAD_SUBSCR, 0);
                m->depth++;
                k_match_pattern(m, item);
            }
            k_emit(u, OP_POP_TOP, 0);
            m->depth--;
            break;
        }
        case KP_OR: {
            KLabel* matched = k_label(u);
            for(int i = 0; i < p->l.n; i++) {
                KMatch inner = {.u = u, .names = m->names, .n_names = m->n_names};
                k_emit(u, OP_DUP_TOP, 0);
                // the depth of the captures counts from the outer pattern, the failures from here
                int base = m->depth;
                inner.depth = base + 1;
                // levels up to `base` stay on the stack when an alternative fails
                for(int d = 0; d <= base; d++) {
                    KLabel* label = k_label(u);
                    K_PUSH(u->c, inner.fail, inner.n_fail, inner.cap_fail, label);
                }
                k_match_pattern(&inner, p->l.v[i]);
                k_jump(u, OP_JUMP_FORWARD, matched);
                for(int d = inner.n_fail - 1; d > base; d--) {
                    k_place(u, inner.fail[d]);
                    k_emit(u, OP_POP_TOP, 0);
                }
                k_place(u, inner.fail[base]);
            }
            k_match_fail(m, OP_JUMP_FORWARD);
            k_place(u, matched);
            k_emit(u, OP_POP_TOP, 0);
            m->depth--;
            break;
        }
        default: k_error(u->c, K_AT(p), "invalid syntax");
    }
}

static void k_gen_match(KUnit* u, KNode* n) {
    KLabel* end = k_label(u);
    k_gen(u, n->a);
    for(int i = 0; i < n->l.n; i++) {
        KNode* branch = n->l.v[i];
        KMatch m = {.u = u};
        KLabel* next = k_label(u);
        u->line = branch->line;
        k_match_collect(&m, branch->a, true);
        // names are bound only once the whole pattern matches: [subject, captures, subject]
        for(int j = 0; j < m.n_names; j++) {
            k_emit(u, OP_LOAD_NONE, 0);
            if((j + 1) % K_STACK_ITEMS == 0 || j + 1 == m.n_names) {
                k_emit(u, OP_BUILD_LIST, j % K_STACK_ITEMS + 1);
                if(j >= K_STACK_ITEMS) k_error(u->c, K_AT(branch), "pattern is too large");
            }
        }
        if(m.n_names == 0) k_emit(u, OP_LOAD_NONE, 0);
        k_emit(u, OP_ROT_TWO, 0);
        k_emit(u, OP_DUP_TOP, 0);
        k_emit(u, OP_ROT_THREE, 0);
        // [subject, captures, subject]
        m.depth = 1;
        k_match_pattern(&m, branch->a);
        // [subject, captures]
        if(m.n_names) {
            k_emit(u, OP_UNPACK_SEQUENCE, m.n_names);
            for(int j = 0; j < m.n_names; j++)
                k_gen_name(u, m.names[j], KA_STORE);
        } else {
            k_emit(u, OP_POP_TOP, 0);
        }
        if(branch->b) {
            u->line = branch->b->line;
            k_gen_condition(u, branch->b, false, next);
        }
        k_emit(u, OP_POP_TOP, 0);
        k_gen_statements(u, &branch->l);
        k_jump(u, OP_JUMP_FORWARD, end);
        if(m.n_fail) {
            k_match_place_failures(&m);
            k_emit(u, OP_POP_TOP, 0);
        }
        k_place(u, next);
    }
    k_emit(u, OP_POP_TOP, 0);
    k_place(u, end);
}

static void k_gen_decorated(KUnit* u, KNode* n) {
    for(int i = 0; i < n->m.n; i++) {
        k_gen(u, n->m.v[i]);
        k_emit(u, OP_LOAD_NULL, 0);
    }
    u->line = n->line;
    if(n->kind == KS_CLASS) k_gen_class(u, n);
    else k_gen_function(u, n, py_name2str(n->name), n->args);
    for(int i = n->m.n - 1; i >= 0; i--) {
        u->line = n->m.v[i]->line;
        k_emit(u, OP_CALL, 1);
    }
    if(!n->flag) k_gen_name(u, n->name, KA_STORE);
}

static void k_gen_statement(KUnit* u, KNode* n) {
    KC* c = u->c;
    if(++c->depth > K_MAX_DEPTH * 4) k_error(c, K_AT(n), "too many nested statements");
    u->line = n->line;
    switch((KKind)n->kind) {
        case KS_EXPR:
            if(c->src->mode == SINGLE_MODE && u->decl == NULL) {
                k_gen(u, n->a);
                k_emit(u, OP_PRINT_EXPR, 0);
                break;
            }
            if(n->a->kind <= KE_BYTES && n->a->kind != KE_BIGINT) break;  // no effect
            k_gen(u, n->a);
            k_emit(u, OP_POP_TOP, 0);
            break;
        case KS_ASSIGN:
            k_gen(u, n->a);
            for(int i = 0; i < n->l.n; i++) {
                if(i + 1 < n->l.n) k_emit(u, OP_DUP_TOP, 0);
                k_gen_store(u, n->l.v[i]);
            }
            break;
        case KS_AUGASSIGN: k_gen_augmented(u, n); break;
        case KS_ANNASSIGN: k_gen_annotated(u, n); break;
        case KS_RETURN: {
            if(u->decl == NULL || u->decl->is_class) {
                k_error(c, K_AT(n), "'return' outside function");
            }
            if(n->a) k_gen(u, n->a);
            if(u->n_blocks) {
                k_gen_unwind(u, 0, n->a != NULL);
                u->line = n->line;
            }
            k_emit(u, OP_RETURN_VALUE, n->a ? BC_NOARG : BC_RETURN_VIRTUAL);
            break;
        }
        case KS_DEL:
            for(int i = 0; i < n->l.n; i++)
                k_gen_delete(u, n->l.v[i]);
            break;
        case KS_PASS: break;
        case KS_BREAK:
        case KS_CONTINUE: {
            int loop = k_innermost_loop(u);
            bool is_break = n->kind == KS_BREAK;
            if(loop < 0) {
                k_error(c, K_AT(n), is_break ? "'break' outside loop" : "'continue' not properly in loop");
            }
            KBlock block = u->blocks[loop];
            k_gen_unwind(u, is_break ? loop : loop + 1, false);
            u->line = n->line;
            if(is_break) {
                k_jump(u, OP_LOOP_BREAK, block.end);
            } else {
                k_jump(u, block.kind == KB_FOR ? OP_JUMP_FORWARD : OP_LOOP_CONTINUE, block.next);
            }
            break;
        }
        case KS_IF: k_gen_if(u, n); break;
        case KS_WHILE:
        case KS_FOR: k_gen_loop(u, n); break;
        case KS_TRY: k_gen_try(u, n); break;
        case KS_WITH: k_gen_with(u, n, 0); break;
        case KS_RAISE:
            if(n->a == NULL) {
                k_emit(u, OP_RE_RAISE, 1);
                break;
            }
            k_gen(u, n->a);
            if(n->b) k_gen(u, n->b);
            k_emit(u, OP_RAISE, n->b != NULL);
            break;
        case KS_ASSERT: {
            if(k_optimize > 0) break;
            KLabel* end = k_label(u);
            k_gen_condition(u, n->a, true, end);
            if(n->b) k_gen(u, n->b);
            k_emit(u, OP_RAISE_ASSERT, n->b != NULL);
            k_place(u, end);
            break;
        }
        case KS_IMPORT: k_gen_import(u, n); break;
        case KS_FROM: k_gen_from(u, n); break;
        case KS_GLOBAL:
        case KS_NONLOCAL: break;
        case KS_DEF:
        case KS_CLASS: k_gen_decorated(u, n); break;
        case KS_MATCH: k_gen_match(u, n); break;
        default: k_error(c, K_AT(n), "invalid syntax");
    }
    c->depth--;
}

static void k_gen_statements(KUnit* u, const KList* list) {
    for(int i = 0; i < list->n; i++)
        k_gen_statement(u, list->v[i]);
}
