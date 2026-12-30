//! `statistics`. The functions are in `python/statistics.py`; the private module
//! `_statistics` has the sums that must not lose digits.

use super::py_api::{self, Args, Obj, Py, PyResult, bind, callback, type_error, value_error};
use super::statistics_core::{self, Number};
use crate::native::{NativeModule, NativeModuleKind, Value};

unsafe extern "C" {
    safe fn erf(value: f64) -> f64;
}

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"statistics",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(|_| {
        if let Some(module) = py_api::module(c"statistics") {
            py_api::run_python_asset!(module, c"statistics", "python/statistics.py");
        }
    }),
};

pub(super) const CORE: NativeModule = NativeModule {
    name: c"_statistics",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_module: Value) {
    let Some(module) = py_api::module(c"_statistics") else {
        return;
    };
    bind(module, c"quotient(values, divisors)", quotient);
    bind(module, c"fsum(values)", fsum);
    bind(module, c"spread(differences, divisor)", spread);
    bind(module, c"root_spread(differences, divisor)", root_spread);
    bind(module, c"variance(values, sample)", variance);
    bind(module, c"deviation(values, sample)", deviation);
    bind(module, c"sumprod(left, right)", sumprod);
    bind(module, c"erf(x)", error_function);
}

fn number(value: Obj) -> PyResult<Number> {
    let plain = value.value();
    if let Some(value) = plain.integer() {
        return Ok(Number::Integer(value));
    }
    if let Some(value) = plain.boolean() {
        return Ok(Number::Integer(i64::from(value)));
    }
    if let Some(value) = plain.number() {
        return Ok(Number::Float(value));
    }
    // Members of IntEnum hold their number elsewhere.
    if value.lookup(c"__index__")?.is_some() {
        return value.index().map(Number::Integer);
    }
    Err(type_error(&format!(
        "can't convert type '{}' to numerator/denominator",
        value.type_name()
    )))
}

fn numbers(arguments: &Args, index: usize) -> PyResult<Vec<Number>> {
    arguments
        .get(index)?
        .map_items(number)
        .unwrap_or_else(|| Err(type_error("expected a list of numbers")))
}

const fn result(value: Number) -> Py {
    match value {
        Number::Integer(value) => Py::Int(value),
        Number::Float(value) => Py::Float(value),
    }
}

callback!(quotient, |arguments| {
    let values = numbers(arguments, 0)?;
    let divisors = numbers(arguments, 1)?;
    Ok(result(statistics_core::quotient(&values, &divisors)))
});

callback!(fsum, |arguments| {
    Ok(Py::Float(statistics_core::sum(&numbers(arguments, 0)?)))
});

callback!(spread, |arguments| {
    let differences = numbers(arguments, 0)?;
    let divisor = arguments.get(1)?.index()?;
    Ok(result(statistics_core::spread(&differences, divisor)))
});

callback!(root_spread, |arguments| {
    let differences = numbers(arguments, 0)?;
    let divisor = arguments.get(1)?.index()?;
    Ok(Py::Float(statistics_core::root_spread(
        &differences,
        divisor,
    )))
});

callback!(variance, |arguments| {
    let values = numbers(arguments, 0)?;
    let sample = arguments.get(1)?.truthy()?;
    Ok(result(statistics_core::variance(&values, sample)))
});

callback!(deviation, |arguments| {
    let values = numbers(arguments, 0)?;
    let sample = arguments.get(1)?.truthy()?;
    Ok(Py::Float(statistics_core::deviation(&values, sample)))
});

callback!(sumprod, |arguments| {
    let left = numbers(arguments, 0)?;
    let right = numbers(arguments, 1)?;
    if left.len() != right.len() {
        return Err(value_error("Inputs are not the same length"));
    }
    Ok(result(statistics_core::sum_of_products(&left, &right)))
});

callback!(error_function, |arguments| {
    Ok(Py::Float(erf(arguments.get(0)?.float()?)))
});
