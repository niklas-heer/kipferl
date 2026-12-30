// The syntax tree that the parser builds and the code generator reads. Included by compiler.c.

typedef struct KNode KNode;
typedef struct KScope KScope;

typedef struct KList {
    KNode** v;
    int n;
    int capacity;
} KList;

typedef enum KKind {
    // expressions
    KE_NONE,
    KE_TRUE,
    KE_FALSE,
    KE_ELLIPSIS,
    KE_INT,
    KE_BIGINT,
    KE_FLOAT,
    KE_IMAG,
    KE_STR,       // str, len
    KE_BYTES,     // str, len
    KE_FSTRING,   // l: KE_STR and KE_FIELD
    KE_FIELD,     // a: value, op: conversion, b: format specification (KE_FSTRING or NULL)
    KE_NAME,      // name
    KE_ATTR,      // a, name
    KE_SUBSCR,    // a, b
    KE_SLICE,     // a, b, c (each may be NULL)
    KE_CALL,      // a, l: arguments, m: KE_KEYWORD
    KE_KEYWORD,   // name (NULL for `**a`), a
    KE_TUPLE,     // l
    KE_LIST,      // l
    KE_SET,       // l
    KE_DICT,      // l: keys (NULL for `**value`), m: values
    KE_STARRED,   // a
    KE_BOOLOP,    // op, l
    KE_BINOP,     // op, a, b
    KE_UNARY,     // op, a
    KE_COMPARE,   // a, l: operands, str: one KCmp per operand
    KE_IFEXP,     // a: condition, b: value, c: other value
    KE_LAMBDA,    // args, a
    KE_NAMED,     // a: KE_NAME, b
    KE_YIELD,     // a or NULL
    KE_YIELDFROM, // a
    KE_LISTCOMP,  // a, l: KE_FOR
    KE_SETCOMP,   // a, l
    KE_GENEXP,    // a, l
    KE_DICTCOMP,  // a: key, b: value, l
    KE_FOR,       // a: target, b: iterable, l: conditions
    KE_DEFVALUE,  // a: KS_DEF or KS_CLASS, as a value
    // statements
    KS_EXPR,      // a
    KS_ASSIGN,    // l: targets, a
    KS_AUGASSIGN, // op, a, b
    KS_ANNASSIGN, // a: target, b: annotation, c: value or NULL; flag: target is a bare name
    KS_RETURN,    // a or NULL
    KS_DEL,       // l
    KS_PASS,
    KS_BREAK,
    KS_CONTINUE,
    KS_IF,        // a, l, m: else
    KS_WHILE,     // a, l, m: else
    KS_FOR,       // a: target, b: iterable, l, m: else
    KS_TRY,       // l: body, m: KS_HANDLER, extra: else and finally
    KS_HANDLER,   // a: type or NULL, name, l
    KS_WITH,      // l: KE_WITHITEM, m: body
    KE_WITHITEM,  // a: context, b: target or NULL
    KS_RAISE,     // a, b
    KS_ASSERT,    // a, b
    KS_IMPORT,    // l: KE_ALIAS
    KS_FROM,      // str: module, op: dots, l: KE_ALIAS; flag: `*`
    KE_ALIAS,     // str: dotted name, name: alias or NULL
    KS_GLOBAL,    // l: KE_NAME
    KS_NONLOCAL,  // l: KE_NAME
    KS_DEF,       // name, args, b: return annotation, l: body, m: decorators
    KS_CLASS,     // name, a: KE_CALL with the bases or NULL, l: body, m: decorators
    KS_MATCH,     // a, l: KS_CASE
    KS_CASE,      // a: pattern, b: guard, l: body
    // patterns
    KP_VALUE,     // a
    KP_SINGLETON, // a
    KP_CAPTURE,   // name (NULL for `_`)
    KP_STAR,      // name (NULL for `*_`)
    KP_SEQUENCE,  // l
    KP_MAPPING,   // l: keys, m: patterns, name: `**rest`
    KP_CLASS,     // a, l: positional patterns, m: KE_KEYWORD
    KP_AS,        // a, name
    KP_OR,        // l
} KKind;

typedef enum KCmp {
    KC_LT,
    KC_LE,
    KC_EQ,
    KC_NE,
    KC_GT,
    KC_GE,
    KC_IN,
    KC_NOT_IN,
    KC_IS,
    KC_IS_NOT,
} KCmp;

typedef enum KUnaryOp { KU_NOT, KU_NEG, KU_POS, KU_INVERT } KUnaryOp;

typedef struct KParam {
    py_Name name;
    int line;
    const char* s;  // source text
    const char* e;
    KNode* annotation;
    KNode* value;
} KParam;

typedef struct KParams {
    KParam* v;  // positional parameters, then keyword-only ones
    int n;
    int capacity;
    int posonly;  // before `/`
    int kwonly;   // index of the first keyword-only one, -1 if there is none
    KParam star;  // name is NULL if there is none
    KParam dstar;
} KParams;

typedef struct KTypeParams {
    KList names;  // KE_NAME; op is 0, '*' or '^'; a: bound
} KTypeParams;

typedef struct KTryExtra {
    KList orelse;
    KList final;
    bool has_final;
} KTryExtra;

struct KNode {
    uint8_t kind;
    uint8_t op;
    bool flag;
    bool parens;  // written in parentheses
    int line;
    const char* s;  // source text
    const char* e;

    union {
        py_Name name;
        int64_t i;
        double f;
        const char* str;
    };

    int len;
    int end_line;
    KNode* a;
    KNode* b;

    union {
        KNode* c;
        KParams* args;
        KTryExtra* extra;
    };

    KList l;
    KList m;

    union {
        KScope* scope;
        KTypeParams* typarams;  // until the parser wraps the definition
    };
};

static void k_append(KC* c, KList* list, KNode* node) {
    K_PUSH(c, list->v, list->n, list->capacity, node);
}

// What CPython calls an expression in "cannot assign to ..."
static const char* k_describe(const KNode* n) {
    switch(n->kind) {
        case KE_NONE: return "None";
        case KE_TRUE: return "True";
        case KE_FALSE: return "False";
        case KE_ELLIPSIS: return "ellipsis";
        case KE_INT:
        case KE_BIGINT:
        case KE_FLOAT:
        case KE_IMAG:
        case KE_STR:
        case KE_BYTES: return "literal";
        case KE_FSTRING: return "f-string expression";
        case KE_NAME: return "name";
        case KE_ATTR: return "attribute";
        case KE_SUBSCR: return "subscript";
        case KE_CALL: return "function call";
        case KE_TUPLE: return "tuple";
        case KE_LIST: return "list";
        case KE_SET: return "set display";
        case KE_DICT: return "dict literal";
        case KE_STARRED: return "starred";
        case KE_BOOLOP:
        case KE_BINOP:
        case KE_UNARY: return "expression";
        case KE_COMPARE: return "comparison";
        case KE_IFEXP: return "conditional expression";
        case KE_LAMBDA: return "lambda";
        case KE_NAMED: return "named expression";
        case KE_YIELD:
        case KE_YIELDFROM: return "yield expression";
        case KE_LISTCOMP: return "list comprehension";
        case KE_SETCOMP: return "set comprehension";
        case KE_DICTCOMP: return "dict comprehension";
        case KE_GENEXP: return "generator expression";
        default: return "expression";
    }
}
