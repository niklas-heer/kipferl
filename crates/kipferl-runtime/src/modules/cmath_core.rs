// Complex mathematical functions ported from CPython 3.12
// (`Modules/cmathmodule.c` and `_Py_c_quot` / `_Py_c_abs` from
// `Objects/complexobject.c`).
//
// Copyright (c) 2001-2024 Python Software Foundation; All Rights Reserved.
// Distributed under the Python Software Foundation License Version 2
// (see `crates/kipferl-runtime/src/modules/python/LICENSE-PSF.txt`).

#![allow(
    clippy::suboptimal_flops,
    reason = "Separate multiply and add steps round like the C expressions of CPython; fma() would give other last digits"
)]

use std::f64::consts::{E, LN_2, LN_10, PI, TAU};

/// Mathematical constants exported by `cmath`.
pub const CONST_PI: f64 = PI;
pub const CONST_E: f64 = E;
pub const CONST_TAU: f64 = TAU;
pub const CONST_INF: f64 = f64::INFINITY;
/// Quiet NaN with positive sign bit, matching `fabs(Py_NAN)` in `CPython`.
pub const CONST_NAN: f64 = f64::from_bits(0x7ff8_0000_0000_0000);

/// `DBL_MAX / 4.0` used to prevent spurious overflow in intermediate products.
const CM_LARGE_DOUBLE: f64 = f64::MAX / 4.0;
/// `sqrt(CM_LARGE_DOUBLE)` = `6.703903964971298e+153`.
const CM_SQRT_LARGE_DOUBLE: f64 = f64::from_bits(0x5fdf_ffff_ffff_ffff);
/// `log(CM_LARGE_DOUBLE)` = `708.3964185322641`.
const CM_LOG_LARGE_DOUBLE: f64 = f64::from_bits(0x4086_232b_dd7a_bcd2);
/// `sqrt(DBL_MIN)` = `2^-511`.
const CM_SQRT_DBL_MIN: f64 = f64::from_bits(0x2000_0000_0000_0000);
/// `2^53`, exact IEEE-754 scale factor (`CM_SCALE_UP = 53`, `DBL_MANT_DIG = 53`).
const TWO_POW_53: f64 = f64::from_bits(0x4340_0000_0000_0000);
/// `2^-27`, exact IEEE-754 scale factor (`CM_SCALE_DOWN = -27`).
const TWO_POW_NEG_27: f64 = f64::from_bits(0x3e40_0000_0000_0000);

#[derive(Clone, Copy, Debug)]
pub struct Complex {
    pub real: f64,
    pub imag: f64,
}

impl Complex {
    #[must_use]
    pub const fn new(real: f64, imag: f64) -> Self {
        Self { real, imag }
    }

    #[must_use]
    const fn neg(self) -> Self {
        Self {
            real: -self.real,
            imag: -self.imag,
        }
    }

    #[must_use]
    fn diff(self, other: Self) -> Self {
        Self {
            real: self.real - other.real,
            imag: self.imag - other.imag,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathError {
    Domain,
    Range,
    NegativeTolerance,
}

#[derive(Clone, Copy)]
enum SpecialType {
    NegInf = 0,
    Neg = 1,
    NegZero = 2,
    PosZero = 3,
    Pos = 4,
    PosInf = 5,
    Nan = 6,
}

impl SpecialType {
    const fn index(self) -> usize {
        match self {
            Self::NegInf => 0,
            Self::Neg => 1,
            Self::NegZero => 2,
            Self::PosZero => 3,
            Self::Pos => 4,
            Self::PosInf => 5,
            Self::Nan => 6,
        }
    }
}

fn special_type(d: f64) -> SpecialType {
    if d.is_finite() {
        if d != 0.0 {
            if d.is_sign_positive() {
                SpecialType::Pos
            } else {
                SpecialType::Neg
            }
        } else if d.is_sign_positive() {
            SpecialType::PosZero
        } else {
            SpecialType::NegZero
        }
    } else if d.is_nan() {
        SpecialType::Nan
    } else if d.is_sign_positive() {
        SpecialType::PosInf
    } else {
        SpecialType::NegInf
    }
}

// Each of the 11 special-value 7x7 tables uses only 16 distinct scalar values,
// so each complex entry packs into one byte (real nibble | imag nibble).
const Z: u8 = 0; // +0.0
const NZ: u8 = 1; // -0.0
const ONE: u8 = 2; // +1.0
const NONE: u8 = 3; // -1.0
const P: u8 = 4; // +pi
const NP: u8 = 5; // -pi
const P12: u8 = 6; // +pi/2
const NP12: u8 = 7; // -pi/2
const P14: u8 = 8; // +pi/4
const NP14: u8 = 9; // -pi/4
const P34: u8 = 10; // +3*pi/4
const NP34: u8 = 11; // -3*pi/4
const INF: u8 = 12; // +inf
const NINF: u8 = 13; // -inf
const NAN: u8 = 14; // +nan
const U: u8 = 15; // unreachable placeholder

const SPECIAL_SCALARS: [f64; 16] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    PI,
    -PI,
    0.5 * PI,
    -0.5 * PI,
    0.25 * PI,
    -0.25 * PI,
    0.75 * PI,
    -0.75 * PI,
    f64::INFINITY,
    f64::NEG_INFINITY,
    CONST_NAN,
    -9.542_631_940_771_103e33,
];

type SpecialTable = [[u8; 7]; 7];

const fn c(re: u8, im: u8) -> u8 {
    (re << 4) | im
}

fn decode_scalar(code: u8) -> f64 {
    SPECIAL_SCALARS
        .get(usize::from(code))
        .copied()
        .unwrap_or(CONST_NAN)
}

fn special_lookup(table: &SpecialTable, z: Complex) -> Complex {
    let row = special_type(z.real).index();
    let col = special_type(z.imag).index();
    let pair = table
        .get(row)
        .and_then(|entries| entries.get(col))
        .copied()
        .unwrap_or(c(NAN, NAN));
    Complex::new(decode_scalar(pair >> 4), decode_scalar(pair & 0x0f))
}

#[rustfmt::skip]
const ACOS_SPECIAL: SpecialTable = [
    [c(P34, INF), c(P, INF),  c(P, INF),    c(P, NINF),    c(P, NINF),   c(P34, NINF), c(NAN, INF)],
    [c(P12, INF), c(U, U),    c(U, U),      c(U, U),       c(U, U),      c(P12, NINF), c(NAN, NAN)],
    [c(P12, INF), c(U, U),    c(P12, Z),    c(P12, NZ),    c(U, U),      c(P12, NINF), c(P12, NAN)],
    [c(P12, INF), c(U, U),    c(P12, Z),    c(P12, NZ),    c(U, U),      c(P12, NINF), c(P12, NAN)],
    [c(P12, INF), c(U, U),    c(U, U),      c(U, U),       c(U, U),      c(P12, NINF), c(NAN, NAN)],
    [c(P14, INF), c(Z, INF),  c(Z, INF),    c(Z, NINF),    c(Z, NINF),   c(P14, NINF), c(NAN, INF)],
    [c(NAN, INF), c(NAN, NAN), c(NAN, NAN), c(NAN, NAN),   c(NAN, NAN),  c(NAN, NINF), c(NAN, NAN)],
];

#[rustfmt::skip]
const ACOSH_SPECIAL: SpecialTable = [
    [c(INF, NP34), c(INF, NP), c(INF, NP),  c(INF, P),   c(INF, P),   c(INF, P34), c(INF, NAN)],
    [c(INF, NP12), c(U, U),    c(U, U),     c(U, U),     c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP12), c(U, U),    c(Z, NP12),  c(Z, P12),   c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP12), c(U, U),    c(Z, NP12),  c(Z, P12),   c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP12), c(U, U),    c(U, U),     c(U, U),     c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP14), c(INF, NZ), c(INF, NZ),  c(INF, Z),   c(INF, Z),   c(INF, P14), c(INF, NAN)],
    [c(INF, NAN),  c(NAN, NAN), c(NAN, NAN), c(NAN, NAN), c(NAN, NAN), c(INF, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const ASINH_SPECIAL: SpecialTable = [
    [c(NINF, NP14), c(NINF, NZ), c(NINF, NZ), c(NINF, Z), c(NINF, Z), c(NINF, P14), c(NINF, NAN)],
    [c(NINF, NP12), c(U, U),     c(U, U),     c(U, U),    c(U, U),    c(NINF, P12), c(NAN, NAN)],
    [c(NINF, NP12), c(U, U),     c(NZ, NZ),   c(NZ, Z),   c(U, U),    c(NINF, P12), c(NAN, NAN)],
    [c(INF, NP12),  c(U, U),     c(Z, NZ),    c(Z, Z),    c(U, U),    c(INF, P12),  c(NAN, NAN)],
    [c(INF, NP12),  c(U, U),     c(U, U),     c(U, U),    c(U, U),    c(INF, P12),  c(NAN, NAN)],
    [c(INF, NP14),  c(INF, NZ),  c(INF, NZ),  c(INF, Z),  c(INF, Z),  c(INF, P14),  c(INF, NAN)],
    [c(INF, NAN),   c(NAN, NAN), c(NAN, NZ),  c(NAN, Z),  c(NAN, NAN), c(INF, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const ATANH_SPECIAL: SpecialTable = [
    [c(NZ, NP12), c(NZ, NP12), c(NZ, NP12), c(NZ, P12), c(NZ, P12), c(NZ, P12), c(NZ, NAN)],
    [c(NZ, NP12), c(U, U),     c(U, U),     c(U, U),    c(U, U),    c(NZ, P12), c(NAN, NAN)],
    [c(NZ, NP12), c(U, U),     c(NZ, NZ),   c(NZ, Z),   c(U, U),    c(NZ, P12), c(NZ, NAN)],
    [c(Z, NP12),  c(U, U),     c(Z, NZ),    c(Z, Z),    c(U, U),    c(Z, P12),  c(Z, NAN)],
    [c(Z, NP12),  c(U, U),     c(U, U),     c(U, U),    c(U, U),    c(Z, P12),  c(NAN, NAN)],
    [c(Z, NP12),  c(Z, NP12),  c(Z, NP12),  c(Z, P12),  c(Z, P12),  c(Z, P12),  c(Z, NAN)],
    [c(Z, NP12),  c(NAN, NAN), c(NAN, NAN), c(NAN, NAN), c(NAN, NAN), c(Z, P12), c(NAN, NAN)],
];

#[rustfmt::skip]
const COSH_SPECIAL: SpecialTable = [
    [c(INF, NAN), c(U, U),     c(INF, Z),  c(INF, NZ), c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(U, U),     c(U, U),    c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, Z),   c(U, U),     c(ONE, Z),  c(ONE, NZ), c(U, U),     c(NAN, Z),   c(NAN, Z)],
    [c(NAN, Z),   c(U, U),     c(ONE, NZ), c(ONE, Z),  c(U, U),     c(NAN, Z),   c(NAN, Z)],
    [c(NAN, NAN), c(U, U),     c(U, U),    c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(INF, NAN), c(U, U),     c(INF, NZ), c(INF, Z),  c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(NAN, NAN), c(NAN, Z),  c(NAN, Z),  c(NAN, NAN), c(NAN, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const EXP_SPECIAL: SpecialTable = [
    [c(Z, Z),     c(U, U),     c(Z, NZ),   c(Z, Z),    c(U, U),     c(Z, Z),     c(Z, Z)],
    [c(NAN, NAN), c(U, U),     c(U, U),    c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, NAN), c(U, U),     c(ONE, NZ), c(ONE, Z),  c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, NAN), c(U, U),     c(ONE, NZ), c(ONE, Z),  c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, NAN), c(U, U),     c(U, U),    c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(INF, NAN), c(U, U),     c(INF, NZ), c(INF, Z),  c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(NAN, NAN), c(NAN, NZ), c(NAN, Z),  c(NAN, NAN), c(NAN, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const LOG_SPECIAL: SpecialTable = [
    [c(INF, NP34), c(INF, NP),  c(INF, NP),   c(INF, P),   c(INF, P),   c(INF, P34), c(INF, NAN)],
    [c(INF, NP12), c(U, U),     c(U, U),      c(U, U),     c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP12), c(U, U),     c(NINF, NP),  c(NINF, P),  c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP12), c(U, U),     c(NINF, NZ),  c(NINF, Z),  c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP12), c(U, U),     c(U, U),      c(U, U),     c(U, U),     c(INF, P12), c(NAN, NAN)],
    [c(INF, NP14), c(INF, NZ),  c(INF, NZ),   c(INF, Z),   c(INF, Z),   c(INF, P14), c(INF, NAN)],
    [c(INF, NAN),  c(NAN, NAN), c(NAN, NAN),  c(NAN, NAN), c(NAN, NAN), c(INF, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const SINH_SPECIAL: SpecialTable = [
    [c(INF, NAN), c(U, U),     c(NINF, NZ), c(NINF, Z), c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(U, U),     c(U, U),     c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(Z, NAN),   c(U, U),     c(NZ, NZ),   c(NZ, Z),   c(U, U),     c(Z, NAN),   c(Z, NAN)],
    [c(Z, NAN),   c(U, U),     c(Z, NZ),    c(Z, Z),    c(U, U),     c(Z, NAN),   c(Z, NAN)],
    [c(NAN, NAN), c(U, U),     c(U, U),     c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(INF, NAN), c(U, U),     c(INF, NZ),  c(INF, Z),  c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(NAN, NAN), c(NAN, NZ),  c(NAN, Z),  c(NAN, NAN), c(NAN, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const SQRT_SPECIAL: SpecialTable = [
    [c(INF, NINF), c(Z, NINF),  c(Z, NINF),  c(Z, INF),   c(Z, INF),   c(INF, INF), c(NAN, INF)],
    [c(INF, NINF), c(U, U),     c(U, U),     c(U, U),     c(U, U),     c(INF, INF), c(NAN, NAN)],
    [c(INF, NINF), c(U, U),     c(Z, NZ),    c(Z, Z),     c(U, U),     c(INF, INF), c(NAN, NAN)],
    [c(INF, NINF), c(U, U),     c(Z, NZ),    c(Z, Z),     c(U, U),     c(INF, INF), c(NAN, NAN)],
    [c(INF, NINF), c(U, U),     c(U, U),     c(U, U),     c(U, U),     c(INF, INF), c(NAN, NAN)],
    [c(INF, NINF), c(INF, NZ),  c(INF, NZ),  c(INF, Z),   c(INF, Z),   c(INF, INF), c(INF, NAN)],
    [c(INF, NINF), c(NAN, NAN), c(NAN, NAN), c(NAN, NAN), c(NAN, NAN), c(INF, INF), c(NAN, NAN)],
];

#[rustfmt::skip]
const TANH_SPECIAL: SpecialTable = [
    [c(NONE, Z),  c(U, U),     c(NONE, NZ), c(NONE, Z), c(U, U),     c(NONE, Z),  c(NONE, Z)],
    [c(NAN, NAN), c(U, U),     c(U, U),     c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, NAN), c(U, U),     c(NZ, NZ),   c(NZ, Z),   c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, NAN), c(U, U),     c(Z, NZ),    c(Z, Z),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(NAN, NAN), c(U, U),     c(U, U),     c(U, U),    c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(ONE, Z),   c(U, U),     c(ONE, NZ),  c(ONE, Z),  c(U, U),     c(ONE, Z),   c(ONE, Z)],
    [c(NAN, NAN), c(NAN, NAN), c(NAN, NZ),  c(NAN, Z),  c(NAN, NAN), c(NAN, NAN), c(NAN, NAN)],
];

#[rustfmt::skip]
const RECT_SPECIAL: SpecialTable = [
    [c(INF, NAN), c(U, U),     c(NINF, Z), c(NINF, NZ), c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(U, U),     c(U, U),    c(U, U),     c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(Z, Z),     c(U, U),     c(NZ, Z),   c(NZ, NZ),   c(U, U),     c(Z, Z),     c(Z, Z)],
    [c(Z, Z),     c(U, U),     c(Z, NZ),   c(Z, Z),     c(U, U),     c(Z, Z),     c(Z, Z)],
    [c(NAN, NAN), c(U, U),     c(U, U),    c(U, U),     c(U, U),     c(NAN, NAN), c(NAN, NAN)],
    [c(INF, NAN), c(U, U),     c(INF, NZ), c(INF, Z),   c(U, U),     c(INF, NAN), c(INF, NAN)],
    [c(NAN, NAN), c(NAN, NAN), c(NAN, Z),  c(NAN, Z),   c(NAN, NAN), c(NAN, NAN), c(NAN, NAN)],
];

/// `log1p` preserving the sign of `-0.0` across all libm implementations.
fn m_log1p(x: f64) -> f64 {
    if x == 0.0 {
        return x;
    }
    x.ln_1p()
}

/// Complex absolute value (`_Py_c_abs` from `CPython`'s `complexobject.c`).
fn c_abs_raw(z: Complex) -> (f64, Option<MathError>) {
    if !z.real.is_finite() || !z.imag.is_finite() {
        if z.real.is_infinite() {
            return (z.real.abs(), None);
        }
        if z.imag.is_infinite() {
            return (z.imag.abs(), None);
        }
        return (CONST_NAN, None);
    }
    let result = z.real.hypot(z.imag);
    if result.is_finite() {
        (result, None)
    } else {
        (result, Some(MathError::Range))
    }
}

/// Smith's complex division (`_Py_c_quot` from `CPython`'s `complexobject.c`).
fn c_quot(a: Complex, b: Complex) -> (Complex, Option<MathError>) {
    let abs_breal = b.real.abs();
    let abs_bimag = b.imag.abs();

    if abs_breal >= abs_bimag {
        if abs_breal == 0.0 {
            return (Complex::new(0.0, 0.0), Some(MathError::Domain));
        }
        let ratio = b.imag / b.real;
        let denom = b.real + b.imag * ratio;
        (
            Complex::new(
                (a.real + a.imag * ratio) / denom,
                (a.imag - a.real * ratio) / denom,
            ),
            None,
        )
    } else if abs_bimag >= abs_breal {
        let ratio = b.real / b.imag;
        let denom = b.real * ratio + b.imag;
        (
            Complex::new(
                (a.real * ratio + a.imag) / denom,
                (a.imag * ratio - a.real) / denom,
            ),
            None,
        )
    } else {
        (Complex::new(CONST_NAN, CONST_NAN), None)
    }
}

/// C99-compliant `atan2(z.imag, z.real)` matching `CPython`'s `c_atan2`.
#[must_use]
pub fn phase(z: Complex) -> f64 {
    if z.real.is_nan() || z.imag.is_nan() {
        return CONST_NAN;
    }
    if z.imag.is_infinite() {
        if z.real.is_infinite() {
            if z.real.is_sign_positive() {
                return (0.25 * PI).copysign(z.imag);
            }
            return (0.75 * PI).copysign(z.imag);
        }
        return (0.5 * PI).copysign(z.imag);
    }
    if z.real.is_infinite() || z.imag == 0.0 {
        if z.real.is_sign_positive() {
            return 0.0_f64.copysign(z.imag);
        }
        return PI.copysign(z.imag);
    }
    z.imag.atan2(z.real)
}

pub fn polar(z: Complex) -> Result<(f64, f64), MathError> {
    let phi = phase(z);
    let (r, err) = c_abs_raw(z);
    if let Some(error) = err {
        return Err(error);
    }
    Ok((r, phi))
}

pub fn rect(r: f64, phi: f64) -> Result<Complex, MathError> {
    if !r.is_finite() || !phi.is_finite() {
        let z = if r.is_infinite() && phi.is_finite() && phi != 0.0 {
            let re = f64::INFINITY.copysign(phi.cos());
            let im = f64::INFINITY.copysign(phi.sin());
            if r > 0.0 {
                Complex::new(re, im)
            } else {
                Complex::new(-re, -im)
            }
        } else {
            special_lookup(&RECT_SPECIAL, Complex::new(r, phi))
        };
        if r != 0.0 && !r.is_nan() && phi.is_infinite() {
            return Err(MathError::Domain);
        }
        return Ok(z);
    }
    if phi == 0.0 {
        return Ok(Complex::new(r, r * phi));
    }
    Ok(Complex::new(r * phi.cos(), r * phi.sin()))
}

#[must_use]
pub fn sqrt(z: Complex) -> Complex {
    if !z.real.is_finite() || !z.imag.is_finite() {
        return special_lookup(&SQRT_SPECIAL, z);
    }
    if z.real == 0.0 && z.imag == 0.0 {
        return Complex::new(0.0, z.imag);
    }

    let ax = z.real.abs();
    let ay = z.imag.abs();

    let s = if ax < f64::MIN_POSITIVE && ay < f64::MIN_POSITIVE {
        let scaled_x = ax * TWO_POW_53;
        let scaled_y = ay * TWO_POW_53;
        (scaled_x + scaled_x.hypot(scaled_y)).sqrt() * TWO_POW_NEG_27
    } else {
        let half_quarter = ax / 8.0;
        2.0 * (half_quarter + half_quarter.hypot(ay / 8.0)).sqrt()
    };
    let d = ay / (2.0 * s);

    if z.real >= 0.0 {
        Complex::new(s, d.copysign(z.imag))
    } else {
        Complex::new(d, s.copysign(z.imag))
    }
}

#[must_use]
pub fn acos(z: Complex) -> Complex {
    if !z.real.is_finite() || !z.imag.is_finite() {
        return special_lookup(&ACOS_SPECIAL, z);
    }

    if z.real.abs() > CM_LARGE_DOUBLE || z.imag.abs() > CM_LARGE_DOUBLE {
        let real = z.imag.abs().atan2(z.real);
        let mag = (z.real / 2.0).hypot(z.imag / 2.0).ln() + LN_2 * 2.0;
        let imag = if z.real < 0.0 {
            -mag.copysign(z.imag)
        } else {
            mag.copysign(-z.imag)
        };
        Complex::new(real, imag)
    } else {
        let s1 = sqrt(Complex::new(1.0 - z.real, -z.imag));
        let s2 = sqrt(Complex::new(1.0 + z.real, z.imag));
        let real = 2.0 * s1.real.atan2(s2.real);
        let imag = (s2.real * s1.imag - s2.imag * s1.real).asinh();
        Complex::new(real, imag)
    }
}

#[must_use]
pub fn acosh(z: Complex) -> Complex {
    if !z.real.is_finite() || !z.imag.is_finite() {
        return special_lookup(&ACOSH_SPECIAL, z);
    }

    if z.real.abs() > CM_LARGE_DOUBLE || z.imag.abs() > CM_LARGE_DOUBLE {
        let real = (z.real / 2.0).hypot(z.imag / 2.0).ln() + LN_2 * 2.0;
        let imag = z.imag.atan2(z.real);
        Complex::new(real, imag)
    } else {
        let s1 = sqrt(Complex::new(z.real - 1.0, z.imag));
        let s2 = sqrt(Complex::new(z.real + 1.0, z.imag));
        let real = (s1.real * s2.real + s1.imag * s2.imag).asinh();
        let imag = 2.0 * s1.imag.atan2(s2.real);
        Complex::new(real, imag)
    }
}

#[must_use]
pub fn asinh(z: Complex) -> Complex {
    if !z.real.is_finite() || !z.imag.is_finite() {
        return special_lookup(&ASINH_SPECIAL, z);
    }

    if z.real.abs() > CM_LARGE_DOUBLE || z.imag.abs() > CM_LARGE_DOUBLE {
        let mag = (z.real / 2.0).hypot(z.imag / 2.0).ln() + LN_2 * 2.0;
        let real = if z.imag >= 0.0 {
            mag.copysign(z.real)
        } else {
            -mag.copysign(-z.real)
        };
        let imag = z.imag.atan2(z.real.abs());
        Complex::new(real, imag)
    } else {
        let s1 = sqrt(Complex::new(1.0 + z.imag, -z.real));
        let s2 = sqrt(Complex::new(1.0 - z.imag, z.real));
        let real = (s1.real * s2.imag - s2.real * s1.imag).asinh();
        let imag = z.imag.atan2(s1.real * s2.real - s1.imag * s2.imag);
        Complex::new(real, imag)
    }
}

#[must_use]
pub fn asin(z: Complex) -> Complex {
    // asin(z) = -i * asinh(i * z)
    let s = asinh(Complex::new(-z.imag, z.real));
    Complex::new(s.imag, -s.real)
}

#[allow(
    clippy::float_cmp,
    reason = "CPython tests for the exact pole at 1 as well"
)]
pub fn atanh(z: Complex) -> Result<Complex, MathError> {
    if !z.real.is_finite() || !z.imag.is_finite() {
        return Ok(special_lookup(&ATANH_SPECIAL, z));
    }

    if z.real < 0.0 {
        return atanh(z.neg()).map(Complex::neg);
    }

    let ay = z.imag.abs();
    if z.real > CM_SQRT_LARGE_DOUBLE || ay > CM_SQRT_LARGE_DOUBLE {
        let h = (z.real / 2.0).hypot(z.imag / 2.0);
        let real = z.real / 4.0 / h / h;
        let imag = -(0.5 * PI).copysign(-z.imag);
        Ok(Complex::new(real, imag))
    } else if z.real == 1.0 && ay < CM_SQRT_DBL_MIN {
        if ay == 0.0 {
            Err(MathError::Domain)
        } else {
            let real = -(ay.sqrt() / ay.hypot(2.0).sqrt()).ln();
            let imag = (2.0_f64.atan2(-ay) / 2.0).copysign(z.imag);
            Ok(Complex::new(real, imag))
        }
    } else {
        let one_minus_x = 1.0 - z.real;
        let real = m_log1p(4.0 * z.real / (one_minus_x * one_minus_x + ay * ay)) / 4.0;
        let imag = -(-2.0 * z.imag).atan2(one_minus_x * (1.0 + z.real) - ay * ay) / 2.0;
        Ok(Complex::new(real, imag))
    }
}

pub fn atan(z: Complex) -> Result<Complex, MathError> {
    // atan(z) = -i * atanh(i * z)
    let s = atanh(Complex::new(-z.imag, z.real))?;
    Ok(Complex::new(s.imag, -s.real))
}

pub fn cosh(z: Complex) -> Result<Complex, MathError> {
    if !z.real.is_finite() || !z.imag.is_finite() {
        let r = if z.real.is_infinite() && z.imag.is_finite() && z.imag != 0.0 {
            let re = f64::INFINITY.copysign(z.imag.cos());
            let im = f64::INFINITY.copysign(z.imag.sin());
            if z.real > 0.0 {
                Complex::new(re, im)
            } else {
                Complex::new(re, -im)
            }
        } else {
            special_lookup(&COSH_SPECIAL, z)
        };
        if z.imag.is_infinite() && !z.real.is_nan() {
            return Err(MathError::Domain);
        }
        return Ok(r);
    }

    let r = if z.real.abs() > CM_LOG_LARGE_DOUBLE {
        let x_minus_one = z.real - 1.0_f64.copysign(z.real);
        Complex::new(
            z.imag.cos() * x_minus_one.cosh() * E,
            z.imag.sin() * x_minus_one.sinh() * E,
        )
    } else {
        Complex::new(z.imag.cos() * z.real.cosh(), z.imag.sin() * z.real.sinh())
    };
    if r.real.is_infinite() || r.imag.is_infinite() {
        return Err(MathError::Range);
    }
    Ok(r)
}

pub fn cos(z: Complex) -> Result<Complex, MathError> {
    // cos(z) = cosh(i * z)
    cosh(Complex::new(-z.imag, z.real))
}

pub fn exp(z: Complex) -> Result<Complex, MathError> {
    if !z.real.is_finite() || !z.imag.is_finite() {
        let r = if z.real.is_infinite() && z.imag.is_finite() && z.imag != 0.0 {
            if z.real > 0.0 {
                Complex::new(
                    f64::INFINITY.copysign(z.imag.cos()),
                    f64::INFINITY.copysign(z.imag.sin()),
                )
            } else {
                Complex::new(
                    0.0_f64.copysign(z.imag.cos()),
                    0.0_f64.copysign(z.imag.sin()),
                )
            }
        } else {
            special_lookup(&EXP_SPECIAL, z)
        };
        if z.imag.is_infinite() && (z.real.is_finite() || (z.real.is_infinite() && z.real > 0.0)) {
            return Err(MathError::Domain);
        }
        return Ok(r);
    }

    let r = if z.real > CM_LOG_LARGE_DOUBLE {
        let l = (z.real - 1.0).exp();
        Complex::new(l * z.imag.cos() * E, l * z.imag.sin() * E)
    } else {
        let l = z.real.exp();
        Complex::new(l * z.imag.cos(), l * z.imag.sin())
    };
    if r.real.is_infinite() || r.imag.is_infinite() {
        return Err(MathError::Range);
    }
    Ok(r)
}

fn c_log_raw(z: Complex) -> (Complex, Option<MathError>) {
    if !z.real.is_finite() || !z.imag.is_finite() {
        return (special_lookup(&LOG_SPECIAL, z), None);
    }

    let ax = z.real.abs();
    let ay = z.imag.abs();

    let real = if ax > CM_LARGE_DOUBLE || ay > CM_LARGE_DOUBLE {
        (ax / 2.0).hypot(ay / 2.0).ln() + LN_2
    } else if ax < f64::MIN_POSITIVE && ay < f64::MIN_POSITIVE {
        if ax > 0.0 || ay > 0.0 {
            (ax * TWO_POW_53).hypot(ay * TWO_POW_53).ln() - 53.0 * LN_2
        } else {
            return (
                Complex::new(f64::NEG_INFINITY, z.imag.atan2(z.real)),
                Some(MathError::Domain),
            );
        }
    } else {
        let h = ax.hypot(ay);
        if (0.71..=1.73).contains(&h) {
            let (am, an) = if ax > ay { (ax, ay) } else { (ay, ax) };
            m_log1p((am - 1.0) * (am + 1.0) + an * an) / 2.0
        } else {
            h.ln()
        }
    };

    (Complex::new(real, z.imag.atan2(z.real)), None)
}

pub fn ln(z: Complex) -> Result<Complex, MathError> {
    let (r, err) = c_log_raw(z);
    if let Some(error) = err {
        return Err(error);
    }
    Ok(r)
}

pub fn log_base(z: Complex, base: Complex) -> Result<Complex, MathError> {
    let (x, _) = c_log_raw(z);
    let (y, base_err) = c_log_raw(base);
    let (quot, quot_err) = c_quot(x, y);
    if let Some(error) = quot_err.or(base_err) {
        return Err(error);
    }
    Ok(quot)
}

pub fn log10(z: Complex) -> Result<Complex, MathError> {
    let r = ln(z)?;
    Ok(Complex::new(r.real / LN_10, r.imag / LN_10))
}

pub fn sinh(z: Complex) -> Result<Complex, MathError> {
    if !z.real.is_finite() || !z.imag.is_finite() {
        let r = if z.real.is_infinite() && z.imag.is_finite() && z.imag != 0.0 {
            let re = f64::INFINITY.copysign(z.imag.cos());
            let im = f64::INFINITY.copysign(z.imag.sin());
            if z.real > 0.0 {
                Complex::new(re, im)
            } else {
                Complex::new(-re, im)
            }
        } else {
            special_lookup(&SINH_SPECIAL, z)
        };
        if z.imag.is_infinite() && !z.real.is_nan() {
            return Err(MathError::Domain);
        }
        return Ok(r);
    }

    let r = if z.real.abs() > CM_LOG_LARGE_DOUBLE {
        let x_minus_one = z.real - 1.0_f64.copysign(z.real);
        Complex::new(
            z.imag.cos() * x_minus_one.sinh() * E,
            z.imag.sin() * x_minus_one.cosh() * E,
        )
    } else {
        Complex::new(z.imag.cos() * z.real.sinh(), z.imag.sin() * z.real.cosh())
    };
    if r.real.is_infinite() || r.imag.is_infinite() {
        return Err(MathError::Range);
    }
    Ok(r)
}

pub fn sin(z: Complex) -> Result<Complex, MathError> {
    // sin(z) = -i * sinh(i * z)
    let s = sinh(Complex::new(-z.imag, z.real))?;
    Ok(Complex::new(s.imag, -s.real))
}

pub fn tanh(z: Complex) -> Result<Complex, MathError> {
    if !z.real.is_finite() || !z.imag.is_finite() {
        let r = if z.real.is_infinite() && z.imag.is_finite() && z.imag != 0.0 {
            let im = 0.0_f64.copysign(2.0 * z.imag.sin() * z.imag.cos());
            if z.real > 0.0 {
                Complex::new(1.0, im)
            } else {
                Complex::new(-1.0, im)
            }
        } else {
            special_lookup(&TANH_SPECIAL, z)
        };
        if z.imag.is_infinite() && z.real.is_finite() {
            return Err(MathError::Domain);
        }
        return Ok(r);
    }

    if z.real.abs() > CM_LOG_LARGE_DOUBLE {
        let real = 1.0_f64.copysign(z.real);
        let imag = 4.0 * z.imag.sin() * z.imag.cos() * (-2.0 * z.real.abs()).exp();
        Ok(Complex::new(real, imag))
    } else {
        let tx = z.real.tanh();
        let ty = z.imag.tan();
        let cx = 1.0 / z.real.cosh();
        let txty = tx * ty;
        let denom = 1.0 + txty * txty;
        let real = tx * (1.0 + ty * ty) / denom;
        let imag = ((ty / denom) * cx) * cx;
        Ok(Complex::new(real, imag))
    }
}

pub fn tan(z: Complex) -> Result<Complex, MathError> {
    // tan(z) = -i * tanh(i * z)
    let s = tanh(Complex::new(-z.imag, z.real))?;
    Ok(Complex::new(s.imag, -s.real))
}

#[must_use]
pub const fn isfinite(z: Complex) -> bool {
    z.real.is_finite() && z.imag.is_finite()
}

#[must_use]
pub const fn isinf(z: Complex) -> bool {
    z.real.is_infinite() || z.imag.is_infinite()
}

#[must_use]
pub const fn isnan(z: Complex) -> bool {
    z.real.is_nan() || z.imag.is_nan()
}

#[allow(
    clippy::float_cmp,
    reason = "Equal values are close by definition, also infinite ones, as in CPython"
)]
pub fn isclose(a: Complex, b: Complex, rel_tol: f64, abs_tol: f64) -> Result<bool, MathError> {
    if rel_tol < 0.0 || abs_tol < 0.0 {
        return Err(MathError::NegativeTolerance);
    }
    if a.real == b.real && a.imag == b.imag {
        return Ok(true);
    }
    if isinf(a) || isinf(b) {
        return Ok(false);
    }
    let (diff, _) = c_abs_raw(a.diff(b));
    let (abs_b, _) = c_abs_raw(b);
    let (abs_a, _) = c_abs_raw(a);
    Ok(diff <= rel_tol * abs_b || diff <= rel_tol * abs_a || diff <= abs_tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: Complex, expected: Complex, tol: f64) {
        assert!(
            (actual.real - expected.real).abs() <= tol
                && (actual.imag - expected.imag).abs() <= tol,
            "expected ({}, {}), got ({}, {})",
            expected.real,
            expected.imag,
            actual.real,
            actual.imag,
        );
    }

    #[test]
    fn scale_constants_match_runtime_values() {
        assert_eq!(
            CM_SQRT_LARGE_DOUBLE.to_bits(),
            CM_LARGE_DOUBLE.sqrt().to_bits()
        );
        assert_eq!(
            CM_LOG_LARGE_DOUBLE.to_bits(),
            CM_LARGE_DOUBLE.ln().to_bits()
        );
        assert_eq!(
            CM_SQRT_DBL_MIN.to_bits(),
            f64::MIN_POSITIVE.sqrt().to_bits()
        );
        assert_eq!(TWO_POW_53.to_bits(), 2.0_f64.powi(53).to_bits());
        assert_eq!(TWO_POW_NEG_27.to_bits(), 2.0_f64.powi(-27).to_bits());
        assert!(CONST_NAN.is_nan() && CONST_NAN.is_sign_positive());
    }

    #[test]
    fn principal_branches_and_logarithms() {
        let l10 = log10(Complex::new(-1.0, 0.0));
        assert!(l10.is_ok());
        if let Ok(v) = l10 {
            assert_close(v, Complex::new(0.0, PI / LN_10), 1e-15);
        }

        let lb = log_base(Complex::new(-1.0, 0.0), Complex::new(2.0, 0.0));
        assert!(lb.is_ok());
        if let Ok(v) = lb {
            assert_close(v, Complex::new(0.0, PI / LN_2), 1e-15);
        }

        assert_close(
            acos(Complex::new(3.0, -4.0)),
            Complex::new(0.936_812_461_155_719_9, 2.305_509_031_243_477),
            1e-14,
        );
        assert_close(
            acosh(Complex::new(-2.0, 1e-9)),
            Complex::new(1.316_957_896_924_816_6, PI - 5.773_502_69e-10),
            1e-13,
        );
        assert_close(
            asin(Complex::new(1e8, 1e8)),
            Complex::new(0.25 * PI, 19.460_401_514_792_284),
            1e-13,
        );
        if let Ok(v) = atan(Complex::new(0.0, 200.0)) {
            assert_close(v, Complex::new(0.5 * PI, 0.005_000_041_667_291_68), 1e-14);
        } else {
            assert!(atan(Complex::new(0.0, 200.0)).is_ok());
        }
    }

    #[test]
    fn small_and_large_magnitudes_keep_precision() {
        let tiny = Complex::new(1e-10, 0.0);
        if let Ok(v) = sinh(tiny) {
            assert_close(v, tiny, 1e-25);
        }
        if let Ok(v) = tanh(tiny) {
            assert_close(v, tiny, 1e-25);
        }
        assert_close(asinh(tiny), tiny, 1e-25);
        if let Ok(v) = atanh(tiny) {
            assert_close(v, tiny, 1e-25);
        }

        // Large values near DBL_MAX must not spuriously overflow.
        let huge = Complex::new(1e308, 1e308);
        assert!(sqrt(huge).real.is_finite() && sqrt(huge).imag.is_finite());
        assert!(ln(huge).is_ok_and(isfinite));
        assert!(isfinite(acos(huge)));
        assert!(isfinite(acosh(huge)));
        assert!(isfinite(asin(huge)));
        assert!(isfinite(asinh(huge)));
        assert!(atan(huge).is_ok_and(isfinite));
        assert!(atanh(huge).is_ok_and(isfinite));
        assert!(tanh(huge).is_ok_and(isfinite));
        assert!(tan(huge).is_ok_and(isfinite));

        // Subnormal sqrt stays accurate (exact binary subnormal 3*2^-1040 + 4*2^-1040 i).
        let scale = f64::from_bits(1_u64 << 34); // 2^-1040
        let half = f64::from_bits((1023 - 520) << 52); // 2^-520
        let sub = Complex::new(3.0 * scale, 4.0 * scale);
        let root = sqrt(sub);
        assert_close(root, Complex::new(2.0 * half, half), 1e-170);
    }

    #[test]
    fn signed_zeros_and_errors_match_cpython() {
        let zeros = [
            Complex::new(0.0, 0.0),
            Complex::new(0.0, -0.0),
            Complex::new(-0.0, 0.0),
            Complex::new(-0.0, -0.0),
        ];
        for z in zeros {
            for res in [atan(z), atanh(z), tanh(z)] {
                assert!(res.is_ok());
                if let Ok(got) = res {
                    assert_eq!(got.real.to_bits(), z.real.to_bits());
                    assert_eq!(got.imag.to_bits(), z.imag.to_bits());
                }
            }
        }

        assert_eq!(ln(Complex::new(0.0, 0.0)).err(), Some(MathError::Domain));
        assert_eq!(
            log_base(Complex::new(2.0, 0.0), Complex::new(1.0, 0.0)).err(),
            Some(MathError::Domain)
        );
        assert_eq!(
            log_base(Complex::new(2.0, 0.0), Complex::new(0.0, 0.0)).err(),
            Some(MathError::Domain)
        );
        // CPython quirk: log(0, 2) clears errno in c_log(2) and returns (-inf+nanj).
        if let Ok(got) = log_base(Complex::new(0.0, 0.0), Complex::new(2.0, 0.0)) {
            assert!(got.real.is_infinite() && got.real.is_sign_negative());
            assert!(got.imag.is_nan());
        } else {
            assert!(log_base(Complex::new(0.0, 0.0), Complex::new(2.0, 0.0)).is_ok());
        }

        assert_eq!(atanh(Complex::new(1.0, 0.0)).err(), Some(MathError::Domain));
        assert_eq!(
            atanh(Complex::new(-1.0, 0.0)).err(),
            Some(MathError::Domain)
        );
        assert_eq!(atan(Complex::new(0.0, 1.0)).err(), Some(MathError::Domain));
        assert_eq!(exp(Complex::new(710.5, 0.0)).err(), Some(MathError::Range));
        assert_eq!(rect(1.0, f64::INFINITY).err(), Some(MathError::Domain));
        assert!(rect(0.0, f64::INFINITY).is_ok());
        assert_eq!(
            polar(Complex::new(1.4e308, 1.4e308)).err(),
            Some(MathError::Range)
        );
        assert_eq!(
            isclose(Complex::new(1.0, 0.0), Complex::new(1.0, 0.0), -1e-9, 0.0).err(),
            Some(MathError::NegativeTolerance)
        );
    }
}
