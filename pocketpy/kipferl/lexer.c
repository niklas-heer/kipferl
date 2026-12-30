// Kipferl's Python lexer. Included by compiler.c; see README.md in this directory.
//
// The whole source becomes one token array. String tokens keep their raw text, because the parser
// joins adjacent literals and parses the fields of f-strings. A lexical error becomes a KT_ERROR
// token, so that a syntax error earlier in the file is reported first, as CPython does.

#include <errno.h>
#include <limits.h>
#include <math.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define K_MAX_INDENTS 100
#define K_MAX_BRACKETS 200
#define K_MAX_DEPTH 1000

/************ memory that lives as long as one compilation ************/

typedef struct KArenaBlock {
    struct KArenaBlock* next;
    size_t used;
    size_t capacity;
    max_align_t data[];
} KArenaBlock;

typedef struct KTok KTok;

typedef struct KC {
    SourceData_ src;
    KArenaBlock* arena;
    jmp_buf on_error;
    Error* error;
    int depth;  // nesting of expressions and statements, to bound the C stack
    // the first lexical error and its place in the source
    int lex_error_line;
    const char* lex_error_from;
    const char* lex_error_to;
    ErrorKind lex_error_kind;
    const char* lex_error;
    bool lex_error_unclosed;
    bool lex_error_newline;
    // parser
    KTok* toks;
    int pos;
    int in_fstring;
    bool future_annotations;
    const KTok* literal;  // the string whose escapes are decoded
    bool is_parsed;  // the errors of the later steps have no source line in exec()
} KC;

// The place of a token or node, and of a line alone, for the error functions
#define K_AT(x) (x)->line, (x)->s, (x)->e
#define K_LINE(line) (line), NULL, NULL
// From the start of one token or node to the end of another one
#define K_SPAN(x, y) (x)->line, (x)->s, (y)->e

// In place of the end of an error: CPython shows -1 where its tokenizer stopped. NULL shows 0.
static const char k_no_end[1];

static void* k_alloc(KC* c, size_t size) {
    size = (size + sizeof(max_align_t) - 1) / sizeof(max_align_t) * sizeof(max_align_t);
    if(c->arena == NULL || c->arena->capacity - c->arena->used < size) {
        size_t capacity = size > 32 * 1024 ? size : 32 * 1024;
        KArenaBlock* block = PK_MALLOC(sizeof(KArenaBlock) + capacity);
        block->next = c->arena;
        block->used = 0;
        block->capacity = capacity;
        c->arena = block;
    }
    void* p = (char*)c->arena->data + c->arena->used;
    c->arena->used += size;
    memset(p, 0, size);
    return p;
}

static void k_free_all(KC* c) {
    while(c->arena) {
        KArenaBlock* next = c->arena->next;
        PK_FREE(c->arena);
        c->arena = next;
    }
}

static char* k_strndup(KC* c, const char* s, size_t n) {
    char* p = k_alloc(c, n + 1);
    memcpy(p, s, n);
    return p;
}

static char* k_vformat(KC* c, const char* fmt, va_list args) {
    char buffer[512];
    vsnprintf(buffer, sizeof(buffer), fmt, args);
    return k_strndup(c, buffer, strlen(buffer));
}

/************ errors ************/

_Noreturn static void k_raise(KC* c, ErrorKind kind, int line, const char* from, const char* to,
                              bool newline, const char* msg) {
    Error* err = PK_MALLOC(sizeof(Error));
    err->src = c->src;
    PK_INCREF(c->src);
    err->lineno = line;
    err->kind = kind;
    err->from = from;
    err->to = to;
    err->newline = newline;
    err->is_parsed = c->is_parsed;
    snprintf(err->msg, sizeof(err->msg), "%s", msg);
    c->error = err;
    longjmp(c->on_error, 1);
}

static bool k_is_last_line(const KC* c, int line);

_Noreturn static void k_error(KC* c, int line, const char* from, const char* to,
                              const char* fmt, ...) {
    va_list args;
    va_start(args, fmt);
    char* msg = k_vformat(c, fmt, args);
    va_end(args);
    k_raise(c, ErrorKind_SYNTAX, line, from, to, k_is_last_line(c, line), msg);
}

/************ growing arrays ************/

#define K_PUSH(c, array, count, capacity, value)                                                   \
    do {                                                                                           \
        if((count) == (capacity)) {                                                                \
            int grown_ = (capacity) ? (capacity) * 2 : 4;                                          \
            void* moved_ = k_alloc((c), sizeof(*(array)) * (size_t)grown_);                        \
            if(count) memcpy(moved_, (array), sizeof(*(array)) * (size_t)(count));                 \
            (array) = moved_;                                                                      \
            (capacity) = grown_;                                                                   \
        }                                                                                          \
        (array)[(count)++] = (value);                                                              \
    } while(0)

/************ tokens ************/

typedef enum KT {
    KT_EOF,
    KT_ERROR,
    KT_NEWLINE,
    KT_INDENT,
    KT_DEDENT,
    KT_NAME,
    KT_INT,
    KT_BIGINT,  // beyond 64 bits
    KT_FLOAT,
    KT_IMAG,
    KT_STRING,
    KT_BYTES,
    KT_FSTRING,
    // operators and delimiters
    KT_LPAR,
    KT_RPAR,
    KT_LSQB,
    KT_RSQB,
    KT_LBRACE,
    KT_RBRACE,
    KT_COLON,
    KT_COMMA,
    KT_SEMI,
    KT_DOT,
    KT_ELLIPSIS,
    KT_ARROW,
    KT_WALRUS,
    KT_EQUAL,
    KT_EXCLAMATION,
    // binary operators; an assignment operator follows its operator by KT_AUG_OFFSET
    KT_PLUS,
    KT_MINUS,
    KT_STAR,
    KT_SLASH,
    KT_DSLASH,
    KT_PERCENT,
    KT_DSTAR,
    KT_LSHIFT,
    KT_RSHIFT,
    KT_AMPER,
    KT_VBAR,
    KT_CARET,
    KT_AT,
    KT_PLUSEQ,
    KT_MINUSEQ,
    KT_STAREQ,
    KT_SLASHEQ,
    KT_DSLASHEQ,
    KT_PERCENTEQ,
    KT_DSTAREQ,
    KT_LSHIFTEQ,
    KT_RSHIFTEQ,
    KT_AMPEREQ,
    KT_VBAREQ,
    KT_CARETEQ,
    KT_ATEQ,
    KT_TILDE,
    KT_LT,
    KT_LE,
    KT_EQ,
    KT_NE,
    KT_GT,
    KT_GE,
    // keywords, in the order of k_keywords
    KT_False,
    KT_None,
    KT_True,
    KT_and,
    KT_as,
    KT_assert,
    KT_async,
    KT_await,
    KT_break,
    KT_class,
    KT_continue,
    KT_def,
    KT_del,
    KT_elif,
    KT_else,
    KT_except,
    KT_finally,
    KT_for,
    KT_from,
    KT_global,
    KT_if,
    KT_import,
    KT_in,
    KT_is,
    KT_lambda,
    KT_nonlocal,
    KT_not,
    KT_or,
    KT_pass,
    KT_raise,
    KT_return,
    KT_try,
    KT_while,
    KT_with,
    KT_yield,
} KT;

#define KT_AUG_OFFSET (KT_PLUSEQ - KT_PLUS)

static const char* const k_keywords[] = {
    "False",  "None",   "True",  "and",      "as",       "assert", "async", "await", "break",
    "class",  "continue", "def", "del",      "elif",     "else",   "except", "finally", "for",
    "from",   "global", "if",    "import",   "in",       "is",     "lambda", "nonlocal", "not",
    "or",     "pass",   "raise", "return",   "try",      "while",  "with",  "yield",
};

struct KTok {
    const char* s;  // first byte
    const char* e;  // one past the last byte
    int line;
    uint8_t kind;
    bool raw;         // string literals
    uint8_t quote;    // length of the prefix and the opening quotes
    uint8_t quotes;   // 1 or 3
    bool in_brackets;

    union {
        int64_t i;
        double f;
    };
};

typedef struct KLexer {
    KC* c;
    const char* p;
    const char* end;
    int line;
    KTok* toks;
    int count;
    int capacity;
    int indents[K_MAX_INDENTS];
    int alt_indents[K_MAX_INDENTS];  // with a tab as one column, to detect mixed indentation
    int n_indents;
    char brackets[K_MAX_BRACKETS];
    int bracket_lines[K_MAX_BRACKETS];
    const char* bracket_places[K_MAX_BRACKETS];
    int n_brackets;
    bool embedded;  // the field of an f-string: no indentation, newlines are blanks
} KLexer;

static KTok* k_push_token(KLexer* x, KT kind, const char* s, const char* e, int line) {
    KTok tok = {.s = s, .e = e, .line = line, .kind = (uint8_t)kind};
    tok.in_brackets = x->n_brackets > 0;
    K_PUSH(x->c, x->toks, x->count, x->capacity, tok);
    return &x->toks[x->count - 1];
}

// Record the first lexical error and end the token stream with it.
static bool k_lex_fail(KLexer* x, ErrorKind kind, int line, const char* from, const char* to,
                       const char* fmt, ...) {
    va_list args;
    va_start(args, fmt);
    char* msg = k_vformat(x->c, fmt, args);
    va_end(args);
    k_push_token(x, KT_ERROR, x->p, x->p, line);
    if(x->c->lex_error == NULL) {
        x->c->lex_error = msg;
        x->c->lex_error_kind = kind;
        x->c->lex_error_line = line;
        x->c->lex_error_from = from;
        x->c->lex_error_to = to;
    }
    return false;
}

// The text of the error has the line end
static bool k_lex_error_with_newline(KLexer* x) {
    x->c->lex_error_newline = true;
    return false;
}

static bool k_is_ident_start(const char* p) {
    unsigned char ch = (unsigned char)*p;
    return ch == '_' || (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || ch >= 0x80;
}

static bool k_is_digit(char ch) { return ch >= '0' && ch <= '9'; }

// Symbols, punctuation and blanks outside ASCII cannot be part of a name. This is an approximation
// of XID_Continue that needs no tables: letters and marks of every script are accepted.
static bool k_is_symbol(uint32_t u) {
    static const uint32_t ranges[][2] = {
        {0x80,    0xA9   },
        {0xAB,    0xB4   },
        {0xB6,    0xB6   },
        {0xB8,    0xB9   },
        {0xBB,    0xBF   },
        {0xD7,    0xD7   },
        {0xF7,    0xF7   },
        {0x2000,  0x203E },
        {0x2041,  0x2053 },
        {0x2055,  0x2070 },
        {0x2074,  0x207E },
        {0x2080,  0x208F },
        {0x20A0,  0x20CF },
        {0x2100,  0x2101 },
        {0x2103,  0x2106 },
        {0x2116,  0x2117 },
        {0x2120,  0x2123 },
        {0x2190,  0x2BFF },
        {0x2E00,  0x2E7F },
        {0x3000,  0x3004 },
        {0x3008,  0x3020 },
        {0x3030,  0x3030 },
        {0xFE10,  0xFE1F },
        {0xFE30,  0xFE32 },
        {0xFE45,  0xFE4C },
        {0xFE50,  0xFE6F },
        {0xFEFF,  0xFEFF },
        {0xFF00,  0xFF0F },
        {0xFF1A,  0xFF20 },
        {0xFFF0,  0xFFFF },
        {0x1F000, 0x1FAFF},
    };
    for(int i = 0; i < (int)c11__count_array(ranges); i++) {
        if(u >= ranges[i][0] && u <= ranges[i][1]) return true;
    }
    return false;
}

static int k_decode_utf8(const char* p, const char* end, uint32_t* out) {
    int n = c11__u8_header((unsigned char)*p, true);
    if(n <= 0 || p + n > end) {
        *out = (unsigned char)*p;
        return 1;
    }
    *out = (uint32_t)c11__u8_value(n, p);
    return n;
}

static bool k_lex_name(KLexer* x) {
    const char* s = x->p;
    const char* p = s;
    while(p < x->end) {
        unsigned char ch = (unsigned char)*p;
        if(ch < 0x80) {
            if(!k_is_ident_start(p) && !k_is_digit(*p)) break;
            p++;
            continue;
        }
        uint32_t u;
        int n = k_decode_utf8(p, x->end, &u);
        if(k_is_symbol(u)) {
            char text[5] = {0};
            memcpy(text, p, (size_t)n);
            if(u == 0xA0 || u == 0xFEFF || (u >= 0x2000 && u <= 0x200F)) {
                return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p,
                                  "invalid non-printable character U+%04X", u);
            }
            return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "invalid character '%s' (U+%04X)",
                              text, u);
        }
        p += n;
    }
    x->p = p;
    int size = (int)(p - s);
    KT kind = KT_NAME;
    if(size >= 2 && size <= 8) {
        for(int i = 0; i < (int)c11__count_array(k_keywords); i++) {
            const char* kw = k_keywords[i];
            if(kw[0] == s[0] && strncmp(kw, s, (size_t)size) == 0 && kw[size] == 0) {
                kind = (KT)(KT_False + i);
                break;
            }
        }
    }
    k_push_token(x, kind, s, p, x->line);
    return true;
}

static int k_digit_value(char ch) {
    if(ch >= '0' && ch <= '9') return ch - '0';
    if(ch >= 'a' && ch <= 'z') return ch - 'a' + 10;
    if(ch >= 'A' && ch <= 'Z') return ch - 'A' + 10;
    return 99;
}

// `1if x else y` is valid: a keyword may follow a number directly
static bool k_keyword_follows(const char* p, const char* end) {
    static const char* const words[] = {"and", "else", "for", "if", "in", "is", "not", "or"};
    for(int i = 0; i < (int)c11__count_array(words); i++) {
        size_t n = strlen(words[i]);
        if((size_t)(end - p) >= n && strncmp(p, words[i], n) == 0) return true;
    }
    return false;
}

static bool k_lex_number(KLexer* x) {
    const char* s = x->p;
    const char* p = s;
    const char* end = x->end;
    int base = 10;
    const char* kind = "decimal";
    if(*p == '0' && p + 1 < end) {
        char ch = (char)(p[1] | 0x20);
        if(ch == 'x') base = 16, kind = "hexadecimal";
        if(ch == 'o') base = 8, kind = "octal";
        if(ch == 'b') base = 2, kind = "binary";
    }
    uint64_t value = 0;
    bool overflow = false;
    if(base != 10) {
        p += 2;
        int digits = 0;
        while(p < end) {
            if(*p == '_') {
                p++;
                if(p == end || k_digit_value(*p) >= base) {
                    return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p - 1, p - 1, "invalid %s literal", kind);
                }
            }
            int digit = k_digit_value(*p);
            if(digit >= base) break;
            if(value > (UINT64_MAX - (uint64_t)digit) / (uint64_t)base) overflow = true;
            value = value * (uint64_t)base + (uint64_t)digit;
            digits++;
            p++;
        }
        if(p < end && k_is_digit(*p)) {
            return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "invalid digit '%c' in %s literal", *p,
                              kind);
        }
        if(digits == 0 || (p < end && k_is_ident_start(p) && !k_keyword_follows(p, end))) {
            return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p - 1, p - 1, "invalid %s literal", kind);
        }
    } else {
        bool is_float = false;
        bool nonzero = false;
        while(p < end && (k_is_digit(*p) || *p == '_')) {
            if(*p == '_') {
                if(p + 1 == end || !k_is_digit(p[1])) {
                    return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "invalid decimal literal");
                }
            } else {
                uint64_t digit = (uint64_t)(*p - '0');
                if(digit) nonzero = true;
                if(value > (UINT64_MAX - digit) / 10) overflow = true;
                value = value * 10 + digit;
            }
            p++;
        }
        const char* int_end = p;
        if(p < end && *p == '.') {
            is_float = true;
            p++;
            while(p < end && (k_is_digit(*p) || (*p == '_' && k_is_digit(p[-1])))) {
                if(*p == '_' && (p + 1 == end || !k_is_digit(p[1]))) {
                    return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "invalid decimal literal");
                }
                p++;
            }
        }
        if(p < end && (*p == 'e' || *p == 'E')) {
            const char* q = p + 1;
            if(q < end && (*q == '+' || *q == '-')) q++;
            if(q < end && k_is_digit(*q)) {
                is_float = true;
                while(q < end && (k_is_digit(*q) || (*q == '_' && q + 1 < end && k_is_digit(q[1]))))
                    q++;
                p = q;
            }
        }
        bool imaginary = p < end && (*p == 'j' || *p == 'J');
        if(is_float || imaginary) {
            char small[64];
            size_t size = 0;
            char* text = (size_t)(p - s) < sizeof(small) ? small : k_alloc(x->c, (size_t)(p - s) + 1);
            for(const char* q = s; q < p; q++) {
                if(*q != '_') text[size++] = *q;
            }
            text[size] = 0;
            double number = strtod(text, NULL);
            if(imaginary) p++;
            if(p < end && k_is_ident_start(p) && !k_keyword_follows(p, end)) {
                return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p - 1, p - 1,
                                  imaginary ? "invalid imaginary literal" : "invalid decimal literal");
            }
            KTok* tok = k_push_token(x, imaginary ? KT_IMAG : KT_FLOAT, s, p, x->line);
            tok->f = number;
            x->p = p;
            return true;
        }
        if(*s == '0' && nonzero) {
            return k_lex_fail(x, ErrorKind_SYNTAX, x->line, s, s + 1,
                              "leading zeros in decimal integer literals are not permitted; use an "
                              "0o prefix for octal integers");
        }
        if(int_end < end && k_is_ident_start(int_end) && !k_keyword_follows(int_end, end)) {
            return k_lex_fail(x, ErrorKind_SYNTAX, x->line, int_end - 1, int_end - 1, "invalid decimal literal");
        }
    }
    bool big = overflow || value > (uint64_t)INT64_MAX;
    KTok* tok = k_push_token(x, big ? KT_BIGINT : KT_INT, s, p, x->line);
    // 2**63 is only valid after a minus sign; the parser folds that
    tok->i = !overflow && value == (uint64_t)1 << 63 ? INT64_MIN : big ? 0 : (int64_t)value;
    x->p = p;
    return true;
}

static int k_string_prefix(const char* p, const char* end, bool* raw, bool* bytes, bool* fstring) {
    *raw = *bytes = *fstring = false;
    int n = 0;
    bool u = false;
    while(p + n < end && n < 3) {
        char ch = (char)(p[n] | 0x20);
        if(p[n] == '"' || p[n] == '\'') return n;
        if(ch == 'r' && !*raw && !u) *raw = true;
        else if(ch == 'b' && !*bytes && !*fstring && !u) *bytes = true;
        else if(ch == 'f' && !*bytes && !*fstring && !u) *fstring = true;
        else if(ch == 'u' && n == 0) u = true;
        else return -1;
        n++;
    }
    return -1;
}

typedef struct KScan {
    const char* end;
    int lines;          // newlines passed
    const char* error;  // set on failure
    const char* at;     // the place, NULL for the start of the literal
    char open;          // a bracket that `at` does not close
} KScan;

static const char* k_scan_fstring(KScan* k, const char* p, char quote, int quotes, bool raw);

static bool k_at_quotes(const char* p, const char* end, char quote, int quotes) {
    if(end - p < quotes) return false;
    for(int i = 0; i < quotes; i++) {
        if(p[i] != quote) return false;
    }
    return true;
}

// Skip a string literal that starts at `p` (prefix included); returns the end or NULL.
static const char* k_scan_string(KScan* k, const char* p, int prefix, bool raw, bool fstring) {
    p += prefix;
    char quote = *p;
    int quotes = k_at_quotes(p, k->end, quote, 3) ? 3 : 1;
    p += quotes;
    if(fstring) return k_scan_fstring(k, p, quote, quotes, raw);
    while(p < k->end) {
        if(k_at_quotes(p, k->end, quote, quotes)) return p + quotes;
        if(*p == '\\' && p + 1 < k->end) p++;
        else if(*p == '\n' && quotes == 1) break;
        if(*p == '\n') k->lines++;
        p++;
    }
    k->error = quotes == 3 ? "unterminated triple-quoted string literal" : "unterminated string literal";
    return NULL;
}

// The end of the replacement field whose expression starts at `p`, just after `{`. Stops at the
// `}`; with `stop`, also at the `!`, `:` or `=` that ends the expression.
static const char* k_scan_field(KScan* k, const char* p, char quote, int quotes, bool stop) {
    char brackets[K_MAX_BRACKETS];
    int depth = 0;
    const char* begin = p;
    while(p < k->end) {
        char ch = *p;
        if(ch == '\n') {
            k->lines++;
            p++;
            continue;
        }
        if(ch == '#') {
            while(p < k->end && *p != '\n')
                p++;
            continue;
        }
        bool raw, bytes, fstring;
        if(ch == '"' || ch == '\'' || k_is_ident_start(p)) {
            if(p > begin && (k_is_ident_start(p - 1) || k_is_digit(p[-1]))) {
                // inside a name: not a string prefix
                if(ch != '"' && ch != '\'') {
                    p++;
                    continue;
                }
            }
            int prefix = k_string_prefix(p, k->end, &raw, &bytes, &fstring);
            if(prefix >= 0) {
                const char* start = p + prefix;
                p = k_scan_string(k, p, prefix, raw, fstring);
                if(p != NULL) continue;
                if(*start == quote && k_at_quotes(start, k->end, quote, quotes) && k->at == NULL &&
                   strncmp(k->error, "unterminated string", 19) == 0) {
                    // the quote ends the f-string around this field
                    k->error = "f-string: expecting '}'";
                    k->at = start;
                }
                return NULL;
            }
            p++;
            continue;
        }
        if(ch == '(' || ch == '[' || ch == '{') {
            if(depth == K_MAX_BRACKETS) {
                k->error = "too many nested parentheses";
                return NULL;
            }
            brackets[depth++] = ch;
        } else if(ch == ')' || ch == ']' || ch == '}') {
            if(depth == 0) {
                if(ch == '}') return p;
                k->error = ch == ')' ? "f-string: unmatched ')'" : "f-string: unmatched ']'";
                k->at = p;
                return NULL;
            }
            depth--;
            char open = brackets[depth];
            if((ch == ')' && open != '(') || (ch == ']' && open != '[') || (ch == '}' && open != '{')) {
                k->error = "closing parenthesis '%c' does not match opening parenthesis '%c'";
                k->at = p;
                k->open = open;
                return NULL;
            }
        } else if(depth == 0 && stop) {
            char next = p + 1 < k->end ? p[1] : 0;
            if(ch == '!' && next != '=') return p;
            if(ch == ':') return p;
            if(ch == '=' && next != '=') return p;
            if((ch == '=' || ch == '!' || ch == '<' || ch == '>') && next == '=') p++;
        } else if(depth == 0 && ch == ':') {
            // the format specification: text with nested fields
            p++;
            while(p < k->end && *p != '}') {
                if(*p == '{') {
                    p = k_scan_field(k, p + 1, quote, quotes, false);
                    if(p == NULL) return NULL;
                } else if(*p == '\n') {
                    if(quotes == 1) {
                        k->error = "unterminated f-string literal";
                        return NULL;
                    }
                    k->lines++;
                } else if(k_at_quotes(p, k->end, quote, quotes)) {
                    k->error = "f-string: expecting '}'";
                    k->at = p;
                    return NULL;
                }
                p++;
            }
            if(p == k->end) break;
            return p;
        } else if(depth == 0 && ch == '!' && p + 1 < k->end && p[1] == '=') {
            p++;
        }
        p++;
    }
    k->error = quotes == 3 ? "unterminated triple-quoted f-string literal"
                           : "unterminated f-string literal";
    return NULL;
}

static const char* k_scan_fstring(KScan* k, const char* p, char quote, int quotes, bool raw) {
    while(p < k->end) {
        if(k_at_quotes(p, k->end, quote, quotes)) return p + quotes;
        if(*p == '\\' && p + 1 < k->end) {
            if(!raw && p[1] == 'N' && p + 2 < k->end && p[2] == '{') {
                while(p < k->end && *p != '}' && *p != '\n')
                    p++;
                continue;
            }
            // a backslash does not escape a brace
            if(p[1] != '{' && p[1] != '}') {
                p++;
                if(*p == '\n') k->lines++;
            }
            p++;
            continue;
        }
        if(*p == '\n') {
            if(quotes == 1) break;
            k->lines++;
        }
        if(*p == '{') {
            if(p + 1 < k->end && p[1] == '{') {
                p += 2;
                continue;
            }
            p = k_scan_field(k, p + 1, quote, quotes, false);
            if(p == NULL) return NULL;
        }
        p++;
    }
    k->error = quotes == 3 ? "unterminated triple-quoted f-string literal"
                           : "unterminated f-string literal";
    return NULL;
}

static bool k_lex_string(KLexer* x, int prefix, bool raw, bool bytes, bool fstring) {
    const char* s = x->p;
    KScan k = {.end = x->end};
    const char* e = k_scan_string(&k, s, prefix, raw, fstring);
    if(e == NULL) {
        if(strncmp(k.error, "unterminated", 12) == 0) {
            return k_lex_fail(x, ErrorKind_SYNTAX, x->line, s, s, "%s (detected at line %d)", k.error,
                              x->line + k.lines);
        }
        const char* at = k.at ? k.at : s;
        int line = x->line;
        for(const char* p = s; p < at; p++)
            line += *p == '\n';
        if(k.open) return k_lex_fail(x, ErrorKind_SYNTAX, line, at, at, k.error, *at, k.open);
        return k_lex_fail(x, ErrorKind_SYNTAX, line, at, at, "%s", k.error);
    }
    KTok* tok =
        k_push_token(x, fstring ? KT_FSTRING : bytes ? KT_BYTES : KT_STRING, s, e, x->line);
    tok->raw = raw;
    tok->quotes = k_at_quotes(s + prefix, x->end, s[prefix], 3) && e - s >= prefix + 6 ? 3 : 1;
    tok->quote = (uint8_t)(prefix + tok->quotes);
    x->line += k.lines;
    x->p = e;
    return true;
}

static bool k_lex_operator(KLexer* x) {
    static const struct {
        char text[4];
        uint8_t kind;
    } ops[] = {
        // longest first
        {"...", KT_ELLIPSIS}, {"**=", KT_DSTAREQ},   {"//=", KT_DSLASHEQ}, {"<<=", KT_LSHIFTEQ},
        {">>=", KT_RSHIFTEQ}, {"**", KT_DSTAR},      {"//", KT_DSLASH},    {"<<", KT_LSHIFT},
        {">>", KT_RSHIFT},    {"->", KT_ARROW},      {":=", KT_WALRUS},    {"==", KT_EQ},
        {"!=", KT_NE},        {"<=", KT_LE},         {">=", KT_GE},        {"+=", KT_PLUSEQ},
        {"-=", KT_MINUSEQ},   {"*=", KT_STAREQ},     {"/=", KT_SLASHEQ},   {"%=", KT_PERCENTEQ},
        {"&=", KT_AMPEREQ},   {"|=", KT_VBAREQ},     {"^=", KT_CARETEQ},   {"@=", KT_ATEQ},
        {"(", KT_LPAR},       {")", KT_RPAR},        {"[", KT_LSQB},       {"]", KT_RSQB},
        {"{", KT_LBRACE},     {"}", KT_RBRACE},      {":", KT_COLON},      {",", KT_COMMA},
        {";", KT_SEMI},       {".", KT_DOT},         {"=", KT_EQUAL},      {"+", KT_PLUS},
        {"-", KT_MINUS},      {"*", KT_STAR},        {"/", KT_SLASH},      {"%", KT_PERCENT},
        {"&", KT_AMPER},      {"|", KT_VBAR},        {"^", KT_CARET},      {"@", KT_AT},
        {"~", KT_TILDE},      {"<", KT_LT},          {">", KT_GT},         {"!", KT_EXCLAMATION},
    };
    const char* p = x->p;
    for(int i = 0; i < (int)c11__count_array(ops); i++) {
        if(ops[i].text[0] != *p) continue;
        size_t n = strlen(ops[i].text);
        if((size_t)(x->end - p) < n || strncmp(p, ops[i].text, n) != 0) continue;
        KT kind = (KT)ops[i].kind;
        if(kind == KT_LPAR || kind == KT_LSQB || kind == KT_LBRACE) {
            if(x->n_brackets == K_MAX_BRACKETS) {
                return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "too many nested parentheses");
            }
            k_push_token(x, kind, p, p + n, x->line);
            x->brackets[x->n_brackets] = *p;
            x->bracket_places[x->n_brackets] = p;
            x->bracket_lines[x->n_brackets++] = x->line;
            x->p = p + n;
            return true;
        }
        if(kind == KT_RPAR || kind == KT_RSQB || kind == KT_RBRACE) {
            if(x->n_brackets == 0) {
                return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "unmatched '%c'", *p);
            }
            char open = x->brackets[x->n_brackets - 1];
            int open_line = x->bracket_lines[x->n_brackets - 1];
            char expected = open == '(' ? ')' : open == '[' ? ']' : '}';
            if(expected != *p) {
                if(open_line != x->line) {
                    return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p,
                                      "closing parenthesis '%c' does not match opening parenthesis "
                                      "'%c' on line %d",
                                      *p, open, open_line);
                }
                return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p,
                                  "closing parenthesis '%c' does not match opening parenthesis '%c'",
                                  *p, open);
            }
            KTok* tok = k_push_token(x, kind, p, p + n, x->line);
            x->n_brackets--;
            tok->in_brackets = x->n_brackets > 0;
            x->p = p + n;
            return true;
        }
        k_push_token(x, kind, p, p + n, x->line);
        x->p = p + n;
        return true;
    }
    if((unsigned char)*p < 0x20 || *p == 0x7f) {
        return k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p, "invalid non-printable character U+%04X",
                          (unsigned char)*p);
    }
    k_lex_fail(x, ErrorKind_SYNTAX, x->line, p, p + 1, "invalid syntax");
    return k_lex_error_with_newline(x);
}

// Measure the indentation of the line at x->p and emit INDENT and DEDENT tokens.
static bool k_lex_indentation(KLexer* x) {
    const char* p = x->p;
    int column = 0;
    int alt = 0;
    for(; p < x->end; p++) {
        if(*p == ' ') column++, alt++;
        else if(*p == '\t') column = (column / 8 + 1) * 8, alt++;
        else if(*p == '\f') column = alt = 0;
        else break;
    }
    x->p = p;
    // blank and comment lines do not count
    if(p == x->end || *p == '\n' || *p == '#') return true;
    int top = x->n_indents - 1;
    const char* mixed = "inconsistent use of tabs and spaces in indentation";
    if(column == x->indents[top]) {
        if(alt != x->alt_indents[top]) return k_lex_fail(x, ErrorKind_TAB, x->line, p, p, "%s", mixed);
        return true;
    }
    if(column > x->indents[top]) {
        if(alt <= x->alt_indents[top]) return k_lex_fail(x, ErrorKind_TAB, x->line, p, p, "%s", mixed);
        if(x->n_indents == K_MAX_INDENTS) {
            return k_lex_fail(x, ErrorKind_INDENTATION, x->line, p, p, "too many levels of indentation");
        }
        x->indents[x->n_indents] = column;
        x->alt_indents[x->n_indents++] = alt;
        k_push_token(x, KT_INDENT, p, p, x->line);
        return true;
    }
    while(column < x->indents[x->n_indents - 1]) {
        x->n_indents--;
        k_push_token(x, KT_DEDENT, p, p, x->line);
    }
    if(column != x->indents[x->n_indents - 1]) {
        while(p < x->end && *p != '\n')
            p++;
        k_lex_fail(x, ErrorKind_INDENTATION, x->line, p, k_no_end,
                   "unindent does not match any outer indentation level");
        return k_lex_error_with_newline(x);
    }
    if(alt != x->alt_indents[x->n_indents - 1]) {
        return k_lex_fail(x, ErrorKind_TAB, x->line, p, p, "%s", mixed);
    }
    return true;
}

static void k_lex(KLexer* x) {
    bool line_start = !x->embedded;
    while(true) {
        if(line_start) {
            line_start = false;
            if(!k_lex_indentation(x)) return;
        }
        if(x->p == x->end) break;
        char ch = *x->p;
        if(ch == ' ' || ch == '\t' || ch == '\f') {
            x->p++;
            continue;
        }
        if(ch == '#') {
            while(x->p < x->end && *x->p != '\n')
                x->p++;
            continue;
        }
        if(ch == '\n') {
            const char* s = x->p++;
            if(x->n_brackets == 0 && !x->embedded) {
                KT last = x->count ? (KT)x->toks[x->count - 1].kind : KT_NEWLINE;
                if(last != KT_NEWLINE && last != KT_INDENT && last != KT_DEDENT) {
                    k_push_token(x, KT_NEWLINE, s, s + 1, x->line);
                }
                line_start = true;
            }
            x->line++;
            // CodeObject lines are looked up in the source's table of line starts
            if(!x->embedded) c11_vector__push(const char*, &x->c->src->line_starts, x->p);
            continue;
        }
        if(ch == '\\') {
            if(x->p + 1 < x->end && x->p[1] == '\n') {
                x->p += 2;
                x->line++;
                if(!x->embedded) c11_vector__push(const char*, &x->c->src->line_starts, x->p);
                continue;
            }
            bool at_end = x->p + 1 == x->end;
            k_lex_fail(x, ErrorKind_SYNTAX, x->line, x->p + 1, at_end ? k_no_end : NULL,
                       at_end ? "unexpected EOF while parsing"
                              : "unexpected character after line continuation character");
            k_lex_error_with_newline(x);
            return;
        }
        bool ok;
        bool raw, bytes, fstring;
        int prefix = ch == '"' || ch == '\'' || k_is_ident_start(x->p)
                         ? k_string_prefix(x->p, x->end, &raw, &bytes, &fstring)
                         : -1;
        if(prefix >= 0) {
            const char* s = x->p;
            ok = k_lex_string(x, prefix, raw, bytes, fstring);
            if(!x->embedded) {
                for(; s < x->p; s++) {
                    if(*s == '\n') c11_vector__push(const char*, &x->c->src->line_starts, s + 1);
                }
            }
        } else if(k_is_digit(ch) || (ch == '.' && x->p + 1 < x->end && k_is_digit(x->p[1]))) {
            ok = k_lex_number(x);
        } else if(k_is_ident_start(x->p)) {
            ok = k_lex_name(x);
        } else {
            ok = k_lex_operator(x);
        }
        if(!ok) return;
    }
    if(x->n_brackets > 0 && !x->embedded) {
        int top = x->n_brackets - 1;
        x->c->lex_error_unclosed = x->c->lex_error == NULL;
        k_lex_fail(x, ErrorKind_SYNTAX, x->bracket_lines[top], x->bracket_places[top], NULL, "'%c' was never closed",
                   x->brackets[top]);
        if(x->bracket_lines[top] == x->line) k_lex_error_with_newline(x);
        return;
    }
    if(!x->embedded) {
        KT last = x->count ? (KT)x->toks[x->count - 1].kind : KT_NEWLINE;
        if(last != KT_NEWLINE && last != KT_DEDENT) {
            k_push_token(x, KT_NEWLINE, x->p, x->p, x->line);
        }
        while(x->n_indents > 1) {
            x->n_indents--;
            k_push_token(x, KT_DEDENT, x->p, x->p, x->line);
        }
    }
    k_push_token(x, KT_EOF, x->p, x->p, x->line);
}

// The tokens of [s, end), ending with KT_EOF or KT_ERROR.
static KTok* k_tokenize(KC* c, const char* s, const char* end, int line, bool embedded) {
    KLexer* x = k_alloc(c, sizeof(KLexer));
    x->c = c;
    x->p = s;
    x->end = end;
    x->line = line;
    x->n_indents = 1;
    x->embedded = embedded;
    k_lex(x);
    return x->toks;
}
