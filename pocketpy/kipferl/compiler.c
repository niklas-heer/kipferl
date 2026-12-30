// Kipferl's Python compiler. vendor/pocketpy.c includes this file in place of PocketPy's own
// single-pass compiler and calls pk_compile(). See README.md in this directory.

#include "lexer.c"
#include "ast.c"
#include "literals.c"
#include "parser.c"
#include "symtable.c"
#include "codegen.c"

static void k_compile(KC* c, CodeObject* out) {
    const char* source = c->src->source->data;
    c->toks = k_tokenize(c, source, source + c->src->source->size, 1, false);
    KList body = {0};
    k_parse_file(c, &body);
    c->is_parsed = true;
    KUnit unit;
    KUnit* u = &unit;
    k_open_unit(u, NULL, c, out, NULL, k_build_symtable(c, &body));
    u->line = 1;
    out->start_line = 1;
    out->end_line = c->src->line_starts.length;
    if(c->src->mode == EVAL_MODE) {
        k_gen(u, body.v[0]);
        k_emit(u, OP_RETURN_VALUE, BC_NOARG);
    } else {
        KNode* doc;
        if(!c->src->is_dynamic && c->src->mode == EXEC_MODE && k_docstring(u, &body, &doc)) {
            k_gen_string(u, doc->str, doc->len);
            k_gen_name(u, py_name("__doc__"), KA_STORE);
        }
        k_gen_statements(u, &body);
    }
    k_close_unit(u);
}

Error* pk_compile(SourceData_ src, CodeObject* out) {
    CodeObject__ctor(out, src, c11_string__sv(src->filename));
    KC* c = PK_MALLOC(sizeof(KC));
    memset(c, 0, sizeof(KC));
    c->src = src;
    if(setjmp(c->on_error)) CodeObject__dtor(out);
    else k_compile(c, out);
    Error* error = c->error;
    k_free_all(c);
    PK_FREE(c);
    return error;
}
