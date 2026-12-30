// Decoding of string and bytes literals. Included by compiler.c.

typedef struct KText {
    char* v;
    int n;
    int capacity;
} KText;

static void k_text_add(KC* c, KText* t, const char* s, int n) {
    if(t->n + n + 1 > t->capacity) {
        int capacity = c11__max(t->capacity * 2, t->n + n + 32);
        char* v = k_alloc(c, (size_t)capacity);
        if(t->n) memcpy(v, t->v, (size_t)t->n);
        t->v = v;
        t->capacity = capacity;
    }
    memcpy(t->v + t->n, s, (size_t)n);
    t->n += n;
    t->v[t->n] = 0;
}

static void k_text_char(KC* c, KText* t, char ch) { k_text_add(c, t, &ch, 1); }

bool platform_getcwd(char* buf, size_t size);

// CPython reports an unknown escape with a SyntaxWarning and keeps the backslash.
static void k_warn_escape(KC* c, int line, const char* escape, int size) {
    // pk_compile also runs on source that the user did not write
    const char* filename = c->src->filename->data;
    if(filename[0] == '<' && strcmp(filename, "<string>") != 0) return;
    fflush(stdout);
    // CPython knows the script by its complete path
    char folder[1024];
    if(filename[0] != '/' && filename[0] != '<' && platform_getcwd(folder, sizeof(folder))) {
        fprintf(stderr, "%s/", folder);
    }
    fprintf(stderr, "%s:%d: SyntaxWarning: invalid escape sequence '%.*s'\n", filename, line, size,
            escape);
    const char *st, *ed;
    if(line <= c->src->line_starts.length && SourceData__get_line(c->src, line, &st, &ed)) {
        while(st < ed && (*st == ' ' || *st == '\t'))
            st++;
        fprintf(stderr, "  %.*s\n", (int)(ed - st), st);
    }
}

static int k_hex_digits(const char* p, const char* end, int count, uint32_t* out) {
    *out = 0;
    int i = 0;
    while(i < count && p + i < end) {
        int digit = k_digit_value(p[i]);
        if(digit >= 16) break;
        *out = *out * 16 + (uint32_t)digit;
        i++;
    }
    return i;
}

// Decode the literal text [p, end) into `out`. `braces` is set for the text of an f-string, where
// `{{` and `}}` stand for one brace.
static void k_decode_text(KC* c, const char* p, const char* end, bool raw, bool bytes, bool braces,
                          int line, KText* out) {
    k_text_add(c, out, "", 0);
    const char* begin = p;
    bool warned = false;  // a string gives one warning, for its first wrong escape
    while(p < end) {
        const char* run = p;
        while(p < end && *p != '\\' && *p != '\n' && !(braces && (*p == '{' || *p == '}')))
            p++;
        if(p > run) k_text_add(c, out, run, (int)(p - run));
        if(p == end) break;
        if(*p == '\n') {
            k_text_char(c, out, *p++);
            line++;
            continue;
        }
        if(*p == '{' || *p == '}') {
            k_text_char(c, out, *p);
            p += p + 1 < end && p[1] == *p ? 2 : 1;
            continue;
        }
        if(raw || p + 1 == end) {
            k_text_char(c, out, *p++);
            if(raw && p < end && *p == '\n') line++;
            if(raw && p < end && !(braces && (*p == '{' || *p == '}'))) k_text_char(c, out, *p++);
            continue;
        }
        const char* escape = p;
        char ch = p[1];
        p += 2;
        uint32_t code;
        int digits = 0;
        switch(ch) {
            case '\n': line++; continue;
            case '\\':
            case '\'':
            case '"': k_text_char(c, out, ch); continue;
            case 'a': k_text_char(c, out, '\a'); continue;
            case 'b': k_text_char(c, out, '\b'); continue;
            case 'f': k_text_char(c, out, '\f'); continue;
            case 'n': k_text_char(c, out, '\n'); continue;
            case 'r': k_text_char(c, out, '\r'); continue;
            case 't': k_text_char(c, out, '\t'); continue;
            case 'v': k_text_char(c, out, '\v'); continue;
            case 'x': digits = 2; break;
            case 'u': digits = 4; break;
            case 'U': digits = 8; break;
            default: break;
        }
        if(ch >= '0' && ch <= '7') {
            code = (uint32_t)(ch - '0');
            for(int i = 0; i < 2 && p < end && *p >= '0' && *p <= '7'; i++)
                code = code * 8 + (uint32_t)(*p++ - '0');
            if(code > 0377) {
                if(!warned) k_warn_escape(c, line, escape, (int)(p - escape));
                warned = true;
                if(bytes) code &= 0xFF;
            }
        } else if(digits && !(bytes && ch != 'x')) {
            int found = k_hex_digits(p, end, digits, &code);
            if(found < digits) {
                if(bytes) {
                    k_error(c, K_AT(c->literal), "(value error) invalid \\x escape at position %d",
                            (int)(escape - begin));
                }
                k_error(c, K_AT(c->literal),
                        "(unicode error) 'unicodeescape' codec can't decode bytes in position "
                        "%d-%d: truncated \\%s escape",
                        (int)(escape - begin), (int)(escape - begin) + 1 + found,
                        ch == 'x' ? "xXX" : ch == 'u' ? "uXXXX" : "UXXXXXXXX");
            }
            p += digits;
            if(code > 0x10FFFF) {
                k_error(c, K_AT(c->literal),
                        "(unicode error) 'unicodeescape' codec can't decode bytes in position "
                        "%d-%d: illegal Unicode character",
                        (int)(escape - begin), (int)(escape - begin) + 9);
            }
        } else if(ch == 'N' && !bytes) {
            k_error(c, K_AT(c->literal),
                    "\\N{...} escapes are not supported by Kipferl yet; use \\u or \\U instead");
        } else {
            // unknown escapes stay as they are
            int size = 1 + c11__max(1, c11__u8_header((unsigned char)ch, true));
            if(!warned) k_warn_escape(c, line, escape, size);
            warned = true;
            k_text_char(c, out, '\\');
            p = escape + 1;
            if(braces && (*p == '{' || *p == '}')) continue;
            k_text_char(c, out, *p++);
            continue;
        }
        if(bytes) {
            k_text_char(c, out, (char)code);
        } else {
            char utf8[4];
            k_text_add(c, out, utf8, c11__u32_to_u8(code, utf8));
        }
    }
}
