//! Native `cmath` module following `CPython` 3.12's `Modules/cmathmodule.c`.

use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::cmath_core::{self, Complex, MathError};
use super::py_api::{self, Error};
use crate::native::{self, NativeModule, NativeModuleKind, NativeSignature, Value};

unsafe extern "C" {
    fn pk_newcomplex(out: ffi::py_OutRef, real: f64, imag: f64);
    fn pk_castcomplex(value: ffi::py_Ref, real: *mut f64, imag: *mut f64) -> bool;
}

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"cmath",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[
        NativeSignature {
            signature: c"acos(z, /)",
            callback: cmath_acos,
        },
        NativeSignature {
            signature: c"acosh(z, /)",
            callback: cmath_acosh,
        },
        NativeSignature {
            signature: c"asin(z, /)",
            callback: cmath_asin,
        },
        NativeSignature {
            signature: c"asinh(z, /)",
            callback: cmath_asinh,
        },
        NativeSignature {
            signature: c"atan(z, /)",
            callback: cmath_atan,
        },
        NativeSignature {
            signature: c"atanh(z, /)",
            callback: cmath_atanh,
        },
        NativeSignature {
            signature: c"cos(z, /)",
            callback: cmath_cos,
        },
        NativeSignature {
            signature: c"cosh(z, /)",
            callback: cmath_cosh,
        },
        NativeSignature {
            signature: c"exp(z, /)",
            callback: cmath_exp,
        },
        NativeSignature {
            signature: c"isclose(a, b, *, rel_tol=1e-09, abs_tol=0.0)",
            callback: cmath_isclose,
        },
        NativeSignature {
            signature: c"isfinite(z, /)",
            callback: cmath_isfinite,
        },
        NativeSignature {
            signature: c"isinf(z, /)",
            callback: cmath_isinf,
        },
        NativeSignature {
            signature: c"isnan(z, /)",
            callback: cmath_isnan,
        },
        NativeSignature {
            signature: c"log(*args)",
            callback: cmath_log,
        },
        NativeSignature {
            signature: c"log10(z, /)",
            callback: cmath_log10,
        },
        NativeSignature {
            signature: c"phase(z, /)",
            callback: cmath_phase,
        },
        NativeSignature {
            signature: c"polar(z, /)",
            callback: cmath_polar,
        },
        NativeSignature {
            signature: c"rect(r, phi, /)",
            callback: cmath_rect,
        },
        NativeSignature {
            signature: c"sin(z, /)",
            callback: cmath_sin,
        },
        NativeSignature {
            signature: c"sinh(z, /)",
            callback: cmath_sinh,
        },
        NativeSignature {
            signature: c"sqrt(z, /)",
            callback: cmath_sqrt,
        },
        NativeSignature {
            signature: c"tan(z, /)",
            callback: cmath_tan,
        },
        NativeSignature {
            signature: c"tanh(z, /)",
            callback: cmath_tanh,
        },
    ],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    // SAFETY: `cmath` is being initialized by `materialize_module` and is
    // already registered as a live module in the active VM.
    let object = unsafe { ffi::py_getmodule(c"cmath".as_ptr()) };
    if object.is_null() {
        return;
    }
    for (name, value) in [
        (c"pi", cmath_core::CONST_PI),
        (c"e", cmath_core::CONST_E),
        (c"tau", cmath_core::CONST_TAU),
        (c"inf", cmath_core::CONST_INF),
        (c"nan", cmath_core::CONST_NAN),
    ] {
        // SAFETY: `object` is the active `cmath` module; `py_pushtmp`/`py_pop`
        // keeps the temporary rooted across `py_setdict`.
        unsafe {
            let slot = ffi::py_pushtmp();
            ffi::py_newfloat(slot, value);
            ffi::py_setdict(object, ffi::py_name(name.as_ptr()), slot);
            ffi::py_pop();
        }
    }
    for (name, imag) in [
        (c"infj", cmath_core::CONST_INF),
        (c"nanj", cmath_core::CONST_NAN),
    ] {
        // SAFETY: `object` is the active `cmath` module; `py_pushtmp`/`py_pop`
        // keeps the temporary rooted across `py_setdict`.
        unsafe {
            let slot = ffi::py_pushtmp();
            pk_newcomplex(slot, 0.0, imag);
            ffi::py_setdict(object, ffi::py_name(name.as_ptr()), slot);
            ffi::py_pop();
        }
    }
}

/// Convert a live VM reference to [`Complex`].
///
/// # Safety
/// `value` must point to a live, GC-rooted VM slot or tuple element.
unsafe fn cast_complex_ref(value: ffi::py_Ref) -> Option<Complex> {
    let mut real = 0.0;
    let mut imag = 0.0;
    // SAFETY: upheld by the caller.
    if unsafe { pk_castcomplex(value, &raw mut real, &raw mut imag) } {
        Some(Complex::new(real, imag))
    } else {
        None
    }
}

/// Read argument `index` from the callback stack and convert it to [`Complex`].
///
/// # Safety
/// `stack` must point to the active VM callback frame holding `argc` slots.
unsafe fn cast_complex_arg(argc: c_int, stack: ffi::py_StackRef, index: usize) -> Option<Complex> {
    let count = usize::try_from(argc).ok()?;
    if index >= count {
        native::type_error(c"too few arguments");
        return None;
    }
    // SAFETY: `index < count`, and the PocketPy value stack is fixed-size so
    // `stack.add(index)` stays valid and GC-rooted across `pk_castcomplex`.
    unsafe { cast_complex_ref(stack.add(index)) }
}

/// Read argument `index` from the callback stack and convert it to `f64`.
///
/// # Safety
/// `stack` must point to the active VM callback frame holding `argc` slots.
unsafe fn cast_float_arg(argc: c_int, stack: ffi::py_StackRef, index: usize) -> Option<f64> {
    let count = usize::try_from(argc).ok()?;
    if index >= count {
        native::type_error(c"too few arguments");
        return None;
    }
    let mut out = 0.0;
    // SAFETY: `index < count`, and `stack.add(index)` stays valid and rooted
    // across `py_castfloat`.
    if unsafe { ffi::py_castfloat(stack.add(index), &raw mut out) } {
        Some(out)
    } else {
        None
    }
}

fn return_complex(z: Complex) -> bool {
    // SAFETY: the VM is active and `py_retval()` is writable storage.
    unsafe { pk_newcomplex(ffi::py_retval(), z.real, z.imag) };
    true
}

fn return_float(value: f64) -> bool {
    // SAFETY: the VM is active and `py_retval()` is writable storage.
    unsafe { ffi::py_newfloat(ffi::py_retval(), value) };
    true
}

fn return_bool(value: bool) -> bool {
    // SAFETY: the VM is active and `py_retval()` is writable storage.
    unsafe { ffi::py_newbool(ffi::py_retval(), value) };
    true
}

fn raise_math_error(error: MathError) -> bool {
    match error {
        MathError::Domain => native::value_error(c"math domain error"),
        MathError::Range => {
            let _ = py_api::raise(Error::Overflow, "math range error");
            false
        }
        MathError::NegativeTolerance => native::value_error(c"tolerances must be non-negative"),
    }
}

fn return_complex_result(result: Result<Complex, MathError>) -> bool {
    match result {
        Ok(z) => return_complex(z),
        Err(error) => raise_math_error(error),
    }
}

macro_rules! unary_complex {
    ($fn_name:ident, $core_fn:path) => {
        unsafe extern "C" fn $fn_name(argc: c_int, stack: ffi::py_StackRef) -> bool {
            // SAFETY: PocketPy passes the active callback frame.
            let Some(z) = (unsafe { cast_complex_arg(argc, stack, 0) }) else {
                return false;
            };
            return_complex($core_fn(z))
        }
    };
}

macro_rules! unary_fallible {
    ($fn_name:ident, $core_fn:path) => {
        unsafe extern "C" fn $fn_name(argc: c_int, stack: ffi::py_StackRef) -> bool {
            // SAFETY: PocketPy passes the active callback frame.
            let Some(z) = (unsafe { cast_complex_arg(argc, stack, 0) }) else {
                return false;
            };
            return_complex_result($core_fn(z))
        }
    };
}

macro_rules! unary_predicate {
    ($fn_name:ident, $core_fn:path) => {
        unsafe extern "C" fn $fn_name(argc: c_int, stack: ffi::py_StackRef) -> bool {
            // SAFETY: PocketPy passes the active callback frame.
            let Some(z) = (unsafe { cast_complex_arg(argc, stack, 0) }) else {
                return false;
            };
            return_bool($core_fn(z))
        }
    };
}

unary_complex!(cmath_acos, cmath_core::acos);
unary_complex!(cmath_acosh, cmath_core::acosh);
unary_complex!(cmath_asin, cmath_core::asin);
unary_complex!(cmath_asinh, cmath_core::asinh);
unary_complex!(cmath_sqrt, cmath_core::sqrt);

unary_fallible!(cmath_atan, cmath_core::atan);
unary_fallible!(cmath_atanh, cmath_core::atanh);
unary_fallible!(cmath_cos, cmath_core::cos);
unary_fallible!(cmath_cosh, cmath_core::cosh);
unary_fallible!(cmath_exp, cmath_core::exp);
unary_fallible!(cmath_log10, cmath_core::log10);
unary_fallible!(cmath_sin, cmath_core::sin);
unary_fallible!(cmath_sinh, cmath_core::sinh);
unary_fallible!(cmath_tan, cmath_core::tan);
unary_fallible!(cmath_tanh, cmath_core::tanh);

unary_predicate!(cmath_isfinite, cmath_core::isfinite);
unary_predicate!(cmath_isinf, cmath_core::isinf);
unary_predicate!(cmath_isnan, cmath_core::isnan);

unsafe extern "C" fn cmath_log(argc: c_int, stack: ffi::py_StackRef) -> bool {
    if argc < 1 {
        return native::type_error(c"log expected at least 1 argument, got 0");
    }
    // SAFETY: `log(*args)` binds all positional arguments into the rooted tuple
    // at `stack[0]`.
    let count = unsafe { ffi::py_tuple_len(stack) };
    match count {
        1 => {
            // SAFETY: `count == 1`; element 0 stays rooted in `stack[0]`.
            let Some(z) = (unsafe { cast_complex_ref(ffi::py_tuple_getitem(stack, 0)) }) else {
                return false;
            };
            return_complex_result(cmath_core::ln(z))
        }
        2 => {
            // SAFETY: `count == 2`; both elements stay rooted in `stack[0]`
            // across Python conversions (`__complex__` / `__float__`).
            let Some(z) = (unsafe { cast_complex_ref(ffi::py_tuple_getitem(stack, 0)) }) else {
                return false;
            };
            // SAFETY: `count == 2` and `stack[0]` stays rooted on the VM stack.
            let Some(base) = (unsafe { cast_complex_ref(ffi::py_tuple_getitem(stack, 1)) }) else {
                return false;
            };
            return_complex_result(cmath_core::log_base(z, base))
        }
        0 => native::type_error(c"log expected at least 1 argument, got 0"),
        _ => {
            let message = format!("log expected at most 2 arguments, got {count}");
            let _ = py_api::raise(Error::Type, &message);
            false
        }
    }
}

unsafe extern "C" fn cmath_phase(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy passes the active callback frame.
    let Some(z) = (unsafe { cast_complex_arg(argc, stack, 0) }) else {
        return false;
    };
    return_float(cmath_core::phase(z))
}

unsafe extern "C" fn cmath_polar(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy passes the active callback frame.
    let Some(z) = (unsafe { cast_complex_arg(argc, stack, 0) }) else {
        return false;
    };
    match cmath_core::polar(z) {
        Ok((r, phi)) => {
            // SAFETY: the VM is active and `py_newtuple` initializes a 2-slot
            // tuple directly in `py_retval()`.
            unsafe {
                let items = ffi::py_newtuple(ffi::py_retval(), 2);
                ffi::py_newfloat(items, r);
                ffi::py_newfloat(items.add(1), phi);
            }
            true
        }
        Err(error) => raise_math_error(error),
    }
}

unsafe extern "C" fn cmath_rect(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy passes the active callback frame.
    let Some(r) = (unsafe { cast_float_arg(argc, stack, 0) }) else {
        return false;
    };
    // SAFETY: PocketPy passes the active callback frame.
    let Some(phi) = (unsafe { cast_float_arg(argc, stack, 1) }) else {
        return false;
    };
    return_complex_result(cmath_core::rect(r, phi))
}

unsafe extern "C" fn cmath_isclose(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy passes the active callback frame with 4 bound arguments.
    let Some(a) = (unsafe { cast_complex_arg(argc, stack, 0) }) else {
        return false;
    };
    // SAFETY: PocketPy passes the active callback frame with 4 bound arguments.
    let Some(b) = (unsafe { cast_complex_arg(argc, stack, 1) }) else {
        return false;
    };
    // SAFETY: PocketPy passes the active callback frame with 4 bound arguments.
    let Some(rel_tol) = (unsafe { cast_float_arg(argc, stack, 2) }) else {
        return false;
    };
    // SAFETY: PocketPy passes the active callback frame with 4 bound arguments.
    let Some(abs_tol) = (unsafe { cast_float_arg(argc, stack, 3) }) else {
        return false;
    };
    match cmath_core::isclose(a, b, rel_tol, abs_tol) {
        Ok(close) => return_bool(close),
        Err(error) => raise_math_error(error),
    }
}
