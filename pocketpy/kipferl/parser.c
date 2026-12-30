// Kipferl's Python parser: recursive descent over the token array. Included by compiler.c.
// The error messages are those of CPython 3.12.

static KNode* k_parse_expression(KC* c);
static KNode* k_parse_named_expression(KC* c);
static KNode* k_parse_star_expressions(KC* c);
static KNode* k_parse_binary(KC* c, int min_level);
static KNode* k_parse_targets(KC* c);
static void k_parse_block(KC* c, KList* out, const char* what, int line);
static KNode* k_parse_statement_yield(KC* c);
_Noreturn static void k_missing_comma(KC* c, const KNode* before);

// `*a b`: only a whole expression can miss a comma after it
static KNode* k_unstarred(KNode* n) { return n && n->kind == KE_STARRED ? NULL : n; }

#define K_TOK(c) (&(c)->toks[(c)->pos])
#define K_KIND(c) ((KT)(c)->toks[(c)->pos].kind)
#define K_PEEK(c) ((KT)((c)->toks[(c)->pos].kind == KT_EOF ? KT_EOF : (c)->toks[(c)->pos + 1].kind))

_Noreturn static void k_raise_lex_error(KC* c) {
    k_raise(c, c->lex_error_kind, c->lex_error_line, c->lex_error_from, c->lex_error_to,
            c->lex_error_newline, c->lex_error);
}

// CPython shows a line without its end when it has read more lines than that
static bool k_is_last_line(const KC* c, int line) {
    return c->toks == NULL || c->is_parsed || line >= K_TOK(c)->line;
}

// A bracket that never closes explains an error on a later line better than the error itself.
_Noreturn static void k_syntax_error(KC* c, int line, const char* from, const char* to,
                                     const char* fmt, ...) {
    va_list args;
    va_start(args, fmt);
    char* msg = k_vformat(c, fmt, args);
    va_end(args);
    if(c->lex_error_unclosed && c11__max(line, K_TOK(c)->line) > c->lex_error_line) k_raise_lex_error(c);
    k_raise(c, ErrorKind_SYNTAX, line, from, to, k_is_last_line(c, line), msg);
}

// CPython finds some errors only after parsing. They have no source line in exec().
#define k_late_error(c, ...)                                                                       \
    do {                                                                                           \
        (c)->is_parsed = true;                                                                     \
        k_syntax_error((c), __VA_ARGS__);                                                          \
    } while(0)

_Noreturn static void k_invalid_syntax(KC* c) {
    KTok* tok = K_TOK(c);
    if(tok->kind == KT_INDENT) {
        k_raise(c, ErrorKind_INDENTATION, tok->line, tok->s - 1, k_no_end, true, "unexpected indent");
    }
    bool in_line = c->lex_error_unclosed && tok->kind != KT_ERROR && tok->line <= c->lex_error_line;
    if(c->lex_error && !in_line) k_raise_lex_error(c);
    int line = tok->line;
    if((tok->kind == KT_EOF || tok->kind == KT_DEDENT) && c->pos > 0) line = c->toks[c->pos - 1].line;
    k_error(c, line, tok->s, tok->e, c->in_fstring ? "f-string: invalid syntax" : "invalid syntax");
}

static bool k_accept(KC* c, KT kind) {
    if(K_KIND(c) != kind) return false;
    c->pos++;
    return true;
}

static KTok* k_expect(KC* c, KT kind) {
    if(K_KIND(c) != kind) k_invalid_syntax(c);
    return &c->toks[c->pos++];
}

static void k_enter(KC* c) {
    if(++c->depth > K_MAX_DEPTH) k_error(c, K_AT(K_TOK(c)), "too many nested expressions");
}

static void k_leave(KC* c) { c->depth--; }

static KNode* k_node(KC* c, KKind kind, const KTok* start) {
    KNode* n = k_alloc(c, sizeof(KNode));
    n->kind = (uint8_t)kind;
    n->line = start->line;
    n->s = start->s;
    n->e = c->pos > 0 ? c->toks[c->pos - 1].e : start->e;
    return n;
}

// A node that starts where `first` does
static KNode* k_node_from(KC* c, KKind kind, const KNode* first) {
    KNode* n = k_alloc(c, sizeof(KNode));
    n->kind = (uint8_t)kind;
    n->line = first->line;
    n->s = first->s;
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static py_Name k_tok_name(const KTok* tok) {
    return py_namev((c11_sv){tok->s, (int)(tok->e - tok->s)});
}

static bool k_tok_is(const KTok* tok, const char* text) {
    size_t n = strlen(text);
    return tok->kind == KT_NAME && (size_t)(tok->e - tok->s) == n && memcmp(tok->s, text, n) == 0;
}

static bool k_starts_expression(KT kind) {
    switch(kind) {
        case KT_NAME:
        case KT_INT:
        case KT_BIGINT:
        case KT_FLOAT:
        case KT_IMAG:
        case KT_STRING:
        case KT_BYTES:
        case KT_FSTRING:
        case KT_LPAR:
        case KT_LSQB:
        case KT_LBRACE:
        case KT_ELLIPSIS:
        case KT_MINUS:
        case KT_PLUS:
        case KT_TILDE:
        case KT_False:
        case KT_None:
        case KT_True:
        case KT_lambda:
        case KT_not:
        case KT_await: return true;
        default: return false;
    }
}

/************ f-strings ************/

static KNode* k_parse_fstring_text(KC* c, const char* p, const char* end, char quote, int quotes,
                                   bool raw, bool spec, int line, const KTok* tok);

// A replacement field; `p` is just after `{`. Returns the byte after `}`.
static const char* k_parse_field(KC* c, const char* p, const char* end, char quote, int quotes,
                                 bool raw, int* line, KNode* out, const KTok* tok) {
    KScan k = {.end = end};
    const char* begin = p;
    int first_line = *line;
    const char* stop = k_scan_field(&k, p, quote, quotes, true);
    if(stop == NULL) k_error(c, first_line, k.at, k.at, "%s", k.error);
    const char* e = stop;
    while(e > p && (e[-1] == ' ' || e[-1] == '\t' || e[-1] == '\n' || e[-1] == '\f'))
        e--;
    const char* s = p;
    while(s < e && (*s == ' ' || *s == '\t' || *s == '\n' || *s == '\f'))
        s++;
    char after[2] = {*stop, 0};
    if(s == e) k_error(c, first_line, stop, stop + 1, "f-string: valid expression required before '%s'", after);

    // parse the expression with its own tokens
    KTok* toks = c->toks;
    int pos = c->pos;
    c->toks = k_tokenize(c, p, stop, first_line, true);
    c->pos = 0;
    c->in_fstring++;
    KNode* value = K_KIND(c) == KT_yield ? k_parse_statement_yield(c) : k_parse_star_expressions(c);
    if(K_KIND(c) == KT_EQUAL) k_invalid_syntax(c);
    if(K_KIND(c) != KT_EOF) {
        if(K_KIND(c) != KT_ERROR && k_starts_expression(K_KIND(c))) {
            k_missing_comma(c, k_unstarred(value));
        }
        k_invalid_syntax(c);
    }
    c->in_fstring--;
    c->toks = toks;
    c->pos = pos;

    KNode* field = k_node(c, KE_FIELD, tok);
    field->line = first_line;
    field->a = value;
    *line += k.lines;
    p = stop;
    if(*p == '=') {
        // `{x = }` shows its own text and, without a conversion or a format, the repr
        p++;
        while(p < end && (*p == ' ' || *p == '\t' || *p == '\n')) {
            if(*p == '\n') ++*line;
            p++;
        }
        KNode* text = k_node(c, KE_STR, tok);
        text->len = (int)(p - begin);
        text->str = k_strndup(c, begin, (size_t)(p - begin));
        field->flag = true;
        k_append(c, &out->l, text);
    }
    if(p < end && *p == '!') {
        p++;
        const char* conversion = p;
        while(p < end && (k_is_ident_start(p) || k_is_digit(*p)))
            p++;
        if(p == conversion) {
            k_error(c, *line, p, p + 1, "f-string: missing conversion character");
        }
        if(p - conversion != 1 || (*conversion != 's' && *conversion != 'r' && *conversion != 'a')) {
            k_error(c, *line, conversion, p,
                    "f-string: invalid conversion character '%.*s': expected 's', 'r', or 'a'",
                    (int)(p - conversion), conversion);
        }
        field->op = (uint8_t)*conversion;
    }
    if(p < end && *p == ':') {
        p++;
        KScan spec = {.end = end};
        // scan from the colon to find the closing brace
        const char* close = k_scan_field(&spec, p - 1, quote, quotes, false);
        if(close == NULL) k_error(c, *line, spec.at, spec.at, "%s", spec.error);
        field->b = k_parse_fstring_text(c, p, close, quote, quotes, raw, true, *line, tok);
        *line += spec.lines;
        p = close;
    } else if(field->flag && field->op == 0) {
        field->op = 'r';
    }
    if(p >= end || *p != '}') k_error(c, *line, p, p + 1, "f-string: expecting '}'");
    k_append(c, &out->l, field);
    return p + 1;
}

// The parts of an f-string (or of a format specification) as one KE_FSTRING.
static KNode* k_parse_fstring_text(KC* c, const char* p, const char* end, char quote, int quotes,
                                   bool raw, bool spec, int line, const KTok* tok) {
    k_enter(c);
    KNode* out = k_node(c, KE_FSTRING, tok);
    out->line = line;
    while(p < end) {
        const char* s = p;
        while(p < end) {
            if(*p == '\\' && !raw && p + 1 < end) {
                if(p[1] == 'N' && p + 2 < end && p[2] == '{') {
                    while(p < end && *p != '}')
                        p++;
                    continue;
                }
                p += p[1] == '{' || p[1] == '}' ? 1 : 2;
                continue;
            }
            if(*p == '{') {
                if(spec || p + 1 == end || p[1] != '{') break;
                p += 2;
                continue;
            }
            if(*p == '}') {
                if(p + 1 == end || p[1] != '}') {
                    k_raise(c, ErrorKind_SYNTAX, line, p, p, false, "f-string: single '}' is not allowed");
                }
                p += 2;
                continue;
            }
            p++;
        }
        if(p > s) {
            KText text = {0};
            c->literal = tok;
            k_decode_text(c, s, p, raw, false, !spec, line, &text);
            for(const char* q = s; q < p; q++)
                line += *q == '\n';
            KNode* part = k_node(c, KE_STR, tok);
            part->line = line;
            part->str = text.v;
            part->len = text.n;
            k_append(c, &out->l, part);
        }
        if(p < end) {
            p = k_parse_field(c, p + 1, end, quote, quotes, raw, &line, out, tok);
        }
    }
    k_leave(c);
    return out;
}

/************ atoms ************/

static KNode* k_parse_strings(KC* c) {
    KTok* first = K_TOK(c);
    bool bytes = first->kind == KT_BYTES;
    bool fstring = false;
    KText text = {0};
    KNode* parts = NULL;
    k_text_add(c, &text, "", 0);
    int text_line = first->line;
    while(true) {
        KTok* tok = K_TOK(c);
        if(tok->kind != KT_STRING && tok->kind != KT_BYTES && tok->kind != KT_FSTRING) break;
        if((tok->kind == KT_BYTES) != bytes) {
            while(K_KIND(c) == KT_STRING || K_KIND(c) == KT_BYTES || K_KIND(c) == KT_FSTRING)
                c->pos++;
            k_syntax_error(c, K_AT(K_TOK(c)), "cannot mix bytes and nonbytes literals");
        }
        const char* s = tok->s + tok->quote;
        const char* e = tok->e - tok->quotes;
        if(bytes) {
            for(const char* p = s; p < e; p++) {
                if((unsigned char)*p >= 0x80) {
                    k_error(c, K_AT(tok), "bytes can only contain ASCII literal characters");
                }
            }
        }
        if(tok->kind == KT_FSTRING) {
            if(!fstring) {
                fstring = true;
                parts = k_node(c, KE_FSTRING, first);
            }
            KNode* node = k_parse_fstring_text(c, s, e, e[0], tok->quotes, tok->raw, false,
                                               tok->line, tok);
            for(int i = 0; i < node->l.n; i++) {
                KNode* part = node->l.v[i];
                if(part->kind == KE_STR) {
                    k_text_add(c, &text, part->str, part->len);
                    continue;
                }
                if(text.n) {
                    KNode* str = k_node(c, KE_STR, first);
                    str->line = text_line;
                    str->str = text.v;
                    str->len = text.n;
                    k_append(c, &parts->l, str);
                    text = (KText){0};
                }
                k_append(c, &parts->l, part);
                text_line = tok->line;
            }
        } else {
            c->literal = tok;
            k_decode_text(c, s, e, tok->raw, bytes, false, tok->line, &text);
        }
        c->pos++;
    }
    KNode* n;
    if(fstring) {
        n = parts;
        if(text.n) {
            KNode* str = k_node(c, KE_STR, first);
            str->str = text.v;
            str->len = text.n;
            k_append(c, &n->l, str);
        }
        n->e = c->toks[c->pos - 1].e;
        return n;
    }
    n = k_node(c, bytes ? KE_BYTES : KE_STR, first);
    k_text_add(c, &text, "", 0);
    n->str = text.v;
    n->len = text.n;
    return n;
}

_Noreturn static void k_cannot_assign(KC* c, const KNode* n) {
    k_syntax_error(c, K_AT(n), "cannot assign to %s", k_describe(n));
}

// Check an assignment target. `verb` is "assign to" or "delete".
static void k_check_target(KC* c, KNode* n, const char* verb) {
    switch(n->kind) {
        case KE_NAME:
        case KE_ATTR:
        case KE_SUBSCR: return;
        case KE_STARRED:
            if(*verb == 'd') break;
            k_check_target(c, n->a, verb);
            return;
        case KE_TUPLE:
        case KE_LIST: {
            int stars = 0;
            for(int i = 0; i < n->l.n; i++) {
                k_check_target(c, n->l.v[i], verb);
                stars += n->l.v[i]->kind == KE_STARRED;
            }
            if(stars > 1) {
                k_late_error(c, K_AT(n), "multiple starred expressions in assignment");
            }
            return;
        }
        default: break;
    }
    k_syntax_error(c, K_AT(n), "cannot %s %s", verb, k_describe(n));
}

// The `for ... in ... if ...` clauses of a comprehension
static void k_parse_comp_for(KC* c, KList* out) {
    while(K_KIND(c) == KT_for || K_KIND(c) == KT_async) {
        KTok* start = K_TOK(c);
        if(start->kind == KT_async) {
            k_syntax_error(c, K_AT(start),
                           "asynchronous comprehensions are not supported by Kipferl yet");
        }
        c->pos++;
        KNode* n = k_node(c, KE_FOR, start);
        n->a = k_parse_targets(c);
        k_check_target(c, n->a, "assign to");
        k_expect(c, KT_in);
        n->b = k_parse_binary(c, 0);
        while(k_accept(c, KT_if)) {
            k_append(c, &n->l, k_parse_binary(c, 0));
        }
        k_append(c, out, n);
    }
}

static KNode* k_parse_star_named(KC* c) {
    if(K_KIND(c) == KT_STAR) {
        KTok* start = K_TOK(c);
        c->pos++;
        KNode* value = k_parse_binary(c, 4);
        KNode* n = k_node(c, KE_STARRED, start);
        n->a = value;
        return n;
    }
    return k_parse_named_expression(c);
}

// The end of the expression that follows, for the place of an error. The parser stays where it is.
static const char* k_end_of_expression(KC* c, KNode* (*parse)(KC*)) {
    KC saved = *c;
    const char* end = K_TOK(c)->e;
    if(setjmp(c->on_error) == 0) {
        parse(c);
        end = c->toks[c->pos - 1].e;
    } else {
        PK_DECREF(c->error->src);
        PK_FREE(c->error);
    }
    saved.arena = c->arena;
    *c = saved;
    return end;
}

static KNode* k_parse_or_test(KC* c) { return k_parse_binary(c, 0); }

// Not a comparison, `not`, `and`, `or`, a lambda or a conditional expression
static bool k_is_operand(const KNode* n) {
    if(n->parens) return true;
    switch(n->kind) {
        case KE_COMPARE:
        case KE_BOOLOP:
        case KE_LAMBDA:
        case KE_IFEXP: return false;
        case KE_UNARY: return n->op != KU_NOT;
        default: return true;
    }
}

// `if x = 3:` and `[x = 3]`: an assignment where a value is expected
static void k_reject_assignment(KC* c, const KNode* n) {
    if(n->kind == KE_NAME) {
        c->pos++;
        const char* end = k_end_of_expression(c, k_parse_or_test);
        k_syntax_error(c, n->line, n->s, end,
                       "invalid syntax. Maybe you meant '==' or ':=' instead of '='?");
    }
    if(n->kind != KE_TUPLE && n->kind != KE_LIST && k_is_operand(n)) {
        k_syntax_error(c, K_AT(n), "cannot assign to %s here. Maybe you meant '==' instead of '='?",
                       k_describe(n));
    }
}

// After an element of a bracketed list: the separator, or the most helpful error.
_Noreturn static void k_missing_comma(KC* c, const KNode* before) {
    if(K_KIND(c) == KT_ERROR || before == NULL) k_invalid_syntax(c);
    if(K_KIND(c) == KT_EQUAL) k_reject_assignment(c, before);
    // the comma is missing after the last part
    while(!before->parens) {
        if(before->kind == KE_IFEXP) before = before->c;
        else if(before->kind == KE_LAMBDA) before = before->a;
        else if(before->kind == KE_TUPLE && before->l.n) before = before->l.v[before->l.n - 1];
        else break;
    }
    bool name_string = before->kind == KE_NAME && !before->parens &&
                       (K_KIND(c) == KT_STRING || K_KIND(c) == KT_BYTES || K_KIND(c) == KT_FSTRING);
    if(k_starts_expression(K_KIND(c)) && !name_string) {
        const char* end = k_end_of_expression(c, k_parse_expression);
        k_syntax_error(c, before->line, before->s, end, "invalid syntax. Perhaps you forgot a comma?");
    }
    k_invalid_syntax(c);
}

static KNode* k_parse_group(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    if(k_accept(c, KT_RPAR)) {
        KNode* n = k_node(c, KE_TUPLE, start);
        n->parens = true;
        return n;
    }
    KNode* first;
    if(K_KIND(c) == KT_yield) {
        first = k_parse_statement_yield(c);
    } else {
        first = k_parse_star_named(c);
        if(K_KIND(c) == KT_for || K_KIND(c) == KT_async) {
            if(first->kind == KE_STARRED) {
                k_syntax_error(c, K_AT(first), "iterable unpacking cannot be used in comprehension");
            }
            KNode* n = k_node(c, KE_GENEXP, start);
            n->a = first;
            k_parse_comp_for(c, &n->l);
            if(K_KIND(c) != KT_RPAR) k_invalid_syntax(c);
            c->pos++;
            n->e = c->toks[c->pos - 1].e;
            n->parens = true;
            return n;
        }
        if(K_KIND(c) == KT_COMMA) {
            KNode* n = k_node(c, KE_TUPLE, start);
            k_append(c, &n->l, first);
            while(k_accept(c, KT_COMMA)) {
                if(K_KIND(c) == KT_RPAR) break;
                first = k_parse_star_named(c);
                k_append(c, &n->l, first);
            }
            if(K_KIND(c) != KT_RPAR) k_missing_comma(c, k_unstarred(first));
            c->pos++;
            n->e = c->toks[c->pos - 1].e;
            n->parens = true;
            return n;
        }
    }
    if(K_KIND(c) != KT_RPAR) k_missing_comma(c, first);
    if(first->kind == KE_STARRED) {
        k_syntax_error(c, K_AT(first), "cannot use starred expression here");
    }
    c->pos++;
    first->parens = true;
    return first;
}

// `[a, b for a in c]`
static void k_reject_bare_target(KC* c, const KList* items) {
    if(K_KIND(c) != KT_for) return;
    k_syntax_error(c, items->v[0]->line, items->v[0]->s, K_TOK(c)[-1].e,
                   "did you forget parentheses around the comprehension target?");
}

static KNode* k_parse_list(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KE_LIST, start);
    if(!k_accept(c, KT_RSQB)) {
        KNode* item = k_parse_star_named(c);
        if(K_KIND(c) == KT_for || K_KIND(c) == KT_async) {
            if(item->kind == KE_STARRED) {
                k_syntax_error(c, K_AT(item), "iterable unpacking cannot be used in comprehension");
            }
            n->kind = KE_LISTCOMP;
            n->a = item;
            k_parse_comp_for(c, &n->l);
            item = NULL;
        } else {
            k_append(c, &n->l, item);
            while(k_accept(c, KT_COMMA)) {
                if(K_KIND(c) == KT_RSQB) break;
                k_reject_bare_target(c, &n->l);
                item = k_parse_star_named(c);
                k_append(c, &n->l, item);
            }
            k_reject_bare_target(c, &n->l);
        }
        if(K_KIND(c) != KT_RSQB) k_missing_comma(c, k_unstarred(item));
        c->pos++;
    }
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static KNode* k_parse_braces(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KE_DICT, start);
    if(!k_accept(c, KT_RBRACE)) {
        KNode* last = NULL;
        if(K_KIND(c) != KT_DSTAR) {
            last = k_parse_star_named(c);
            if(K_KIND(c) != KT_COLON) {
                n->kind = KE_SET;
                if(K_KIND(c) == KT_for || K_KIND(c) == KT_async) {
                    if(last->kind == KE_STARRED) {
                        k_syntax_error(c, K_AT(last),
                                       "iterable unpacking cannot be used in comprehension");
                    }
                    n->kind = KE_SETCOMP;
                    n->a = last;
                    k_parse_comp_for(c, &n->l);
                    last = NULL;
                } else {
                    k_append(c, &n->l, last);
                    while(k_accept(c, KT_COMMA)) {
                        if(K_KIND(c) == KT_RBRACE) break;
                        k_reject_bare_target(c, &n->l);
                        last = k_parse_star_named(c);
                        k_append(c, &n->l, last);
                    }
                    k_reject_bare_target(c, &n->l);
                }
                if(K_KIND(c) != KT_RBRACE) k_missing_comma(c, k_unstarred(last));
                c->pos++;
                n->e = c->toks[c->pos - 1].e;
                return n;
            }
            if(last->kind == KE_STARRED || (last->kind == KE_NAMED && !last->parens)) {
                k_invalid_syntax(c);
            }
        }
        while(true) {
            KNode* value;
            KTok* stars = K_TOK(c);
            if(k_accept(c, KT_DSTAR)) {
                value = k_parse_binary(c, 4);
                if(K_KIND(c) == KT_for) {
                    k_syntax_error(c, K_AT(stars),
                                   "dict unpacking cannot be used in dict comprehension");
                }
                k_append(c, &n->l, NULL);
            } else {
                if(last == NULL) last = k_parse_expression(c);
                if(!k_accept(c, KT_COLON)) {
                    if(K_KIND(c) == KT_ERROR) k_invalid_syntax(c);
                    // CPython counts from the last character
                    k_syntax_error(c, last->line, last->e - 1, NULL, "':' expected after dictionary key");
                }
                if(K_KIND(c) == KT_RBRACE || K_KIND(c) == KT_COMMA) {
                    k_syntax_error(c, K_AT(K_TOK(c) - 1),
                                   "expression expected after dictionary key and ':'");
                }
                if(K_KIND(c) == KT_STAR) {
                    k_syntax_error(c, K_TOK(c)->line, K_TOK(c)->s,
                                   k_end_of_expression(c, k_parse_star_named),
                                   "cannot use a starred expression in a dictionary value");
                }
                value = k_parse_expression(c);
                if(n->l.n == 0 && (K_KIND(c) == KT_for || K_KIND(c) == KT_async)) {
                    n->kind = KE_DICTCOMP;
                    n->a = last;
                    n->b = value;
                    k_parse_comp_for(c, &n->l);
                    last = NULL;
                    break;
                }
                k_append(c, &n->l, last);
            }
            k_append(c, &n->m, value);
            last = stars->kind == KT_DSTAR ? NULL : value;
            if(!k_accept(c, KT_COMMA) || K_KIND(c) == KT_RBRACE) break;
            last = NULL;
        }
        if(K_KIND(c) != KT_RBRACE) k_missing_comma(c, last);
        c->pos++;
    }
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static KNode* k_parse_atom(KC* c) {
    KTok* tok = K_TOK(c);
    KKind kind;
    switch(tok->kind) {
        case KT_NAME: {
            c->pos++;
            KNode* n = k_node(c, KE_NAME, tok);
            n->name = k_tok_name(tok);
            return n;
        }
        case KT_INT:
        case KT_BIGINT: {
            c->pos++;
            KNode* n = k_node(c, tok->kind == KT_INT ? KE_INT : KE_BIGINT, tok);
            n->i = tok->i;
            return n;
        }
        case KT_FLOAT:
        case KT_IMAG: {
            c->pos++;
            KNode* n = k_node(c, tok->kind == KT_FLOAT ? KE_FLOAT : KE_IMAG, tok);
            n->f = tok->f;
            return n;
        }
        case KT_STRING:
        case KT_BYTES:
        case KT_FSTRING: return k_parse_strings(c);
        case KT_LPAR: return k_parse_group(c);
        case KT_LSQB: return k_parse_list(c);
        case KT_LBRACE: return k_parse_braces(c);
        case KT_None: kind = KE_NONE; break;
        case KT_True: kind = KE_TRUE; break;
        case KT_False: kind = KE_FALSE; break;
        case KT_ELLIPSIS: kind = KE_ELLIPSIS; break;
        case KT_await:
            k_syntax_error(c, K_AT(tok), "'await' is not supported by Kipferl yet");
        default: k_invalid_syntax(c);
    }
    c->pos++;
    return k_node(c, kind, tok);
}

// The arguments of a call or the bases of a class; `(` has been consumed.
static void k_parse_arguments(KC* c, KNode* call, bool is_class) {
    bool keyword_seen = false;
    bool dstar_seen = false;
    KTok* comma = NULL;  // after the last `**a`
    KNode* last = NULL;
    while(K_KIND(c) != KT_RPAR) {
        KTok* start = K_TOK(c);
        if(start->kind == KT_STAR) {
            c->pos++;
            if(K_KIND(c) == KT_RPAR || K_KIND(c) == KT_COMMA) {
                k_syntax_error(c, K_AT(K_TOK(c)), "Invalid star expression");
            }
            KNode* value = k_parse_expression(c);
            if(dstar_seen) {
                k_syntax_error(c, K_SPAN(comma, value),
                               "iterable argument unpacking follows keyword argument unpacking");
            }
            KNode* n = k_node(c, KE_STARRED, start);
            n->a = value;
            k_append(c, &call->l, n);
            last = value;
        } else if(start->kind == KT_DSTAR) {
            c->pos++;
            KNode* value = k_parse_expression(c);
            KNode* n = k_node(c, KE_KEYWORD, start);
            n->a = value;
            k_append(c, &call->m, n);
            dstar_seen = true;
            comma = K_TOK(c);
            last = value;
        } else if(start->kind == KT_NAME && K_PEEK(c) == KT_EQUAL) {
            c->pos += 2;
            KNode* n = k_node(c, KE_KEYWORD, start);
            n->name = k_tok_name(start);
            if(K_KIND(c) == KT_COMMA || K_KIND(c) == KT_RPAR) {
                k_syntax_error(c, K_SPAN(start, start + 1), "expected argument value expression");
            }
            n->a = k_parse_expression(c);
            for(int i = 0; i < call->m.n; i++) {
                if(call->m.v[i]->name == n->name) {
                    k_late_error(c, K_SPAN(start, n->a), "keyword argument repeated: %s", py_name2str(n->name));
                }
            }
            if(K_KIND(c) == KT_for) {
                k_syntax_error(c, K_SPAN(start, start + 1),
                               "invalid syntax. Maybe you meant '==' or ':=' instead of '='?");
            }
            k_append(c, &call->m, n);
            keyword_seen = true;
            last = n->a;
        } else {
            KNode* value = k_parse_named_expression(c);
            if(K_KIND(c) == KT_EQUAL) {
                if(value->kind == KE_TRUE || value->kind == KE_FALSE || value->kind == KE_NONE) {
                    k_syntax_error(c, K_SPAN(value, K_TOK(c)), "cannot assign to %s", k_describe(value));
                }
                k_syntax_error(c, K_SPAN(value, K_TOK(c)),
                               "expression cannot contain assignment, perhaps you meant \"==\"?");
            }
            if(K_KIND(c) == KT_for || K_KIND(c) == KT_async) {
                if(is_class) k_invalid_syntax(c);
                KNode* n = k_node_from(c, KE_GENEXP, value);
                n->a = value;
                k_parse_comp_for(c, &n->l);
                n->e = c->toks[c->pos - 1].e;
                if(call->l.n || call->m.n || K_KIND(c) == KT_COMMA) {
                    bool trailing = !call->l.n && !call->m.n && K_PEEK(c) == KT_RPAR;
                    if(!trailing || K_KIND(c) != KT_COMMA) {
                        k_syntax_error(c, K_AT(n), "Generator expression must be parenthesized");
                    }
                }
                value = n;
            }
            if(dstar_seen) {
                k_syntax_error(c, K_AT(K_TOK(c)),
                               "positional argument follows keyword argument unpacking");
            }
            if(keyword_seen) {
                k_syntax_error(c, K_AT(K_TOK(c)), "positional argument follows keyword argument");
            }
            k_append(c, &call->l, value);
            last = value;
        }
        if(!k_accept(c, KT_COMMA)) break;
    }
    if(K_KIND(c) != KT_RPAR) {
        if(last == NULL || K_KIND(c) == KT_EQUAL) k_invalid_syntax(c);
        k_missing_comma(c, last);
    }
    c->pos++;
}

static KNode* k_parse_slice(KC* c) {
    KTok* start = K_TOK(c);
    if(start->kind == KT_STAR) return k_parse_star_named(c);
    KNode* lower = NULL;
    if(start->kind != KT_COLON) {
        lower = k_parse_named_expression(c);
        if(K_KIND(c) != KT_COLON) return lower;
    }
    c->pos++;
    KNode* n = k_node(c, KE_SLICE, start);
    n->a = lower;
    if(K_KIND(c) != KT_COLON && K_KIND(c) != KT_COMMA && K_KIND(c) != KT_RSQB) {
        n->b = k_parse_expression(c);
    }
    if(k_accept(c, KT_COLON) && K_KIND(c) != KT_COMMA && K_KIND(c) != KT_RSQB) {
        n->c = k_parse_expression(c);
    }
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static KNode* k_parse_primary(KC* c) {
    KNode* n = k_parse_atom(c);
    while(true) {
        switch(K_KIND(c)) {
            case KT_DOT: {
                c->pos++;
                KTok* name = k_expect(c, KT_NAME);
                KNode* attr = k_node_from(c, KE_ATTR, n);
                attr->line = name->line;
                attr->a = n;
                attr->name = k_tok_name(name);
                n = attr;
                break;
            }
            case KT_LPAR: {
                c->pos++;
                KNode* call = k_node_from(c, KE_CALL, n);
                call->a = n;
                call->line = n->line;
                k_parse_arguments(c, call, false);
                call->e = c->toks[c->pos - 1].e;
                n = call;
                break;
            }
            case KT_LSQB: {
                c->pos++;
                KNode* sub = k_node_from(c, KE_SUBSCR, n);
                sub->a = n;
                if(K_KIND(c) == KT_RSQB) k_invalid_syntax(c);
                KNode* index = k_parse_slice(c);
                if(K_KIND(c) == KT_COMMA || index->kind == KE_STARRED) {
                    KNode* tuple = k_node_from(c, KE_TUPLE, index);
                    k_append(c, &tuple->l, index);
                    while(k_accept(c, KT_COMMA)) {
                        if(K_KIND(c) == KT_RSQB) break;
                        index = k_parse_slice(c);
                        k_append(c, &tuple->l, index);
                    }
                    tuple->e = c->toks[c->pos - 1].e;
                    sub->b = tuple;
                } else {
                    sub->b = index;
                }
                if(K_KIND(c) != KT_RSQB) k_missing_comma(c, index);
                c->pos++;
                sub->e = c->toks[c->pos - 1].e;
                n = sub;
                break;
            }
            default: return n;
        }
    }
}

/************ operators ************/

static KNode* k_parse_unary(KC* c);

static KNode* k_parse_power(KC* c) {
    KNode* base = k_parse_primary(c);
    if(K_KIND(c) != KT_DSTAR) return base;
    c->pos++;
    k_enter(c);
    KNode* exponent = k_parse_unary(c);
    k_leave(c);
    KNode* n = k_node_from(c, KE_BINOP, base);
    n->op = KT_DSTAR;
    n->a = base;
    n->b = exponent;
    return n;
}

static KNode* k_parse_unary(KC* c) {
    KTok* tok = K_TOK(c);
    KUnaryOp op;
    switch(tok->kind) {
        case KT_MINUS: op = KU_NEG; break;
        case KT_PLUS: op = KU_POS; break;
        case KT_TILDE: op = KU_INVERT; break;
        default: return k_parse_power(c);
    }
    c->pos++;
    k_enter(c);
    KNode* value = k_parse_unary(c);
    k_leave(c);
    KNode* n = k_node(c, KE_UNARY, tok);
    n->op = (uint8_t)op;
    n->a = value;
    return n;
}

// Levels: 0 or, 1 and, 2 not, 3 comparison, 4 |, 5 ^, 6 &, 7 shift, 8 sum, 9 product, 10 unary
static int k_binary_level(KT kind) {
    switch(kind) {
        case KT_VBAR: return 4;
        case KT_CARET: return 5;
        case KT_AMPER: return 6;
        case KT_LSHIFT:
        case KT_RSHIFT: return 7;
        case KT_PLUS:
        case KT_MINUS: return 8;
        case KT_STAR:
        case KT_SLASH:
        case KT_DSLASH:
        case KT_PERCENT:
        case KT_AT: return 9;
        default: return -1;
    }
}

static bool k_comparison(KC* c, KCmp* out) {
    switch(K_KIND(c)) {
        case KT_LT: *out = KC_LT; break;
        case KT_LE: *out = KC_LE; break;
        case KT_EQ: *out = KC_EQ; break;
        case KT_NE: *out = KC_NE; break;
        case KT_GT: *out = KC_GT; break;
        case KT_GE: *out = KC_GE; break;
        case KT_in: *out = KC_IN; break;
        case KT_not:
            if(K_PEEK(c) != KT_in) return false;
            c->pos++;
            *out = KC_NOT_IN;
            break;
        case KT_is:
            if(K_PEEK(c) == KT_not) {
                c->pos++;
                *out = KC_IS_NOT;
            } else {
                *out = KC_IS;
            }
            break;
        default: return false;
    }
    c->pos++;
    return true;
}

static KNode* k_parse_boolop(KC* c, int level) {
    KT op = level == 0 ? KT_or : KT_and;
    KNode* first = k_parse_binary(c, level + 1);
    if(K_KIND(c) != op) return first;
    KNode* n = k_node_from(c, KE_BOOLOP, first);
    n->op = (uint8_t)op;
    k_append(c, &n->l, first);
    while(k_accept(c, op))
        k_append(c, &n->l, k_parse_binary(c, level + 1));
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static KNode* k_parse_binary(KC* c, int min_level) {
    if(min_level < 2) return k_parse_boolop(c, min_level);
    if(min_level == 2) {
        KTok* tok = K_TOK(c);
        if(tok->kind != KT_not) return k_parse_binary(c, 3);
        c->pos++;
        k_enter(c);
        KNode* value = k_parse_binary(c, 2);
        k_leave(c);
        KNode* n = k_node(c, KE_UNARY, tok);
        n->op = KU_NOT;
        n->a = value;
        return n;
    }
    if(min_level == 3) {
        KNode* left = k_parse_binary(c, 4);
        KCmp op;
        if(!k_comparison(c, &op)) return left;
        KNode* n = k_node_from(c, KE_COMPARE, left);
        n->a = left;
        KText ops = {0};
        do {
            k_text_char(c, &ops, (char)op);
            k_append(c, &n->l, k_parse_binary(c, 4));
        } while(k_comparison(c, &op));
        n->str = ops.v;
        n->e = c->toks[c->pos - 1].e;
        return n;
    }
    KNode* left = k_parse_unary(c);
    while(true) {
        KT kind = K_KIND(c);
        int level = k_binary_level(kind);
        if(level < min_level) return left;
        c->pos++;
        KNode* right = k_parse_binary(c, level + 1);
        KNode* n = k_node_from(c, KE_BINOP, left);
        n->op = (uint8_t)kind;
        n->a = left;
        n->b = right;
        left = n;
    }
}

/************ expressions ************/

// The parameters of a function up to `end`, which is `)` or, for a lambda, `:`.
static KParams* k_parse_params(KC* c, KT end) {
    KParams* p = k_alloc(c, sizeof(KParams));
    p->kwonly = -1;
    bool lambda = end == KT_COLON;
    bool default_seen = false;
    bool slash = false;
    KTok* bare_star = NULL;
    while(K_KIND(c) != end) {
        KTok* tok = K_TOK(c);
        if(p->dstar.name) {
            k_syntax_error(c, K_AT(tok), "arguments cannot follow var-keyword argument");
        }
        KParam param = {.line = tok->line, .s = tok->s};
        if(tok->kind == KT_SLASH) {
            c->pos++;
            if(slash) k_syntax_error(c, K_AT(tok), "/ may appear only once");
            if(p->kwonly >= 0) k_syntax_error(c, K_AT(tok), "/ must be ahead of *");
            if(p->n == 0) k_syntax_error(c, K_AT(tok), "at least one argument must precede /");
            slash = true;
            p->posonly = p->n;
        } else if(tok->kind == KT_STAR || tok->kind == KT_DSTAR) {
            bool dstar = tok->kind == KT_DSTAR;
            c->pos++;
            if(!dstar && p->kwonly >= 0) {
                k_syntax_error(c, K_AT(tok), "* argument may appear only once");
            }
            if(K_KIND(c) == KT_NAME) {
                KTok* name = K_TOK(c);
                param.name = k_tok_name(name);
                c->pos++;
                if(!lambda && k_accept(c, KT_COLON)) {
                    param.annotation = !dstar && K_KIND(c) == KT_STAR ? k_parse_star_named(c)
                                                                      : k_parse_expression(c);
                }
                param.s = name->s;
                param.e = K_TOK(c)[-1].e;
                if(K_KIND(c) == KT_EQUAL) {
                    k_syntax_error(c, K_AT(K_TOK(c)),
                                   dstar ? "var-keyword argument cannot have default value"
                                         : "var-positional argument cannot have default value");
                }
                if(dstar) p->dstar = param;
                else p->star = param;
            } else if(dstar) {
                k_invalid_syntax(c);
            } else {
                bare_star = tok;
                if(K_KIND(c) != KT_COMMA) {
                    if(K_KIND(c) != end) k_invalid_syntax(c);
                    k_syntax_error(c, K_AT(lambda ? K_TOK(c) : tok), "named arguments must follow bare *");
                }
            }
            if(!dstar) p->kwonly = p->n;
        } else {
            if(tok->kind != KT_NAME) k_invalid_syntax(c);
            c->pos++;
            param.name = k_tok_name(tok);
            if(!lambda && k_accept(c, KT_COLON)) param.annotation = k_parse_expression(c);
            param.e = K_TOK(c)[-1].e;
            if(k_accept(c, KT_EQUAL)) {
                if(K_KIND(c) == KT_COMMA || K_KIND(c) == end) {
                    k_syntax_error(c, K_AT(K_TOK(c) - 1), "expected default value expression");
                }
                param.value = k_parse_expression(c);
                if(p->kwonly < 0) default_seen = true;
            } else if(default_seen && p->kwonly < 0) {
                k_syntax_error(c, K_AT(tok),
                               "parameter without a default follows parameter with a default");
            }
            K_PUSH(c, p->v, p->n, p->capacity, param);
        }
        if(!k_accept(c, KT_COMMA)) break;
    }
    if(bare_star && p->kwonly == p->n) {
        k_syntax_error(c, K_AT(bare_star), "named arguments must follow bare *");
    }
    if(K_KIND(c) != end) {
        k_invalid_syntax(c);
    }
    return p;
}

static KNode* k_parse_expression(KC* c) {
    KTok* start = K_TOK(c);
    k_enter(c);
    KNode* n;
    if(start->kind == KT_lambda) {
        c->pos++;
        KParams* params = k_parse_params(c, KT_COLON);
        c->pos++;
        KNode* body = k_parse_expression(c);
        n = k_node(c, KE_LAMBDA, start);
        n->args = params;
        n->a = body;
    } else {
        n = k_parse_binary(c, 0);
        if(K_KIND(c) == KT_if) {
            c->pos++;
            KNode* condition = k_parse_binary(c, 0);
            if(K_KIND(c) != KT_else) {
                if(K_KIND(c) == KT_ERROR || K_KIND(c) == KT_COLON) k_invalid_syntax(c);
                k_syntax_error(c, K_SPAN(n, condition), "expected 'else' after 'if' expression");
            }
            c->pos++;
            KNode* other = k_parse_expression(c);
            KNode* value = n;
            n = k_node_from(c, KE_IFEXP, value);
            n->a = condition;
            n->b = value;
            n->c = other;
        }
    }
    k_leave(c);
    return n;
}

static KNode* k_parse_named_expression(KC* c) {
    KNode* n = k_parse_expression(c);
    if(K_KIND(c) == KT_WALRUS) {
        if(n->kind != KE_NAME || n->parens) {
            if(n->kind == KE_NAME) k_invalid_syntax(c);
            k_syntax_error(c, K_AT(n), "cannot use assignment expressions with %s", k_describe(n));
        }
        c->pos++;
        KNode* value = k_parse_expression(c);
        KNode* named = k_node_from(c, KE_NAMED, n);
        named->a = n;
        named->b = value;
        return named;
    }
    return n;
}

static KNode* k_parse_condition(KC* c) {
    KNode* n = k_parse_named_expression(c);
    if(K_KIND(c) == KT_EQUAL) k_reject_assignment(c, n);
    return n;
}

static KNode* k_parse_star_expression(KC* c) {
    if(K_KIND(c) == KT_STAR) return k_parse_star_named(c);
    return k_parse_expression(c);
}

static bool k_ends_tuple(KT kind) {
    switch(kind) {
        case KT_NEWLINE:
        case KT_EOF:
        case KT_EQUAL:
        case KT_RPAR:
        case KT_RSQB:
        case KT_RBRACE:
        case KT_COLON:
        case KT_SEMI:
        case KT_in: return true;
        default: return kind >= KT_PLUSEQ && kind <= KT_ATEQ;
    }
}

// `a, *b, c`: one expression, or a tuple without parentheses
static KNode* k_parse_star_expressions(KC* c) {
    KNode* first = k_parse_star_expression(c);
    if(K_KIND(c) != KT_COMMA) return first;
    KNode* n = k_node_from(c, KE_TUPLE, first);
    k_append(c, &n->l, first);
    while(k_accept(c, KT_COMMA)) {
        if(k_ends_tuple(K_KIND(c))) break;
        k_append(c, &n->l, k_parse_star_expression(c));
    }
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static void k_reject_star(KC* c, const KNode* n) {
    if(n->kind == KE_STARRED) {
        k_late_error(c, K_AT(n), "can't use starred expression here");
    }
}

static KNode* k_parse_statement_yield(KC* c) {
    KTok* start = k_expect(c, KT_yield);
    if(k_accept(c, KT_from)) {
        KNode* value = k_parse_expression(c);
        KNode* n = k_node(c, KE_YIELDFROM, start);
        n->a = value;
        return n;
    }
    KNode* value = k_ends_tuple(K_KIND(c)) ? NULL : k_parse_star_expressions(c);
    if(value) k_reject_star(c, value);
    KNode* n = k_node(c, KE_YIELD, start);
    n->a = value;
    return n;
}

// The targets of `for`: expressions that stop before `in`
static KNode* k_parse_target(KC* c) {
    return K_KIND(c) == KT_STAR ? k_parse_star_named(c) : k_parse_binary(c, 4);
}

static KNode* k_parse_targets(KC* c) {
    KNode* first = k_parse_target(c);
    if(K_KIND(c) != KT_COMMA) return first;
    KNode* n = k_node_from(c, KE_TUPLE, first);
    k_append(c, &n->l, first);
    while(k_accept(c, KT_COMMA)) {
        if(K_KIND(c) == KT_in) break;
        k_append(c, &n->l, k_parse_target(c));
    }
    n->e = c->toks[c->pos - 1].e;
    return n;
}

/************ statements ************/

static void k_parse_statement(KC* c, KList* out);
static void k_parse_simple_statements(KC* c, KList* out);

static void k_parse_block(KC* c, KList* out, const char* what, int line) {
    if(!k_accept(c, KT_COLON)) {
        // after these words only a colon can follow
        KT before = (KT)K_TOK(c)[-1].kind;
        bool alone = before == KT_else || before == KT_try || before == KT_finally;
        if(K_KIND(c) == KT_NEWLINE || (alone && K_KIND(c) != KT_ERROR)) {
            k_syntax_error(c, K_AT(K_TOK(c)), "expected ':'");
        }
        k_invalid_syntax(c);
    }
    if(!k_accept(c, KT_NEWLINE)) {
        k_parse_simple_statements(c, out);
        return;
    }
    if(!k_accept(c, KT_INDENT)) {
        if(K_KIND(c) == KT_ERROR && !c->lex_error_unclosed) k_invalid_syntax(c);
        KTok* tok = K_TOK(c);
        bool at_end = tok->kind == KT_EOF || tok->kind == KT_DEDENT;
        if(at_end) tok = &c->toks[c->pos - 1];
        char* msg = k_alloc(c, 128);
        snprintf(msg, 128, "expected an indented block after %s on line %d", what, line);
        k_raise(c, ErrorKind_INDENTATION, tok->line, tok->s, at_end ? k_no_end : tok->e, true, msg);
    }
    k_enter(c);
    while(K_KIND(c) != KT_DEDENT && K_KIND(c) != KT_EOF)
        k_parse_statement(c, out);
    k_leave(c);
    k_accept(c, KT_DEDENT);
}

static KNode* k_parse_dotted_name(KC* c, KNode* n) {
    KTok* first = k_expect(c, KT_NAME);
    KText text = {0};
    k_text_add(c, &text, first->s, (int)(first->e - first->s));
    while(k_accept(c, KT_DOT)) {
        KTok* part = k_expect(c, KT_NAME);
        k_text_char(c, &text, '.');
        k_text_add(c, &text, part->s, (int)(part->e - part->s));
    }
    if(n == NULL) n = k_node(c, KE_ALIAS, first);
    n->str = text.v;
    n->len = text.n;
    return n;
}

static KNode* k_parse_import(KC* c) {
    KTok* start = k_expect(c, KT_import);
    KNode* n = k_node(c, KS_IMPORT, start);
    do {
        KNode* alias = k_parse_dotted_name(c, NULL);
        // `a` keeps the alias because `str` and `name` share their storage
        if(k_accept(c, KT_as)) {
            KTok* tok = k_expect(c, KT_NAME);
            alias->a = k_node(c, KE_NAME, tok);
            alias->a->name = k_tok_name(tok);
        }
        k_append(c, &n->l, alias);
    } while(k_accept(c, KT_COMMA));
    return n;
}

static void k_check_future(KC* c, const KNode* from) {
    static const char* const features[] = {
        "nested_scopes",    "generators",      "division",       "absolute_import",
        "with_statement",   "print_function",  "unicode_literals", "barry_as_FLUFL",
        "generator_stop",   "annotations",
    };
    for(int i = 0; i < from->l.n; i++) {
        const char* name = from->l.v[i]->str;
        bool known = false;
        for(int j = 0; j < (int)c11__count_array(features); j++)
            known = known || strcmp(name, features[j]) == 0;
        if(strcmp(name, "braces") == 0) k_late_error(c, K_AT(from->l.v[i]), "not a chance");
        if(!known) k_late_error(c, K_AT(from->l.v[i]), "future feature %s is not defined", name);
        if(strcmp(name, "annotations") == 0) c->future_annotations = true;
    }
}

static KNode* k_parse_from(KC* c) {
    KTok* start = k_expect(c, KT_from);
    KNode* n = k_node(c, KS_FROM, start);
    int dots = 0;
    while(true) {
        if(k_accept(c, KT_DOT)) dots++;
        else if(k_accept(c, KT_ELLIPSIS)) dots += 3;
        else break;
    }
    n->str = "";
    if(dots == 0 || K_KIND(c) == KT_NAME) k_parse_dotted_name(c, n);
    n->op = (uint8_t)c11__min(dots, 255);
    k_expect(c, KT_import);
    if(k_accept(c, KT_STAR)) {
        n->flag = true;
        k_append(c, &n->m, k_node(c, KE_ALIAS, K_TOK(c) - 1));
        return n;
    }
    bool parens = k_accept(c, KT_LPAR);
    while(true) {
        KTok* tok = k_expect(c, KT_NAME);
        KNode* alias = k_node(c, KE_ALIAS, tok);
        alias->str = k_strndup(c, tok->s, (size_t)(tok->e - tok->s));
        alias->len = (int)(tok->e - tok->s);
        if(k_accept(c, KT_as)) {
            tok = k_expect(c, KT_NAME);
            alias->a = k_node(c, KE_NAME, tok);
            alias->a->name = k_tok_name(tok);
        }
        k_append(c, &n->l, alias);
        if(!k_accept(c, KT_COMMA)) break;
        if(K_KIND(c) == KT_RPAR && parens) break;
        if(K_KIND(c) == KT_NEWLINE && !parens) {
            k_syntax_error(c, K_AT(K_TOK(c)),
                           "trailing comma not allowed without surrounding parentheses");
        }
    }
    if(parens) k_expect(c, KT_RPAR);
    n->e = K_TOK(c)[-1].e;
    if(dots == 0 && strcmp(n->str, "__future__") == 0) k_check_future(c, n);
    return n;
}

static KNode* k_parse_expression_statement(KC* c) {
    KTok* start = K_TOK(c);
    KNode* first = start->kind == KT_yield ? k_parse_statement_yield(c) : k_parse_star_expressions(c);
    KT kind = K_KIND(c);
    if(kind == KT_EQUAL) {
        KNode* n = k_node(c, KS_ASSIGN, start);
        KNode* value = first;
        while(k_accept(c, KT_EQUAL)) {
            if(value->kind == KE_YIELD || value->kind == KE_YIELDFROM) {
                k_syntax_error(c, K_AT(value), "assignment to yield expression not possible");
            }
            // CPython looks at the operand just before `=`
            const KNode* operand = value;
            while(operand->kind == KE_TUPLE && !operand->parens && operand->l.n) {
                operand = operand->l.v[operand->l.n - 1];
            }
            bool simple = k_is_operand(operand) && operand->kind != KE_TUPLE && operand->kind != KE_LIST &&
                          operand->kind != KE_GENEXP && operand->kind != KE_TRUE &&
                          operand->kind != KE_FALSE && operand->kind != KE_NONE &&
                          operand->kind != KE_NAME && operand->kind != KE_ATTR &&
                          operand->kind != KE_SUBSCR && operand->kind != KE_STARRED;
            KNode* next =
                K_KIND(c) == KT_yield ? k_parse_statement_yield(c) : k_parse_star_expressions(c);
            if(simple && n->l.n == 0 && K_KIND(c) != KT_EQUAL) {
                k_syntax_error(c, K_AT(operand),
                               "cannot assign to %s here. Maybe you meant '==' instead of '='?",
                               k_describe(operand));
            }
            k_check_target(c, value, "assign to");
            if(value->kind == KE_STARRED) {
                k_late_error(c, K_AT(value), "starred assignment target must be in a list or tuple");
            }
            k_append(c, &n->l, value);
            value = next;
        }
        k_reject_star(c, value);
        n->a = value;
        return n;
    }
    if(kind >= KT_PLUSEQ && kind <= KT_ATEQ) {
        if(first->kind != KE_NAME && first->kind != KE_ATTR && first->kind != KE_SUBSCR) {
            k_syntax_error(c, K_AT(first), "'%s' is an illegal expression for augmented assignment",
                           k_describe(first));
        }
        c->pos++;
        KNode* value =
            K_KIND(c) == KT_yield ? k_parse_statement_yield(c) : k_parse_star_expressions(c);
        k_reject_star(c, value);
        KNode* n = k_node(c, KS_AUGASSIGN, start);
        n->op = (uint8_t)(kind - KT_AUG_OFFSET);
        n->a = first;
        n->b = value;
        return n;
    }
    if(kind == KT_COLON) {
        if(first->kind == KE_TUPLE || first->kind == KE_LIST) {
            k_syntax_error(c, K_AT(first->kind == KE_TUPLE && !first->parens ? first->l.v[0] : first), "only single target (not %s) can be annotated",
                           k_describe(first));
        }
        if(first->kind != KE_NAME && first->kind != KE_ATTR && first->kind != KE_SUBSCR) {
            if(k_starts_expression(K_PEEK(c))) {
                k_syntax_error(c, K_AT(first), "illegal target for annotation");
            }
            k_invalid_syntax(c);
        }
        c->pos++;
        KNode* n = k_node(c, KS_ANNASSIGN, start);
        n->a = first;
        n->flag = first->kind == KE_NAME && !first->parens;
        n->b = k_parse_expression(c);
        if(k_accept(c, KT_EQUAL)) {
            n->c = K_KIND(c) == KT_yield ? k_parse_statement_yield(c) : k_parse_star_expressions(c);
            k_reject_star(c, n->c);
        }
        return n;
    }
    k_reject_star(c, first);
    if(first->kind == KE_NAME && !first->parens && k_starts_expression(kind) &&
       (k_tok_is(start, "print") || k_tok_is(start, "exec"))) {
        k_syntax_error(c, start->line, start->s, k_end_of_expression(c, k_parse_star_expressions),
                       "Missing parentheses in call to '%s'. Did you mean %s(...)?",
                       py_name2str(first->name), py_name2str(first->name));
    }
    KNode* n = k_node(c, KS_EXPR, start);
    n->a = first;
    return n;
}

static KNode* k_parse_simple_statement(KC* c) {
    KTok* start = K_TOK(c);
    KNode* n;
    switch(start->kind) {
        case KT_pass:
            c->pos++;
            return k_node(c, KS_PASS, start);
        case KT_break:
            c->pos++;
            return k_node(c, KS_BREAK, start);
        case KT_continue:
            c->pos++;
            return k_node(c, KS_CONTINUE, start);
        case KT_return:
            c->pos++;
            n = k_node(c, KS_RETURN, start);
            if(!k_ends_tuple(K_KIND(c))) {
                n->a = k_parse_star_expressions(c);
                k_reject_star(c, n->a);
                n->e = K_TOK(c)[-1].e;
            }
            return n;
        case KT_raise:
            c->pos++;
            n = k_node(c, KS_RAISE, start);
            if(!k_ends_tuple(K_KIND(c))) {
                n->a = k_parse_expression(c);
                if(k_accept(c, KT_from)) n->b = k_parse_expression(c);
            }
            return n;
        case KT_assert:
            c->pos++;
            n = k_node(c, KS_ASSERT, start);
            n->a = k_parse_expression(c);
            if(k_accept(c, KT_COMMA)) n->b = k_parse_expression(c);
            return n;
        case KT_del: {
            c->pos++;
            n = k_node(c, KS_DEL, start);
            if(k_ends_tuple(K_KIND(c))) k_invalid_syntax(c);
            KNode* targets = k_parse_star_expressions(c);
            k_check_target(c, targets, "delete");
            if(targets->kind == KE_TUPLE && !targets->parens) n->l = targets->l;
            else k_append(c, &n->l, targets);
            return n;
        }
        case KT_global:
        case KT_nonlocal:
            c->pos++;
            n = k_node(c, start->kind == KT_global ? KS_GLOBAL : KS_NONLOCAL, start);
            do {
                KTok* tok = k_expect(c, KT_NAME);
                KNode* name = k_node(c, KE_NAME, tok);
                name->name = k_tok_name(tok);
                k_append(c, &n->l, name);
            } while(k_accept(c, KT_COMMA));
            n->e = K_TOK(c)[-1].e;
            return n;
        case KT_import: return k_parse_import(c);
        case KT_from: return k_parse_from(c);
        default: return k_parse_expression_statement(c);
    }
}

static KTypeParams* k_parse_type_params(KC* c) {
    if(!k_accept(c, KT_LSQB)) return NULL;
    KTypeParams* p = k_alloc(c, sizeof(KTypeParams));
    if(K_KIND(c) == KT_RSQB) {
        k_syntax_error(c, K_AT(K_TOK(c)), "Type parameter list cannot be empty");
    }
    while(K_KIND(c) != KT_RSQB) {
        KTok* start = K_TOK(c);
        uint8_t op = k_accept(c, KT_DSTAR) ? '^' : k_accept(c, KT_STAR) ? '*' : 0;
        KTok* tok = k_expect(c, KT_NAME);
        KNode* n = k_node(c, KE_NAME, start);
        n->name = k_tok_name(tok);
        n->op = op;
        if(op == 0 && k_accept(c, KT_COLON)) n->a = k_parse_expression(c);
        k_append(c, &p->names, n);
        if(!k_accept(c, KT_COMMA)) break;
    }
    k_expect(c, KT_RSQB);
    return p;
}

static KNode* k_name_node(KC* c, const KNode* at, const char* name) {
    KNode* n = k_alloc(c, sizeof(KNode));
    *n = (KNode){.kind = KE_NAME, .line = at->line, .s = at->s, .e = at->e};
    n->name = py_name(name);
    return n;
}

static KNode* k_string_node(KC* c, const KNode* at, const char* text) {
    KNode* n = k_alloc(c, sizeof(KNode));
    *n = (KNode){.kind = KE_STR, .line = at->line, .s = at->s, .e = at->e};
    n->str = text;
    n->len = (int)strlen(text);
    return n;
}

static KNode* k_simple_node(KC* c, KKind kind, const KNode* at) {
    KNode* n = k_alloc(c, sizeof(KNode));
    *n = (KNode){.kind = (uint8_t)kind, .line = at->line, .s = at->s, .e = at->e};
    n->end_line = at->end_line;
    return n;
}

static KNode* k_typing_attr(KC* c, const KNode* at, const char* name) {
    // (__import__('typing')).name, without depending on what the program calls `typing`
    KNode* import = k_simple_node(c, KE_ALIAS, at);
    import->str = "typing";
    import->len = 6;
    KNode* attr = k_simple_node(c, KE_ATTR, at);
    attr->a = import;
    attr->name = py_name(name);
    return attr;
}

// `T = TypeVar('T', bound=...)` for each type parameter
static void k_bind_type_params(KC* c, KTypeParams* p, KList* body) {
    for(int i = 0; i < p->names.n; i++) {
        KNode* name = p->names.v[i];
        KNode* call = k_simple_node(c, KE_CALL, name);
        const char* factory = name->op == '*' ? "TypeVarTuple" : name->op ? "ParamSpec" : "TypeVar";
        call->a = k_typing_attr(c, name, factory);
        k_append(c, &call->l, k_string_node(c, name, py_name2str(name->name)));
        if(name->a) {
            bool constraints = name->a->kind == KE_TUPLE;
            if(constraints) {
                for(int j = 0; j < name->a->l.n; j++)
                    k_append(c, &call->l, name->a->l.v[j]);
            } else {
                KNode* bound = k_simple_node(c, KE_KEYWORD, name);
                bound->name = py_name("bound");
                bound->a = name->a;
                k_append(c, &call->m, bound);
            }
        }
        KNode* assign = k_simple_node(c, KS_ASSIGN, name);
        KNode* target = k_simple_node(c, KE_NAME, name);
        target->name = name->name;
        k_append(c, &assign->l, target);
        assign->a = call;
        k_append(c, body, assign);
    }
}

// PEP 695: the type parameters live in a function of their own around the definition.
// `def f[T](x: T): ...` becomes `f = (lambda-like function: T = TypeVar('T'); return <def f>)()`.
static KNode* k_wrap_type_params(KC* c, KTypeParams* p, KNode* value, const char* name) {
    KNode* def = k_simple_node(c, KS_DEF, value);
    char* text = k_alloc(c, strlen(name) + 32);
    sprintf(text, "<generic parameters of %s>", name);
    def->name = py_name(text);
    def->args = k_alloc(c, sizeof(KParams));
    def->args->kwonly = -1;
    k_bind_type_params(c, p, &def->l);
    KNode* result = k_simple_node(c, KS_RETURN, value);
    result->a = value;
    k_append(c, &def->l, result);
    KNode* function = k_simple_node(c, KE_DEFVALUE, value);
    def->flag = true;  // a value: it binds no name
    function->a = def;
    KNode* call = k_simple_node(c, KE_CALL, value);
    call->a = function;
    return call;
}

static KNode* k_parse_type_alias(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KTok* tok = k_expect(c, KT_NAME);
    KNode* name = k_node(c, KE_NAME, tok);
    name->name = k_tok_name(tok);
    KTypeParams* params = k_parse_type_params(c);
    k_expect(c, KT_EQUAL);
    KNode* value = k_parse_expression(c);
    // type X = value  ->  X = typing._type_alias('X', lambda: value, (T, ...))
    KNode* lambda = k_simple_node(c, KE_LAMBDA, value);
    lambda->args = k_alloc(c, sizeof(KParams));
    lambda->args->kwonly = -1;
    lambda->a = value;
    KNode* call = k_simple_node(c, KE_CALL, name);
    call->a = k_typing_attr(c, name, "_type_alias");
    k_append(c, &call->l, k_string_node(c, name, py_name2str(name->name)));
    k_append(c, &call->l, lambda);
    KNode* tuple = k_simple_node(c, KE_TUPLE, name);
    if(params) {
        for(int i = 0; i < params->names.n; i++)
            k_append(c, &tuple->l, k_name_node(c, name, py_name2str(params->names.v[i]->name)));
    }
    k_append(c, &call->l, tuple);
    KNode* n = k_node(c, KS_ASSIGN, start);
    k_append(c, &n->l, name);
    n->a = params ? k_wrap_type_params(c, params, call, py_name2str(name->name)) : call;
    return n;
}

static void k_parse_simple_statements(KC* c, KList* out) {
    while(true) {
        KTok* tok = K_TOK(c);
        KNode* n;
        if(k_tok_is(tok, "type") && K_PEEK(c) == KT_NAME &&
           (c->toks[c->pos + 2].kind == KT_EQUAL || c->toks[c->pos + 2].kind == KT_LSQB)) {
            n = k_parse_type_alias(c);
        } else {
            n = k_parse_simple_statement(c);
        }
        n->end_line = c->toks[c->pos - 1].line;
        k_append(c, out, n);
        if(k_accept(c, KT_SEMI)) {
            if(k_accept(c, KT_NEWLINE) || K_KIND(c) == KT_EOF) return;
            continue;
        }
        if(k_accept(c, KT_NEWLINE) || K_KIND(c) == KT_EOF) return;
        k_invalid_syntax(c);
    }
}

/************ patterns ************/

static KNode* k_parse_pattern(KC* c);

static KNode* k_parse_star_pattern(KC* c) {
    if(K_KIND(c) != KT_STAR) return k_parse_pattern(c);
    KTok* start = K_TOK(c);
    c->pos++;
    KTok* tok = k_expect(c, KT_NAME);
    KNode* n = k_node(c, KP_STAR, start);
    if(!k_tok_is(tok, "_")) n->name = k_tok_name(tok);
    return n;
}

static void k_check_stars(KC* c, const KNode* n) {
    int stars = 0;
    for(int i = 0; i < n->l.n; i++)
        stars += n->l.v[i]->kind == KP_STAR;
    if(stars > 1) k_late_error(c, K_SPAN(n, K_TOK(c) - 1), "multiple starred names in sequence pattern");
}

static KNode* k_value_pattern(KC* c, KNode* value) {
    KNode* n = k_node_from(c, KP_VALUE, value);
    n->a = value;
    return n;
}

static KNode* k_parse_mapping_pattern(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KP_MAPPING, start);
    while(K_KIND(c) != KT_RBRACE) {
        if(k_accept(c, KT_DSTAR)) {
            KTok* tok = k_expect(c, KT_NAME);
            if(k_tok_is(tok, "_")) k_invalid_syntax(c);
            n->name = k_tok_name(tok);
            k_accept(c, KT_COMMA);
            break;
        }
        KNode* key;
        if(K_KIND(c) == KT_NAME) {
            key = k_parse_atom(c);
            if(K_KIND(c) != KT_DOT) k_invalid_syntax(c);
            while(k_accept(c, KT_DOT)) {
                KTok* tok = k_expect(c, KT_NAME);
                KNode* attr = k_node_from(c, KE_ATTR, key);
                attr->a = key;
                attr->name = k_tok_name(tok);
                key = attr;
            }
        } else {
            key = k_parse_binary(c, 8);
        }
        k_expect(c, KT_COLON);
        k_append(c, &n->l, key);
        k_append(c, &n->m, k_parse_pattern(c));
        if(!k_accept(c, KT_COMMA)) break;
    }
    k_expect(c, KT_RBRACE);
    return n;
}

static KNode* k_parse_closed_pattern(KC* c) {
    KTok* start = K_TOK(c);
    KNode* n;
    switch(start->kind) {
        case KT_None:
        case KT_True:
        case KT_False: {
            KNode* value = k_parse_atom(c);
            n = k_node(c, KP_SINGLETON, start);
            n->a = value;
            return n;
        }
        case KT_INT:
        case KT_BIGINT:
        case KT_FLOAT:
        case KT_IMAG:
        case KT_MINUS: return k_value_pattern(c, k_parse_binary(c, 8));
        case KT_STRING:
        case KT_BYTES: return k_value_pattern(c, k_parse_strings(c));
        case KT_FSTRING:
            k_syntax_error(c, K_AT(start),
                           "patterns may only match literals and attribute lookups");
        case KT_LBRACE: return k_parse_mapping_pattern(c);
        case KT_LSQB:
        case KT_LPAR: {
            bool list = start->kind == KT_LSQB;
            KT close = list ? KT_RSQB : KT_RPAR;
            c->pos++;
            n = k_node(c, KP_SEQUENCE, start);
            bool comma = false;
            while(K_KIND(c) != close) {
                k_append(c, &n->l, k_parse_star_pattern(c));
                if(!k_accept(c, KT_COMMA)) break;
                comma = true;
            }
            k_expect(c, close);
            if(!list && !comma && n->l.n == 1 && n->l.v[0]->kind != KP_STAR) return n->l.v[0];
            k_check_stars(c, n);
            return n;
        }
        case KT_NAME: break;
        default: k_invalid_syntax(c);
    }
    KNode* value = k_parse_atom(c);
    bool dotted = false;
    while(k_accept(c, KT_DOT)) {
        KTok* tok = k_expect(c, KT_NAME);
        KNode* attr = k_node_from(c, KE_ATTR, value);
        attr->a = value;
        attr->name = k_tok_name(tok);
        value = attr;
        dotted = true;
    }
    if(k_accept(c, KT_LPAR)) {
        n = k_node(c, KP_CLASS, start);
        n->a = value;
        while(K_KIND(c) != KT_RPAR) {
            KTok* tok = K_TOK(c);
            if(tok->kind == KT_NAME && K_PEEK(c) == KT_EQUAL) {
                c->pos += 2;
                KNode* keyword = k_node(c, KE_KEYWORD, tok);
                keyword->name = k_tok_name(tok);
                keyword->a = k_parse_pattern(c);
                for(int i = 0; i < n->m.n; i++) {
                    if(n->m.v[i]->name == keyword->name) {
                        k_late_error(c, K_AT(keyword->a), "attribute name repeated in class pattern: %s",
                                     py_name2str(keyword->name));
                    }
                }
                k_append(c, &n->m, keyword);
            } else {
                KNode* pattern = k_parse_pattern(c);
                if(n->m.n) {
                    k_syntax_error(c, K_AT(tok), "positional patterns follow keyword patterns");
                }
                k_append(c, &n->l, pattern);
            }
            if(!k_accept(c, KT_COMMA)) break;
        }
        k_expect(c, KT_RPAR);
        return n;
    }
    if(dotted) return k_value_pattern(c, value);
    n = k_node(c, KP_CAPTURE, start);
    if(!k_tok_is(start, "_")) n->name = value->name;
    return n;
}

static KNode* k_parse_pattern(KC* c) {
    KTok* start = K_TOK(c);
    k_enter(c);
    KNode* n = k_parse_closed_pattern(c);
    if(K_KIND(c) == KT_VBAR) {
        KNode* first = n;
        n = k_node(c, KP_OR, start);
        k_append(c, &n->l, first);
        while(k_accept(c, KT_VBAR))
            k_append(c, &n->l, k_parse_closed_pattern(c));
    }
    if(k_accept(c, KT_as)) {
        KTok* tok = k_expect(c, KT_NAME);
        if(k_tok_is(tok, "_")) {
            k_syntax_error(c, K_AT(tok), "cannot use '_' as a target");
        }
        KNode* as = k_node(c, KP_AS, start);
        as->a = n;
        as->name = k_tok_name(tok);
        n = as;
    }
    k_leave(c);
    return n;
}

// The top of a case: `case a, *b:` is a sequence without brackets.
static KNode* k_parse_case_pattern(KC* c) {
    KTok* start = K_TOK(c);
    KNode* first = k_parse_star_pattern(c);
    if(K_KIND(c) != KT_COMMA) {
        if(first->kind == KP_STAR) k_invalid_syntax(c);
        return first;
    }
    KNode* n = k_node(c, KP_SEQUENCE, start);
    k_append(c, &n->l, first);
    while(k_accept(c, KT_COMMA)) {
        if(K_KIND(c) == KT_COLON || K_KIND(c) == KT_if) break;
        k_append(c, &n->l, k_parse_star_pattern(c));
    }
    k_check_stars(c, n);
    return n;
}

static bool k_irrefutable(const KNode* p) {
    if(p->kind == KP_CAPTURE) return true;
    if(p->kind == KP_AS) return k_irrefutable(p->a);
    if(p->kind == KP_OR) return k_irrefutable(p->l.v[p->l.n - 1]);
    return false;
}

static const char* k_capture_name(const KNode* p) {
    while(p->kind == KP_AS)
        p = p->a;
    return p->name ? py_name2str(p->name) : NULL;
}

static void k_check_unreachable(KC* c, const KNode* p) {
    const char* name = k_capture_name(p);
    if(name == NULL) k_late_error(c, K_AT(p), "wildcard makes remaining patterns unreachable");
    k_late_error(c, K_AT(p), "name capture '%s' makes remaining patterns unreachable", name);
}

// `match` is a keyword only when a block of `case` follows its subject.
static bool k_is_match_statement(KC* c) {
    if(!k_tok_is(K_TOK(c), "match")) return false;
    int depth = 0;
    for(const KTok* tok = K_TOK(c) + 1; tok->kind != KT_EOF && tok->kind != KT_ERROR; tok++) {
        if(tok->kind == KT_LPAR || tok->kind == KT_LSQB || tok->kind == KT_LBRACE) depth++;
        if(tok->kind == KT_RPAR || tok->kind == KT_RSQB || tok->kind == KT_RBRACE) depth--;
        if(tok->kind == KT_NEWLINE) return false;
        if(depth == 0 && tok->kind == KT_COLON && tok[1].kind == KT_NEWLINE) {
            return tok != K_TOK(c) + 1 && tok[2].kind == KT_INDENT && k_tok_is(&tok[3], "case");
        }
    }
    return false;
}

// The value after `match`: one expression, or a tuple without parentheses
static KNode* k_parse_subject(KC* c) {
    KNode* first = k_parse_star_named(c);
    if(K_KIND(c) != KT_COMMA) {
        if(first->kind == KE_STARRED) k_invalid_syntax(c);
        return first;
    }
    KNode* n = k_node_from(c, KE_TUPLE, first);
    k_append(c, &n->l, first);
    while(k_accept(c, KT_COMMA)) {
        if(K_KIND(c) == KT_COLON) break;
        k_append(c, &n->l, k_parse_star_named(c));
    }
    n->e = c->toks[c->pos - 1].e;
    return n;
}

static KNode* k_parse_match(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KS_MATCH, start);
    n->a = k_parse_subject(c);
    k_expect(c, KT_COLON);
    k_expect(c, KT_NEWLINE);
    k_expect(c, KT_INDENT);
    k_enter(c);
    while(K_KIND(c) != KT_DEDENT && K_KIND(c) != KT_EOF) {
        KTok* tok = K_TOK(c);
        if(!k_tok_is(tok, "case")) k_invalid_syntax(c);
        c->pos++;
        KNode* branch = k_node(c, KS_CASE, tok);
        if(n->l.n) {
            KNode* previous = n->l.v[n->l.n - 1];
            if(previous->b == NULL && k_irrefutable(previous->a)) k_check_unreachable(c, previous->a);
        }
        branch->a = k_parse_case_pattern(c);
        if(k_accept(c, KT_if)) branch->b = k_parse_named_expression(c);
        k_parse_block(c, &branch->l, "'case' statement", tok->line);
        k_append(c, &n->l, branch);
    }
    k_leave(c);
    k_accept(c, KT_DEDENT);
    return n;
}

/************ compound statements ************/

static KNode* k_parse_if(KC* c) {
    KTok* start = K_TOK(c);
    const char* what = start->kind == KT_if ? "'if' statement" : "'elif' statement";
    c->pos++;
    KNode* n = k_node(c, KS_IF, start);
    n->a = k_parse_condition(c);
    k_parse_block(c, &n->l, what, start->line);
    if(K_KIND(c) == KT_elif) {
        k_enter(c);
        k_append(c, &n->m, k_parse_if(c));
        k_leave(c);
    } else if(K_KIND(c) == KT_else) {
        int line = K_TOK(c)->line;
        c->pos++;
        k_parse_block(c, &n->m, "'else' statement", line);
    }
    return n;
}

static void k_parse_loop_else(KC* c, KNode* n) {
    if(K_KIND(c) != KT_else) return;
    int line = K_TOK(c)->line;
    c->pos++;
    k_parse_block(c, &n->m, "'else' statement", line);
}

static KNode* k_parse_for(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KS_FOR, start);
    n->a = k_parse_targets(c);
    k_check_target(c, n->a, "assign to");
    if(n->a->kind == KE_STARRED) {
        k_syntax_error(c, K_AT(start), "starred assignment target must be in a list or tuple");
    }
    k_expect(c, KT_in);
    n->b = k_parse_star_expressions(c);
    k_reject_star(c, n->b);
    k_parse_block(c, &n->l, "'for' statement", start->line);
    k_parse_loop_else(c, n);
    return n;
}

// The rest of `except A, B:`
static KNode* k_parse_more_types(KC* c) {
    KNode* n = NULL;
    while(k_accept(c, KT_COMMA))
        n = k_parse_expression(c);
    if(k_accept(c, KT_as)) k_expect(c, KT_NAME);
    return n;
}

// The end of the block before the current token
static const char* k_block_end(const KC* c) {
    int last = c->pos - 1;
    while(last > 0 && (c->toks[last].kind == KT_DEDENT || c->toks[last].kind == KT_NEWLINE))
        last--;
    return c->toks[last].e;
}

static KNode* k_parse_try(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KS_TRY, start);
    n->extra = k_alloc(c, sizeof(KTryExtra));
    k_parse_block(c, &n->l, "'try' statement", start->line);
    while(K_KIND(c) == KT_except) {
        KTok* tok = K_TOK(c);
        c->pos++;
        if(K_KIND(c) == KT_STAR) {
            k_syntax_error(c, K_AT(tok), "'except*' is not supported by Kipferl yet");
        }
        if(n->m.n && n->m.v[n->m.n - 1]->a == NULL) {
            k_late_error(c, K_AT(n->m.v[n->m.n - 1]), "default 'except:' must be last");
        }
        KNode* handler = k_node(c, KS_HANDLER, tok);
        if(K_KIND(c) != KT_COLON && K_KIND(c) != KT_NEWLINE) {
            handler->a = k_parse_expression(c);
            if(K_KIND(c) == KT_COMMA) {
                k_syntax_error(c, handler->a->line, handler->a->s,
                               k_end_of_expression(c, k_parse_more_types),
                               "multiple exception types must be parenthesized");
            }
            if(k_accept(c, KT_as)) handler->name = k_tok_name(k_expect(c, KT_NAME));
        }
        k_parse_block(c, &handler->l, "'except' statement", tok->line);
        handler->e = k_block_end(c);
        k_append(c, &n->m, handler);
    }
    if(n->m.n && K_KIND(c) == KT_else) {
        int line = K_TOK(c)->line;
        c->pos++;
        k_parse_block(c, &n->extra->orelse, "'else' statement", line);
    }
    if(K_KIND(c) == KT_finally) {
        int line = K_TOK(c)->line;
        c->pos++;
        n->extra->has_final = true;
        k_parse_block(c, &n->extra->final, "'finally' statement", line);
    }
    if(!n->m.n && !n->extra->has_final) {
        if(K_KIND(c) == KT_ERROR) k_invalid_syntax(c);
        KTok* tok = K_TOK(c);
        bool at_end = tok->kind == KT_EOF || tok->kind == KT_DEDENT;
        k_syntax_error(c, tok->line, tok->s, at_end ? k_no_end : tok->e,
                       "expected 'except' or 'finally' block");
    }
    return n;
}

static void k_parse_with_item(KC* c, KNode* n) {
    KNode* value = k_parse_expression(c);
    KNode* item = k_node_from(c, KE_WITHITEM, value);
    item->a = value;
    if(k_accept(c, KT_as)) {
        item->b = k_parse_target(c);
        k_check_target(c, item->b, "assign to");
    }
    k_append(c, &n->l, item);
}

// `with (a as b, c):` needs the parentheses to end right before the colon
static bool k_with_parentheses(KC* c) {
    if(K_KIND(c) != KT_LPAR) return false;
    int depth = 0;
    bool as = false;
    bool comma = false;
    for(const KTok* tok = K_TOK(c); tok->kind != KT_EOF && tok->kind != KT_ERROR; tok++) {
        if(tok->kind == KT_LPAR || tok->kind == KT_LSQB || tok->kind == KT_LBRACE) depth++;
        if(tok->kind == KT_RPAR || tok->kind == KT_RSQB || tok->kind == KT_RBRACE) depth--;
        if(depth == 1 && tok->kind == KT_as) as = true;
        if(depth == 1 && tok->kind == KT_COMMA) comma = true;
        if(depth == 1 && (tok->kind == KT_for || tok->kind == KT_yield)) return false;
        if(depth == 0) return tok[1].kind == KT_COLON && (as || comma);
    }
    return false;
}

static KNode* k_parse_with(KC* c) {
    KTok* start = K_TOK(c);
    c->pos++;
    KNode* n = k_node(c, KS_WITH, start);
    if(k_with_parentheses(c)) {
        c->pos++;
        while(K_KIND(c) != KT_RPAR) {
            k_parse_with_item(c, n);
            if(!k_accept(c, KT_COMMA)) break;
        }
        k_expect(c, KT_RPAR);
    } else {
        do {
            k_parse_with_item(c, n);
        } while(k_accept(c, KT_COMMA));
    }
    k_parse_block(c, &n->m, "'with' statement", start->line);
    return n;
}

static KNode* k_parse_def(KC* c, KTok* start) {
    int line = K_TOK(c)->line;
    c->pos++;
    KTok* tok = k_expect(c, KT_NAME);
    KTypeParams* params = k_parse_type_params(c);
    if(K_KIND(c) != KT_LPAR) {
        if(K_KIND(c) == KT_ERROR) k_invalid_syntax(c);
        k_syntax_error(c, K_AT(K_TOK(c)), "expected '('");
    }
    c->pos++;
    KNode* n = k_node(c, KS_DEF, start);
    n->line = line;
    n->name = k_tok_name(tok);
    n->args = k_parse_params(c, KT_RPAR);
    c->pos++;
    if(k_accept(c, KT_ARROW)) n->b = k_parse_expression(c);
    if(K_KIND(c) != KT_COLON && K_KIND(c) != KT_ERROR) {
        k_syntax_error(c, K_AT(K_TOK(c)), "expected ':'");
    }
    n->typarams = params;
    k_parse_block(c, &n->l, "function definition", line);
    return n;
}

static KNode* k_parse_class(KC* c, KTok* start) {
    int line = K_TOK(c)->line;
    c->pos++;
    KTok* tok = k_expect(c, KT_NAME);
    KTypeParams* params = k_parse_type_params(c);
    KNode* n = k_node(c, KS_CLASS, start);
    n->line = line;
    n->name = k_tok_name(tok);
    if(k_accept(c, KT_LPAR)) {
        n->a = k_node(c, KE_CALL, tok);
        k_parse_arguments(c, n->a, true);
    }
    n->typarams = params;
    if(params) {
        // the class derives from Generic[T, ...]
        if(n->a == NULL) n->a = k_node(c, KE_CALL, tok);
        KNode* sub = k_simple_node(c, KE_SUBSCR, n);
        sub->a = k_typing_attr(c, n, "Generic");
        KNode* tuple = k_simple_node(c, KE_TUPLE, n);
        for(int i = 0; i < params->names.n; i++)
            k_append(c, &tuple->l, k_name_node(c, n, py_name2str(params->names.v[i]->name)));
        sub->b = tuple;
        k_append(c, &n->a->l, sub);
    }
    k_parse_block(c, &n->l, "class definition", line);
    return n;
}

static void k_finish_definition(KC* c, KList* out, KNode* n, KList* decorators) {
    // the block ends before the tokens that close it
    int last = c->pos - 1;
    while(last > 0 && (c->toks[last].kind == KT_DEDENT || c->toks[last].kind == KT_NEWLINE))
        last--;
    n->end_line = c->toks[last].line;
    KTypeParams* params = n->typarams;
    n->typarams = NULL;
    if(params == NULL) {
        n->m = *decorators;
        k_append(c, out, n);
        return;
    }
    KNode* inner = k_simple_node(c, KE_DEFVALUE, n);
    inner->a = n;
    n->flag = true;
    KNode* value = k_wrap_type_params(c, params, inner, py_name2str(n->name));
    for(int i = decorators->n - 1; i >= 0; i--) {
        KNode* call = k_simple_node(c, KE_CALL, decorators->v[i]);
        call->a = decorators->v[i];
        k_append(c, &call->l, value);
        value = call;
    }
    KNode* assign = k_simple_node(c, KS_ASSIGN, n);
    KNode* target = k_simple_node(c, KE_NAME, n);
    target->name = n->name;
    k_append(c, &assign->l, target);
    assign->a = value;
    k_append(c, out, assign);
}

static void k_parse_definition(KC* c, KList* out) {
    KTok* start = K_TOK(c);
    KList decorators = {0};
    while(k_accept(c, KT_AT)) {
        k_append(c, &decorators, k_parse_named_expression(c));
        k_expect(c, KT_NEWLINE);
    }
    KNode* n;
    if(K_KIND(c) == KT_def) n = k_parse_def(c, start);
    else if(K_KIND(c) == KT_class) n = k_parse_class(c, start);
    else if(K_KIND(c) == KT_async) {
        k_syntax_error(c, K_AT(K_TOK(c)), "'async def' is not supported by Kipferl yet");
    } else k_invalid_syntax(c);
    k_finish_definition(c, out, n, &decorators);
}

static void k_parse_statement(KC* c, KList* out) {
    KTok* start = K_TOK(c);
    KNode* n;
    switch(start->kind) {
        case KT_NEWLINE: c->pos++; return;
        case KT_if: n = k_parse_if(c); break;
        case KT_for: n = k_parse_for(c); break;
        case KT_while:
            c->pos++;
            n = k_node(c, KS_WHILE, start);
            n->a = k_parse_condition(c);
            k_parse_block(c, &n->l, "'while' statement", start->line);
            k_parse_loop_else(c, n);
            break;
        case KT_try: n = k_parse_try(c); break;
        case KT_with: n = k_parse_with(c); break;
        case KT_AT:
        case KT_def:
        case KT_class: k_parse_definition(c, out); return;
        case KT_async: {
            KT next = K_PEEK(c);
            const char* what = next == KT_for ? "async for" : next == KT_with ? "async with" : "async def";
            k_syntax_error(c, K_AT(start), "'%s' is not supported by Kipferl yet", what);
        }
        default:
            if(k_is_match_statement(c)) {
                n = k_parse_match(c);
                break;
            }
            k_parse_simple_statements(c, out);
            return;
    }
    n->end_line = c->toks[c->pos - 1].line;
    k_append(c, out, n);
}

// `from __future__` must come first: only the docstring and other future imports may precede it.
static void k_check_future_position(KC* c, const KList* body) {
    bool allowed = true;
    for(int i = 0; i < body->n; i++) {
        const KNode* n = body->v[i];
        if(n->kind == KS_FROM && n->op == 0 && strcmp(n->str, "__future__") == 0) {
            if(!allowed) {
                k_late_error(c, K_AT(n),
                             "from __future__ imports must occur at the beginning of the file");
            }
        } else if(!(i == 0 && n->kind == KS_EXPR && n->a->kind == KE_STR)) {
            allowed = false;
        }
    }
}

// The whole source: a list of statements, or one expression for eval().
static void k_parse_file(KC* c, KList* out) {
    if(c->src->mode == EVAL_MODE) {
        while(k_accept(c, KT_NEWLINE)) {}
        k_accept(c, KT_INDENT);
        KNode* n = k_parse_star_expressions(c);
        k_reject_star(c, n);
        while(k_accept(c, KT_NEWLINE) || k_accept(c, KT_DEDENT)) {}
        if(K_KIND(c) != KT_EOF) k_invalid_syntax(c);
        k_append(c, out, n);
        return;
    }
    while(K_KIND(c) != KT_EOF)
        k_parse_statement(c, out);
    k_check_future_position(c, out);
}
