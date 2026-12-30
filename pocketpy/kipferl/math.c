// The `math` module. The special values, the errors and the functions gamma, lgamma, remainder,
// fsum, hypot, dist and sumprod follow CPython 3.12 (Modules/mathmodule.c, Copyright (c) 2001
// Python Software Foundation, PSF License Version 2). The other functions are those of the C
// library, as in CPython. Included by vendor/pocketpy.c.

#include <float.h>

static const double k_pi = 3.141592653589793238462643383279502884197;

static bool k_math_domain_error(void) { return ValueError("math domain error"); }

static bool k_math_range_error(void) {
    return py_exception(pk_current_vm->tp_OverflowError, "math range error");
}

// Arguments

static bool k_math_one(const char* name, int argc) {
    if(argc == 1) return true;
    return TypeError("math.%s() takes exactly one argument (%d given)", name, argc);
}

static bool k_math_two(const char* name, int argc) {
    if(argc == 2) return true;
    return TypeError("%s expected 2 arguments, got %d", name, argc);
}

/************ functions of one number ************/

// What an infinite result for a finite number means
typedef enum { K_POLE, K_OVERFLOW, K_SETS_ERRNO } k_infinity;

static bool k_math_call(const char* name,
                        double (*function)(double),
                        k_infinity infinity,
                        int argc,
                        py_Ref argv) {
    double x;
    if(!k_math_one(name, argc) || !py_castfloat(argv, &x)) return false;
    errno = 0;
    double result = function(x);
    if(infinity == K_SETS_ERRNO) {
        if(errno == EDOM) return k_math_domain_error();
        // an underflow is not an error
        if(errno == ERANGE && fabs(result) >= 1.5) return k_math_range_error();
    } else {
        if(isnan(result) && !isnan(x)) return k_math_domain_error();
        if(isinf(result) && isfinite(x)) {
            return infinity == K_OVERFLOW ? k_math_range_error() : k_math_domain_error();
        }
    }
    py_newfloat(py_retval(), result);
    return true;
}

// sin(pi * x), exact at the integers
static double k_sin_pi(double x) {
    double y = fmod(fabs(x), 2.0);
    double result;
    switch((int)round(2.0 * y)) {
        case 0: result = sin(k_pi * y); break;
        case 1: result = cos(k_pi * (y - 0.5)); break;
        case 2: result = sin(k_pi * (1.0 - y)); break;  // -sin(pi * (y - 1)) would give -0.0
        case 3: result = -cos(k_pi * (y - 1.5)); break;
        default: result = sin(k_pi * (y - 2.0)); break;
    }
    return copysign(1.0, x) * result;
}

// The gamma function by Lanczos' approximation with N = 13. CPython explains the method.

#define K_LANCZOS 13
static const double k_lanczos_g = 6.024680040776729583740234375;
static const double k_lanczos_g_minus_half = 5.524680040776729583740234375;

static double k_lanczos_sum(double x) {
    static const double numerators[K_LANCZOS] = {
        23531376880.410759688572007674451636754734846804940,
        42919803642.649098768957899047001988850926355848959,
        35711959237.355668049440185451547166705960488635843,
        17921034426.037209699919755754458931112671403265390,
        6039542586.3520280050642916443072979210699388420708,
        1439720407.3117216736632230727949123939715485786772,
        248874557.86205415651146038641322942321632125127801,
        31426415.585400194380614231628318205362874684987640,
        2876370.6289353724412254090516208496135991145378768,
        186056.26539522349504029498971604569928220784236328,
        8071.6720023658162106380029022722506138218516325024,
        210.82427775157934587250973392071336271166969580291,
        2.5066282746310002701649081771338373386264310793408,
    };
    static const double denominators[K_LANCZOS] = {
        0.0, 39916800.0, 120543840.0, 150917976.0, 105258076.0, 45995730.0, 13339535.0,
        2637558.0, 357423.0, 32670.0, 1925.0, 66.0, 1.0,
    };
    double numerator = 0.0, denominator = 0.0;
    if(x < 5.0) {
        for(int i = K_LANCZOS; --i >= 0;) {
            numerator = numerator * x + numerators[i];
            denominator = denominator * x + denominators[i];
        }
    } else {
        // the same function of 1/x, which does not overflow
        for(int i = 0; i < K_LANCZOS; i++) {
            numerator = numerator / x + numerators[i];
            denominator = denominator / x + denominators[i];
        }
    }
    return numerator / denominator;
}

static double k_gamma(double x) {
    static const double of_ints[] = {
        1.0, 1.0, 2.0, 6.0, 24.0, 120.0, 720.0, 5040.0, 40320.0, 362880.0, 3628800.0, 39916800.0,
        479001600.0, 6227020800.0, 87178291200.0, 1307674368000.0, 20922789888000.0,
        355687428096000.0, 6402373705728000.0, 121645100408832000.0, 2432902008176640000.0,
        51090942171709440000.0, 1124000727777607680000.0,
    };
    if(isnan(x) || x == INFINITY) return x;
    if(x == 0.0 || x == -INFINITY || (x < 0.0 && x == floor(x))) {
        errno = EDOM;
        return NAN;
    }
    if(x == floor(x) && x <= (double)(sizeof(of_ints) / sizeof(of_ints[0]))) {
        return of_ints[(int)x - 1];
    }
    double magnitude = fabs(x);
    double result;
    if(magnitude < 1e-20) {
        result = 1.0 / x;
        if(isinf(result)) errno = ERANGE;
        return result;
    }
    if(magnitude > 200.0) {
        if(x < 0.0) return 0.0 / k_sin_pi(x);
        errno = ERANGE;
        return INFINITY;
    }
    // `error` corrects the rounding of `y`
    double y = magnitude + k_lanczos_g_minus_half;
    double error;
    if(magnitude > k_lanczos_g_minus_half) {
        double rest = y - magnitude;
        error = rest - k_lanczos_g_minus_half;
    } else {
        double rest = y - k_lanczos_g_minus_half;
        error = rest - magnitude;
    }
    error = error * k_lanczos_g / y;
    // the power of a large number is taken in two steps, because it could overflow
    bool is_small = magnitude < 140.0;
    double power = is_small ? pow(y, magnitude - 0.5) : pow(y, magnitude / 2.0 - 0.25);
    if(x < 0.0) {
        result = -k_pi / k_sin_pi(magnitude) / magnitude * exp(y) / k_lanczos_sum(magnitude);
        result -= error * result;
        result /= power;
        if(!is_small) result /= power;
    } else {
        result = k_lanczos_sum(magnitude) / exp(y);
        result += error * result;
        result *= power;
        if(!is_small) result *= power;
    }
    if(isinf(result)) errno = ERANGE;
    return result;
}

static double k_log_gamma(double x) {
    static const double log_pi = 1.144729885849400174143427351353058711647;
    if(isnan(x)) return x;
    if(isinf(x)) return INFINITY;
    if(x == floor(x) && x <= 2.0) {
        if(x > 0.0) return 0.0;
        errno = EDOM;
        return INFINITY;
    }
    double magnitude = fabs(x);
    if(magnitude < 1e-20) return -log(magnitude);
    double result = log(k_lanczos_sum(magnitude)) - k_lanczos_g;
    result += (magnitude - 0.5) * (log(magnitude + k_lanczos_g - 0.5) - 1);
    if(x < 0.0) result = log_pi - log(fabs(k_sin_pi(magnitude))) - log(magnitude) - result;
    if(isinf(result)) errno = ERANGE;
    return result;
}

static double k_log1p(double x) { return x == 0.0 ? x : log1p(x); }

// musl returns a number for some x below 1
static double k_acosh(double x) { return x < 1.0 ? NAN : acosh(x); }

static double k_degrees(double x) { return x * (180.0 / 3.14159265358979323846); }

static double k_radians(double x) { return x * (3.14159265358979323846 / 180.0); }

static double k_ulp(double x) {
    if(isnan(x)) return x;
    x = fabs(x);
    if(isinf(x)) return x;
    double next = nextafter(x, INFINITY);
    return isinf(next) ? x - nextafter(x, -INFINITY) : next - x;
}

#define K_MATH_FUNCTION(name, function, infinity)                                                  \
    static bool math_##name(int argc, py_Ref argv) {                                               \
        return k_math_call(#name, function, infinity, argc, argv);                                 \
    }

K_MATH_FUNCTION(acos, acos, K_POLE)
K_MATH_FUNCTION(acosh, k_acosh, K_POLE)
K_MATH_FUNCTION(asin, asin, K_POLE)
K_MATH_FUNCTION(asinh, asinh, K_POLE)
K_MATH_FUNCTION(atan, atan, K_POLE)
K_MATH_FUNCTION(atanh, atanh, K_POLE)
K_MATH_FUNCTION(cbrt, cbrt, K_POLE)
K_MATH_FUNCTION(cos, cos, K_POLE)
K_MATH_FUNCTION(cosh, cosh, K_OVERFLOW)
K_MATH_FUNCTION(degrees, k_degrees, K_SETS_ERRNO)
K_MATH_FUNCTION(erf, erf, K_SETS_ERRNO)
K_MATH_FUNCTION(erfc, erfc, K_SETS_ERRNO)
K_MATH_FUNCTION(exp, exp, K_OVERFLOW)
K_MATH_FUNCTION(exp2, exp2, K_OVERFLOW)
K_MATH_FUNCTION(expm1, expm1, K_OVERFLOW)
K_MATH_FUNCTION(fabs, fabs, K_POLE)
K_MATH_FUNCTION(gamma, k_gamma, K_SETS_ERRNO)
K_MATH_FUNCTION(lgamma, k_log_gamma, K_SETS_ERRNO)
K_MATH_FUNCTION(log1p, k_log1p, K_POLE)
K_MATH_FUNCTION(radians, k_radians, K_SETS_ERRNO)
K_MATH_FUNCTION(sin, sin, K_POLE)
K_MATH_FUNCTION(sinh, sinh, K_OVERFLOW)
K_MATH_FUNCTION(sqrt, sqrt, K_POLE)
K_MATH_FUNCTION(tan, tan, K_POLE)
K_MATH_FUNCTION(tanh, tanh, K_POLE)
K_MATH_FUNCTION(ulp, k_ulp, K_POLE)

// Logarithms

static bool k_logarithm(py_Ref value, double (*function)(double), double* out) {
    double x;
    if(!py_castfloat(value, &x)) return false;
    if(x <= 0.0) return k_math_domain_error();
    *out = isfinite(x) ? function(x) : x;
    return true;
}

static bool math_log(int argc, py_Ref argv) {
    if(argc < 1) return TypeError("log expected at least 1 argument, got 0");
    if(argc > 2) return TypeError("log expected at most 2 arguments, got %d", argc);
    double result, base;
    if(!k_logarithm(&argv[0], log, &result)) return false;
    if(argc == 2) {
        if(!k_logarithm(&argv[1], log, &base)) return false;
        if(base == 0.0) return ZeroDivisionError("float division by zero");
        result /= base;
    }
    py_newfloat(py_retval(), result);
    return true;
}

#define K_LOGARITHM(name)                                                                          \
    static bool math_##name(int argc, py_Ref argv) {                                               \
        double result;                                                                             \
        if(!k_math_one(#name, argc) || !k_logarithm(argv, name, &result)) return false;            \
        py_newfloat(py_retval(), result);                                                          \
        return true;                                                                               \
    }

K_LOGARITHM(log2)
K_LOGARITHM(log10)

// Questions

#define K_MATH_QUESTION(name)                                                                      \
    static bool math_##name(int argc, py_Ref argv) {                                               \
        double x;                                                                                  \
        if(!k_math_one(#name, argc) || !py_castfloat(argv, &x)) return false;                      \
        py_newbool(py_retval(), name(x));                                                          \
        return true;                                                                               \
    }

K_MATH_QUESTION(isfinite)
K_MATH_QUESTION(isinf)
K_MATH_QUESTION(isnan)

// To an int. An int stays as it is, and other objects have a method.

static bool k_math_round(const char* name,
                         const char* method,
                         double (*function)(double),
                         int argc,
                         py_Ref argv) {
    if(!k_math_one(name, argc)) return false;
    int found = k_round_without_float(argv, method);
    if(found != 0) return found == 1;
    double x;
    if(function == trunc && argv->type != tp_float) {
        return TypeError("type %t doesn't define __trunc__ method", argv->type);
    }
    if(!py_castfloat(argv, &x)) return false;
    py_i64 result;
    if(!pk_float_to_i64(function(x), &result)) return false;
    py_newint(py_retval(), result);
    return true;
}

static bool math_ceil(int argc, py_Ref argv) {
    return k_math_round("ceil", "__ceil__", ceil, argc, argv);
}

static bool math_floor(int argc, py_Ref argv) {
    return k_math_round("floor", "__floor__", floor, argc, argv);
}

static bool math_trunc(int argc, py_Ref argv) {
    return k_math_round("trunc", "__trunc__", trunc, argc, argv);
}

// Two results

static bool math_frexp(int argc, py_Ref argv) {
    double x;
    if(!k_math_one("frexp", argc) || !py_castfloat(argv, &x)) return false;
    int exponent = 0;
    if(isfinite(x) && x != 0.0) x = frexp(x, &exponent);
    py_Ref pair = py_newtuple(py_retval(), 2);
    py_newfloat(&pair[0], x);
    py_newint(&pair[1], exponent);
    return true;
}

static bool math_modf(int argc, py_Ref argv) {
    double x;
    if(!k_math_one("modf", argc) || !py_castfloat(argv, &x)) return false;
    double whole = x;
    double fraction = isnan(x) ? x : isinf(x) ? copysign(0.0, x) : modf(x, &whole);
    py_Ref pair = py_newtuple(py_retval(), 2);
    py_newfloat(&pair[0], fraction);
    py_newfloat(&pair[1], whole);
    return true;
}

/************ functions of two numbers ************/

static bool k_math_call2(const char* name,
                         double (*function)(double, double),
                         int argc,
                         py_Ref argv) {
    double x, y;
    if(!k_math_two(name, argc) || !py_castfloat(&argv[0], &x) || !py_castfloat(&argv[1], &y)) {
        return false;
    }
    double result = function(x, y);
    if(isnan(result) && !isnan(x) && !isnan(y)) return k_math_domain_error();
    if(isinf(result) && isfinite(x) && isfinite(y)) return k_math_range_error();
    py_newfloat(py_retval(), result);
    return true;
}

static double k_fmod(double x, double y) { return isinf(y) && isfinite(x) ? x : fmod(x, y); }

// x - n * y for the integer n nearest to x / y, and the even one in the middle. It is exact.
static double k_remainder(double x, double y) {
    if(isnan(x)) return x;
    if(isnan(y)) return y;
    if(isinf(x) || y == 0.0) return NAN;
    if(isinf(y)) return x;
    double a = fabs(x), b = fabs(y);
    double rest = fmod(a, b);
    // b / 2 may not be exact, but this comparison is
    double complement = b - rest;
    double result = rest < complement   ? rest
                    : rest > complement ? -complement
                                        : rest - 2.0 * fmod(0.5 * (a - rest), b);
    return copysign(1.0, x) * result;
}

#define K_MATH_FUNCTION2(name, function)                                                           \
    static bool math_##name(int argc, py_Ref argv) {                                               \
        return k_math_call2(#name, function, argc, argv);                                          \
    }

K_MATH_FUNCTION2(atan2, atan2)
K_MATH_FUNCTION2(copysign, copysign)
K_MATH_FUNCTION2(fmod, k_fmod)
K_MATH_FUNCTION2(remainder, k_remainder)

static bool math_pow(int argc, py_Ref argv) {
    double x, y;
    if(!k_math_two("pow", argc) || !py_castfloat(&argv[0], &x) || !py_castfloat(&argv[1], &y)) {
        return false;
    }
    double result = pow(x, y);
    if(isfinite(x) && isfinite(y)) {
        if(isnan(result) || (isinf(result) && x == 0.0)) return k_math_domain_error();
        if(isinf(result)) return k_math_range_error();
    }
    py_newfloat(py_retval(), result);
    return true;
}

static bool math_ldexp(int argc, py_Ref argv) {
    double x;
    py_i64 exponent;
    if(!k_math_two("ldexp", argc) || !py_castfloat(&argv[0], &x)) return false;
    if(!k_is_int(&argv[1], &exponent)) {
        return TypeError("Expected an int as second argument to ldexp.");
    }
    double result = isfinite(x) ? ldexp(x, k_clamp_index(exponent)) : x;
    if(isinf(result) && isfinite(x)) return k_math_range_error();
    py_newfloat(py_retval(), result);
    return true;
}

// isclose(a, b, *, rel_tol=1e-09, abs_tol=0.0)
static bool math_isclose(int argc, py_Ref argv) {
    double numbers[4];
    for(int i = 0; i < 4; i++)
        if(!py_castfloat(&argv[i], &numbers[i])) return false;
    double a = numbers[0], b = numbers[1], relative = numbers[2], absolute = numbers[3];
    if(relative < 0.0 || absolute < 0.0) return ValueError("tolerances must be non-negative");
    bool result = a == b;
    if(!result && !isinf(a) && !isinf(b)) {
        double difference = fabs(b - a);
        result = difference <= fabs(relative * b) || difference <= fabs(relative * a) ||
                 difference <= absolute;
    }
    py_newbool(py_retval(), result);
    return true;
}

// nextafter(x, y, *, steps=None)
static bool math_nextafter(int argc, py_Ref argv) {
    double x, y;
    if(!py_castfloat(&argv[0], &x) || !py_castfloat(&argv[1], &y)) return false;
    py_i64 steps = 0;
    if(py_isnone(&argv[2])) {
        x = nextafter(x, y);
    } else {
        if(!k_check_index(&argv[2], &steps)) return false;
        if(steps < 0) return ValueError("steps must be a non-negative integer");
    }
    if(steps > 0 && isnan(y) && !isnan(x)) {
        x = y;
    } else if(steps > 0 && !isnan(x)) {
        // The bits of floats with one sign have the order of the floats. Count from zero, with
        // negative numbers for the negative floats.
        uint64_t from, to;
        memcpy(&from, &x, sizeof(from));
        memcpy(&to, &y, sizeof(to));
        const uint64_t sign = (uint64_t)1 << 63;
        py_i64 start = from & sign ? -(py_i64)(from & ~sign) : (py_i64)from;
        py_i64 end = to & sign ? -(py_i64)(to & ~sign) : (py_i64)to;
        uint64_t distance = start < end ? (uint64_t)end - (uint64_t)start
                                        : (uint64_t)start - (uint64_t)end;
        if(distance <= (uint64_t)steps) {
            x = y;
        } else {
            py_i64 position = start < end ? start + steps : start - steps;
            // zero keeps the sign of the side that the steps come from
            bool is_negative = position < 0 || (position == 0 && start < 0);
            uint64_t bits = position < 0 ? (uint64_t)-position : (uint64_t)position;
            if(is_negative) bits |= sign;
            memcpy(&x, &bits, sizeof(x));
        }
    }
    py_newfloat(py_retval(), x);
    return true;
}

/************ ints ************/

static uint64_t k_gcd(uint64_t a, uint64_t b) {
    while(b != 0) {
        uint64_t rest = a % b;
        a = b;
        b = rest;
    }
    return a;
}

static bool k_new_int_from_magnitude(uint64_t value) {
    if(value > INT64_MAX) return pk_int_overflow();
    py_newint(py_retval(), (py_i64)value);
    return true;
}

static bool math_gcd(int argc, py_Ref argv) {
    uint64_t result = 0;
    for(int i = 0; i < argc; i++) {
        py_i64 number;
        if(!k_check_index(&argv[i], &number)) return false;
        result = k_gcd(result, u64_abs(number));
    }
    return k_new_int_from_magnitude(result);
}

static bool math_lcm(int argc, py_Ref argv) {
    uint64_t result = 1;
    bool too_large = false;
    for(int i = 0; i < argc; i++) {
        py_i64 number;
        if(!k_check_index(&argv[i], &number)) return false;
        uint64_t magnitude = u64_abs(number);
        if(magnitude == 0) too_large = false;  // the result is 0, whatever comes next
        if(result == 0) continue;
        if(magnitude == 0) result = 0;
        else if(__builtin_mul_overflow(result, magnitude / k_gcd(result, magnitude), &result)) {
            too_large = true;
            result = 1;
        }
    }
    if(too_large) return pk_int_overflow();
    return k_new_int_from_magnitude(result);
}

static bool math_isqrt(int argc, py_Ref argv) {
    py_i64 number;
    if(!k_math_one("isqrt", argc) || !k_check_index(argv, &number)) return false;
    if(number < 0) return ValueError("isqrt() argument must be nonnegative");
    // the float can be off by one for a large int
    uint64_t n = (uint64_t)number;
    uint64_t root = (uint64_t)sqrt((double)n);
    while(root * root > n)
        root--;
    while((root + 1) * (root + 1) <= n)
        root++;
    py_newint(py_retval(), (py_i64)root);
    return true;
}

// n * (n - 1) * ... with `k` factors
static bool k_falling_factorial(py_i64 n, py_i64 k) {
    py_i64 result = 1;
    for(py_i64 i = 0; i < k; i++) {
        if(__builtin_mul_overflow(result, n - i, &result)) return pk_int_overflow();
    }
    py_newint(py_retval(), result);
    return true;
}

static bool math_factorial(int argc, py_Ref argv) {
    py_i64 n;
    if(!k_math_one("factorial", argc) || !k_check_index(argv, &n)) return false;
    if(n < 0) return ValueError("factorial() not defined for negative values");
    return k_falling_factorial(n, n);
}

static bool k_check_n_and_k(py_Ref argv, py_i64* n, py_i64* k) {
    if(!k_check_index(&argv[0], n) || !k_check_index(&argv[1], k)) return false;
    if(*n < 0) return ValueError("n must be a non-negative integer");
    if(*k < 0) return ValueError("k must be a non-negative integer");
    return true;
}

static bool math_perm(int argc, py_Ref argv) {
    if(argc < 1) return TypeError("perm expected at least 1 argument, got 0");
    if(argc > 2) return TypeError("perm expected at most 2 arguments, got %d", argc);
    if(argc == 1 || py_isnone(&argv[1])) return math_factorial(1, argv);
    py_i64 n, k;
    if(!k_check_n_and_k(argv, &n, &k)) return false;
    if(k <= n) return k_falling_factorial(n, k);
    py_newint(py_retval(), 0);
    return true;
}

static bool math_comb(int argc, py_Ref argv) {
    py_i64 n, k;
    if(!k_math_two("comb", argc) || !k_check_n_and_k(argv, &n, &k)) return false;
    uint64_t result = k <= n;
    if(k > n - k) k = n - k;
    for(py_i64 i = 0; i < k; i++) {
        // the product of i + 1 numbers in a row can be divided by i + 1
        unsigned __int128 product = (unsigned __int128)result * (uint64_t)(n - i) / (uint64_t)(i + 1);
        if(product > INT64_MAX) return pk_int_overflow();
        result = (uint64_t)product;
    }
    py_newint(py_retval(), (py_i64)result);
    return true;
}

/************ many numbers ************/

// fsum(): the exact sum of all floats, rounded once. `parts` are floats whose bits do not overlap;
// their sum is exact.
static bool math_fsum(int argc, py_Ref argv) {
    if(!k_math_one("fsum", argc) || !py_iter(argv)) return false;
    py_push(py_retval());
    c11_vector /*T=double*/ parts;
    c11_vector__ctor(&parts, sizeof(double));
    double special = 0.0, infinite = 0.0;
    int found;
    while((found = py_next(py_peek(-1))) == 1) {
        double item;
        py_TValue value = *py_retval();  // __float__() replaces the return value
        if(!py_castfloat(&value, &item)) goto __ERROR;
        double x = item;
        int kept = 0;
        for(int i = 0; i < parts.length; i++) {
            double y = c11__getitem(double, &parts, i);
            if(fabs(x) < fabs(y)) {
                double larger = y;
                y = x;
                x = larger;
            }
            double high = x + y;
            double low = y - (high - x);
            if(low != 0.0) c11__setitem(double, &parts, kept++, low);
            x = high;
        }
        parts.length = kept;
        if(x != 0.0 && isfinite(x)) c11_vector__push(double, &parts, x);
        if(!isfinite(x)) {
            if(isfinite(item)) {
                py_exception(pk_current_vm->tp_OverflowError, "intermediate overflow in fsum");
                goto __ERROR;
            }
            if(isinf(item)) infinite += item;
            special += item;
            parts.length = 0;
        }
    }
    if(found < 0) goto __ERROR;
    double sum = 0.0;
    if(special != 0.0) {
        if(isnan(infinite)) {
            ValueError("-inf + inf in fsum");
            goto __ERROR;
        }
        sum = special;
    } else if(parts.length > 0) {
        const double* part = parts.data;
        int i = parts.length - 1;
        double low = 0.0;
        sum = part[i];
        while(i > 0 && low == 0.0) {
            double x = sum;
            double y = part[--i];
            sum = x + y;
            low = y - (sum - x);
        }
        // the parts below decide a rounding that was exactly in the middle
        if(i > 0 && ((low < 0.0 && part[i - 1] < 0.0) || (low > 0.0 && part[i - 1] > 0.0))) {
            double y = low * 2.0;
            double x = sum + y;
            if(y == x - sum) sum = x;
        }
    }
    c11_vector__dtor(&parts);
    py_pop();
    py_newfloat(py_retval(), sum);
    return true;

__ERROR:
    c11_vector__dtor(&parts);
    return false;
}

typedef struct {
    double high, low;
} k_double_pair;

// The sum and its rounding error for |a| >= |b|
static k_double_pair k_fast_sum(double a, double b) {
    double sum = a + b;
    return (k_double_pair){sum, (a - sum) + b};
}

static k_double_pair k_exact_sum(double a, double b) {
    double sum = a + b;
    double rest = sum - a;
    return (k_double_pair){sum, (a - (sum - rest)) + (b - rest)};
}

static k_double_pair k_exact_product(double a, double b) {
    double product = a * b;
    return (k_double_pair){product, fma(a, b, -product)};
}

// The square root of the sum of the squares. `values` are not negative.
static double k_vector_norm(double* values, int count) {
    double largest = 0.0;
    bool has_nan = false;
    for(int i = 0; i < count; i++) {
        has_nan = has_nan || isnan(values[i]);
        if(values[i] > largest) largest = values[i];
    }
    if(isinf(largest)) return largest;
    if(has_nan) return NAN;
    if(largest == 0.0 || count <= 1) return largest;
    int exponent;
    frexp(largest, &exponent);
    double unit = 1.0;
    if(exponent < -1023) {
        // the scale for subnormal floats would overflow
        unit = DBL_MIN;
        for(int i = 0; i < count; i++)
            values[i] /= DBL_MIN;
        frexp(largest / DBL_MIN, &exponent);
    }
    double scale = ldexp(1.0, -exponent);
    // the sum starts with 1, so that it is always larger than the next square
    double sum = 1.0, rest1 = 0.0, rest2 = 0.0;
    for(int i = 0; i < count; i++) {
        double x = values[i] * scale;
        k_double_pair square = k_exact_product(x, x);
        k_double_pair next = k_fast_sum(sum, square.high);
        sum = next.high;
        rest1 += square.low;
        rest2 += next.low;
    }
    double root = sqrt(sum - 1.0 + (rest1 + rest2));
    k_double_pair square = k_exact_product(-root, root);
    k_double_pair next = k_fast_sum(sum, square.high);
    sum = next.high;
    rest1 += square.low;
    rest2 += next.low;
    root += (sum - 1.0 + (rest1 + rest2)) / (2.0 * root);
    return unit * (root / scale);
}

// The distance between two points, or between one point and the origin if `other` is NULL
static bool k_distance(const py_TValue* point, const py_TValue* other, int count) {
    double small[16];
    double* values = count > 16 ? PK_MALLOC(count * sizeof(double)) : small;
    bool ok = true;
    for(int i = 0; i < count && ok; i++) {
        double x, y = 0.0;
        ok = py_castfloat((py_Ref)&point[i], &x) &&
             (other == NULL || py_castfloat((py_Ref)&other[i], &y));
        if(ok) values[i] = fabs(other ? x - y : x);
    }
    if(ok) py_newfloat(py_retval(), k_vector_norm(values, count));
    if(values != small) PK_FREE(values);
    return ok;
}

static bool math_hypot(int argc, py_Ref argv) { return k_distance(argv, NULL, argc); }

static bool math_dist(int argc, py_Ref argv) {
    if(!k_math_two("dist", argc)) return false;
    for(int i = 0; i < 2; i++) {
        if(!py_tpcall(tp_tuple, 1, &argv[i])) return false;
        py_push(py_retval());
    }
    py_Ref point = py_peek(-2), other = py_peek(-1);
    if(py_tuple_len(point) != py_tuple_len(other)) {
        return ValueError("both points must have the same number of dimensions");
    }
    if(!k_distance(py_tuple_data(point), py_tuple_data(other), py_tuple_len(point))) return false;
    py_shrink(2);
    return true;
}

// prod(iterable, *, start=1)
static bool math_prod(int argc, py_Ref argv) {
    if(!py_iter(&argv[0])) return false;
    py_push(py_retval());
    py_push(&argv[1]);
    int found;
    while((found = py_next(py_peek(-2))) == 1) {
        if(!py_binarymul(py_peek(-1), py_retval())) return false;
        *py_peek(-1) = *py_retval();
    }
    if(found < 0) return false;
    *py_retval() = *py_peek(-1);
    py_shrink(2);
    return true;
}

// sumprod(p, q): ints are added exactly, floats with three times the precision
static bool math_sumprod(int argc, py_Ref argv) {
    if(!k_math_two("sumprod", argc)) return false;
    for(int i = 0; i < 2; i++) {
        if(!py_iter(&argv[i])) return false;
        py_push(py_retval());
    }
    py_newint(py_pushtmp(), 0);
    double high = 0.0, middle = 0.0, low = 0.0;
    bool in_floats = false;  // the sum of floats is not in the total yet
    bool floats_allowed = true;
    while(true) {
        // [p, q, total] -> [p, q, total, a, b]
        int found[2];
        for(int i = 0; i < 2; i++) {
            found[i] = py_next(py_peek(-3));
            if(found[i] < 0) return false;
            if(found[i]) py_push(py_retval());
            else py_newnil(py_pushtmp());
        }
        if(found[0] != found[1]) return ValueError("Inputs are not the same length");
        py_Ref a = py_peek(-2), b = py_peek(-1), total = py_peek(-3);
        bool are_floats = false;
        if(found[0] && floats_allowed && (a->type == tp_float || b->type == tp_float)) {
            double x, y;
            py_i64 number;
            are_floats = (a->type == tp_float || k_is_int(a, &number)) &&
                         (b->type == tp_float || k_is_int(b, &number));
            if(are_floats) {
                if(!py_castfloat(a, &x) || !py_castfloat(b, &y)) return false;
                k_double_pair product = k_exact_product(x, y);
                k_double_pair sum = k_exact_sum(high, product.high);
                k_double_pair rest1 = k_exact_sum(middle, product.low);
                k_double_pair rest2 = k_exact_sum(rest1.high, sum.low);
                are_floats = isfinite(sum.high);
                if(are_floats) {
                    high = sum.high;
                    middle = rest2.high;
                    low += rest1.low + rest2.low;
                    in_floats = true;
                }
            }
        }
        if(!are_floats) {
            if(in_floats) {
                k_double_pair last = k_exact_sum(middle, high);
                py_TValue sum;
                py_newfloat(&sum, low + last.low + last.high);
                if(!py_binaryadd(total, &sum)) return false;
                *total = *py_retval();
                in_floats = floats_allowed = false;
            }
            if(!found[0]) break;
            if(!py_binarymul(a, b)) return false;
            *b = *py_retval();
            if(!py_binaryadd(total, b)) return false;
            *total = *py_retval();
        }
        py_shrink(2);
    }
    *py_retval() = *py_peek(-3);
    py_shrink(5);
    return true;
}

void pk__add_module_math() {
    py_Ref mod = py_newmodule("math");
    static const struct {
        const char* name;
        double value;
    } constants[] = {
        {"pi", 3.14159265358979323846},
        {"e", 2.7182818284590452354},
        {"tau", 6.2831853071795864769},
        {"inf", INFINITY},
        {"nan", NAN},
    };
    for(int i = 0; i < (int)(sizeof(constants) / sizeof(constants[0])); i++)
        py_newfloat(py_emplacedict(mod, py_name(constants[i].name)), constants[i].value);

#define F(name) {#name, math_##name}
    static const struct {
        const char* name;
        py_CFunction function;
    } functions[] = {
        F(acos), F(acosh), F(asin), F(asinh), F(atan), F(atan2), F(atanh), F(cbrt), F(ceil),
        F(comb), F(copysign), F(cos), F(cosh), F(degrees), F(dist), F(erf), F(erfc), F(exp),
        F(exp2), F(expm1), F(fabs), F(factorial), F(floor), F(fmod), F(frexp), F(fsum), F(gamma),
        F(gcd), F(hypot), F(isfinite), F(isinf), F(isnan), F(isqrt), F(lcm), F(ldexp), F(lgamma),
        F(log), F(log10), F(log1p), F(log2), F(modf), F(perm), F(pow), F(radians), F(remainder),
        F(sin), F(sinh), F(sqrt), F(sumprod), F(tan), F(tanh), F(trunc), F(ulp),
    };
#undef F
    for(int i = 0; i < (int)(sizeof(functions) / sizeof(functions[0])); i++)
        py_bindfunc(mod, functions[i].name, functions[i].function);
    py_bind(mod, "isclose(a, b, *, rel_tol=1e-09, abs_tol=0.0)", math_isclose);
    py_bind(mod, "nextafter(x, y, /, *, steps=None)", math_nextafter);
    py_bind(mod, "prod(iterable, /, *, start=1)", math_prod);
}
